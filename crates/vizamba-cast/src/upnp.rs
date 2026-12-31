//! UPnP/DLNA MediaRenderers: reading a device description, SOAP calls to `AVTransport` and `RenderingControl`, and the
//! driver that [`crate::Session`] runs for one of them.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use roxmltree::{Document, Node};
use url::Url;

use crate::didl::{didl_lite, escape, hms, parse_hms};
use crate::session::{Observed, Raw};
use crate::{clean_name, err, Error, Kind, Media, Renderer, Result, Target};

const AV_TRANSPORT: &str = "urn:schemas-upnp-org:service:AVTransport:1";
const RENDERING_CONTROL: &str = "urn:schemas-upnp-org:service:RenderingControl:1";
/// The longest SOAP answer read.
const ANSWER_MAX: usize = 256 * 1024;
/// The volume is asked for this often (in looks).
const VOLUME_EVERY: u32 = 5;

fn named<'a, 'b>(n: Node<'a, 'b>, name: &str) -> bool {
    n.is_element() && n.tag_name().name() == name
}

fn child<'a, 'b>(n: Node<'a, 'b>, name: &str) -> Option<Node<'a, 'b>> {
    n.children().find(|c| named(*c, name))
}

fn child_text(n: Node<'_, '_>, name: &str) -> Option<String> {
    child(n, name)?.text().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

/// The most elements one of a speaker's documents may have. The reader goes one call deeper for every element inside
/// another, so a document nested without end would end the program; real ones have a few hundred at the very most.
const ELEMENTS_MAX: usize = 1_000;

/// A document from a speaker, or anything that answers like one; none when it is not readable or has too many elements.
fn document(xml: &str) -> Option<Document<'_>> {
    // Every element starts with a "<" that is not a closing tag, a comment or a declaration: no nesting can be deeper
    // than their number (one inside a comment is counted too, which only errs towards refusing).
    let starts = xml.as_bytes().windows(2).filter(|w| w[0] == b'<' && !matches!(w[1], b'/' | b'!' | b'?')).count();
    (starts <= ELEMENTS_MAX).then(|| Document::parse(xml).ok()).flatten()
}

/// Reads a device description. Gives the MediaRenderer in it (the root device, or one inside it, as a Sonos has) with its
/// `AVTransport` control address; none when it has no such service. Control addresses are relative to the description's
/// own address (or its `URLBase`) and must stay on the same host.
pub fn parse_description(xml: &str, location: &Url) -> Option<Renderer> {
    let doc = document(xml)?;
    let base = doc
        .descendants()
        .find(|n| named(*n, "URLBase"))
        .and_then(|n| n.text())
        .and_then(|t| Url::parse(t.trim()).ok())
        .filter(|u| u.host_str() == location.host_str())
        .unwrap_or_else(|| location.clone());
    let device = doc.descendants().find(|n| named(*n, "device") && child_text(*n, "deviceType").is_some_and(|t| t.contains(":device:MediaRenderer:")))?;
    let mut transport = None;
    let mut rendering = None;
    for service in child(device, "serviceList")?.children().filter(|c| named(*c, "service")) {
        let (Some(kind), Some(control)) = (child_text(service, "serviceType"), child_text(service, "controlURL")) else { continue };
        let Ok(resolved) = base.join(&control) else { continue };
        if resolved.scheme() != "http" || resolved.host_str() != location.host_str() {
            continue;
        }
        if kind.starts_with("urn:schemas-upnp-org:service:AVTransport:") {
            transport = Some(resolved.to_string());
        } else if kind.starts_with("urn:schemas-upnp-org:service:RenderingControl:") {
            rendering = Some(resolved.to_string());
        }
    }
    let name = clean_name(&child_text(device, "friendlyName")?);
    if name.is_empty() {
        return None;
    }
    let id = child_text(device, "UDN").map(|u| u.trim_start_matches("uuid:").to_string()).unwrap_or_else(|| location.to_string());
    Some(Renderer {
        id,
        name,
        model: child_text(device, "modelName").map(|m| clean_name(&m)).unwrap_or_default(),
        kind: Kind::Upnp,
        screen: false,
        target: Target::Upnp { transport: transport?, rendering },
    })
}

/// The SOAP request body for `action` of `service`, with its arguments (their values are escaped).
pub fn envelope(service: &str, action: &str, args: &[(&str, &str)]) -> String {
    let mut body = String::new();
    for (name, value) in args {
        body.push_str(&format!("<{name}>{}</{name}>", escape(value)));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{action} xmlns:u=\"{service}\">{body}</u:{action}></s:Body></s:Envelope>"
    )
}

/// What a UPnP error code means, in a sentence.
fn explain(code: &str) -> Option<&'static str> {
    Some(match code {
        "701" => "The speaker cannot do that right now.",
        "714" => "The speaker cannot play this kind of file.",
        "715" => "The speaker is busy with something else.",
        "716" => "The speaker could not find the song at its address.",
        "737" | "738" => "The speaker could not reach the address of the song.",
        "720" => "The speaker could not play the song.",
        _ => return None,
    })
}

/// Reads a SOAP answer: the output arguments of `action`, or the error the device gave.
pub fn parse_answer(xml: &str, action: &str) -> Result<HashMap<String, String>> {
    let doc = document(xml).ok_or_else(|| Error("The speaker's answer could not be read.".into()))?;
    if let Some(fault) = doc.descendants().find(|n| named(*n, "UPnPError")) {
        let code = child_text(fault, "errorCode").unwrap_or_default();
        let words = explain(&code).unwrap_or("The speaker refused the request.");
        return err(format!("{words} ({code})"));
    }
    if doc.descendants().any(|n| named(n, "Fault")) {
        return err("The speaker refused the request.");
    }
    let response = format!("{action}Response");
    let node = doc.descendants().find(|n| named(*n, &response)).ok_or_else(|| Error("The speaker's answer was not what was expected.".into()))?;
    Ok(node.children().filter(|c| c.is_element()).map(|c| (c.tag_name().name().to_string(), c.text().unwrap_or("").to_string())).collect())
}

/// The state a UPnP transport reports, as the session understands it.
pub fn raw_state(transport_state: &str) -> Option<Raw> {
    match transport_state.trim().to_ascii_uppercase().as_str() {
        "PLAYING" => Some(Raw::Playing),
        "PAUSED_PLAYBACK" | "PAUSED_RECORDING" | "PAUSED" => Some(Raw::Paused),
        "STOPPED" | "NO_MEDIA_PRESENT" => Some(Raw::Stopped),
        "TRANSITIONING" => Some(Raw::Loading),
        _ => None,
    }
}

pub struct UpnpDriver {
    http: reqwest::Client,
    transport: String,
    rendering: Option<String>,
    looks: u32,
}

impl UpnpDriver {
    pub fn new(transport: &str, rendering: Option<&str>) -> Result<Self> {
        for u in std::iter::once(transport).chain(rendering) {
            if Url::parse(u).map_or(true, |u| u.scheme() != "http") {
                return err("The speaker's address is not usable.");
            }
        }
        let http = reqwest::Client::builder().timeout(Duration::from_secs(6)).redirect(reqwest::redirect::Policy::none()).build()?;
        Ok(Self { http, transport: transport.to_string(), rendering: rendering.map(str::to_string), looks: 0 })
    }

    async fn soap(&self, url: &str, service: &str, action: &str, args: &[(&str, &str)]) -> Result<HashMap<String, String>> {
        let mut resp = self
            .http
            .post(url)
            .header("Content-Type", "text/xml; charset=\"utf-8\"")
            .header("SOAPACTION", format!("\"{service}#{action}\""))
            .body(envelope(service, action, args))
            .send()
            .await
            .map_err(|e| Error(if e.is_timeout() { "The speaker did not answer.".into() } else { "The speaker could not be reached.".into() }))?;
        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await? {
            body.extend_from_slice(&chunk);
            if body.len() > ANSWER_MAX {
                return err("The speaker's answer was too long.");
            }
        }
        let text = String::from_utf8_lossy(&body);
        let parsed = parse_answer(&text, action);
        if resp.status().is_success() {
            return parsed;
        }
        // A refusal comes with status 500 and the reason in the body.
        Err(parsed.err().unwrap_or_else(|| Error(format!("The speaker refused the request. ({})", resp.status().as_u16()))))
    }

    async fn av(&self, action: &str, args: &[(&str, &str)]) -> Result<HashMap<String, String>> {
        self.soap(&self.transport, AV_TRANSPORT, action, args).await
    }

    pub async fn load(&mut self, media: &Media, start_ms: u64, autoplay: bool) -> Result<()> {
        self.av("SetAVTransportURI", &[("InstanceID", "0"), ("CurrentURI", &media.url), ("CurrentURIMetaData", &didl_lite(media))]).await?;
        if autoplay {
            self.av("Play", &[("InstanceID", "0"), ("Speed", "1")]).await?;
            if start_ms > 0 {
                // Players take a seek only once they play.
                tokio::time::sleep(Duration::from_millis(700)).await;
                let _ = self.seek(start_ms).await;
            }
        }
        Ok(())
    }

    pub async fn play(&mut self) -> Result<()> {
        self.av("Play", &[("InstanceID", "0"), ("Speed", "1")]).await.map(|_| ())
    }

    pub async fn pause(&mut self) -> Result<()> {
        self.av("Pause", &[("InstanceID", "0")]).await.map(|_| ())
    }

    pub async fn seek(&mut self, ms: u64) -> Result<()> {
        self.av("Seek", &[("InstanceID", "0"), ("Unit", "REL_TIME"), ("Target", &hms(ms))]).await.map(|_| ())
    }

    pub async fn stop(&mut self) -> Result<()> {
        self.av("Stop", &[("InstanceID", "0")]).await.map(|_| ())
    }

    pub async fn set_volume(&mut self, level: f32) -> Result<()> {
        let Some(url) = &self.rendering else { return err("This speaker has no volume control to use.") };
        let percent = ((level.clamp(0.0, 1.0) * 100.0).round() as u32).to_string();
        self.soap(url, RENDERING_CONTROL, "SetVolume", &[("InstanceID", "0"), ("Channel", "Master"), ("DesiredVolume", &percent)]).await.map(|_| ())
    }

    pub async fn set_muted(&mut self, muted: bool) -> Result<()> {
        let Some(url) = &self.rendering else { return err("This speaker has no volume control to use.") };
        self.soap(url, RENDERING_CONTROL, "SetMute", &[("InstanceID", "0"), ("Channel", "Master"), ("DesiredMute", if muted { "1" } else { "0" })]).await.map(|_| ())
    }

    /// Looks at the player: its transport state and place, and now and then its volume.
    pub async fn look(&mut self) -> Observed {
        let started = Instant::now();
        let mut seen = Observed::default();
        match self.av("GetTransportInfo", &[("InstanceID", "0")]).await {
            Ok(info) => seen.state = info.get("CurrentTransportState").and_then(|s| raw_state(s)),
            Err(_) => {
                seen.failed = true;
                return seen;
            }
        }
        if let Ok(info) = self.av("GetPositionInfo", &[("InstanceID", "0")]).await {
            seen.position_ms = info.get("RelTime").or_else(|| info.get("AbsTime")).and_then(|t| parse_hms(t));
            seen.duration_ms = info.get("TrackDuration").and_then(|t| parse_hms(t));
        }
        if self.looks.is_multiple_of(VOLUME_EVERY) {
            if let Some(url) = self.rendering.clone() {
                if let Ok(v) = self.soap(&url, RENDERING_CONTROL, "GetVolume", &[("InstanceID", "0"), ("Channel", "Master")]).await {
                    seen.volume = v.get("CurrentVolume").and_then(|v| percent(v));
                }
                if let Ok(m) = self.soap(&url, RENDERING_CONTROL, "GetMute", &[("InstanceID", "0"), ("Channel", "Master")]).await {
                    seen.muted = m.get("CurrentMute").map(|m| matches!(m.trim(), "1" | "true"));
                }
            }
        }
        self.looks += 1;
        log::trace!("looked at a speaker in {:?}", started.elapsed());
        seen
    }

    pub async fn close(&mut self) {}
}

/// A volume in percent as a share of one.
fn percent(text: &str) -> Option<f32> {
    text.trim().parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| (v / 100.0).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_volume_that_is_no_number_is_no_volume() {
        assert_eq!(percent(" 25 "), Some(0.25));
        assert_eq!(percent("900"), Some(1.0));
        assert_eq!(percent("NaN"), None);
    }

    const FLAT: &str = r#"<?xml version="1.0"?>
<root xmlns="urn:schemas-upnp-org:device-1-0"><specVersion><major>1</major><minor>0</minor></specVersion>
<device><deviceType>urn:schemas-upnp-org:device:MediaRenderer:1</deviceType><friendlyName>Kitchen &amp; hall</friendlyName>
<modelName>gmediarender</modelName><UDN>uuid:5f9ec1b3-ed59-1900-4530-00a0deb0b777</UDN>
<serviceList>
<service><serviceType>urn:schemas-upnp-org:service:RenderingControl:1</serviceType><controlURL>/upnp/control/rc</controlURL></service>
<service><serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType><controlURL>/upnp/control/avt</controlURL></service>
</serviceList></device></root>"#;

    const NESTED: &str = r#"<?xml version="1.0" encoding="utf-8" ?>
<root xmlns="urn:schemas-upnp-org:device-1-0"><device><deviceType>urn:schemas-upnp-org:device:ZonePlayer:1</deviceType>
<friendlyName>192.168.1.40 - Sonos Play:1</friendlyName><UDN>uuid:RINCON_000E58AAAA0101400</UDN>
<serviceList><service><serviceType>urn:schemas-upnp-org:service:DeviceProperties:1</serviceType><controlURL>/DeviceProperties/Control</controlURL></service></serviceList>
<deviceList>
<device><deviceType>urn:schemas-upnp-org:device:MediaServer:1</deviceType><friendlyName>192.168.1.40 - Sonos Play:1 Media Server</friendlyName><UDN>uuid:RINCON_000E58AAAA0101400_MS</UDN><serviceList><service><serviceType>urn:schemas-upnp-org:service:ContentDirectory:1</serviceType><controlURL>/MediaServer/ContentDirectory/Control</controlURL></service></serviceList></device>
<device><deviceType>urn:schemas-upnp-org:device:MediaRenderer:1</deviceType><friendlyName>Living Room</friendlyName><modelName>Sonos Play:1</modelName><UDN>uuid:RINCON_000E58AAAA0101400_MR</UDN>
<serviceList>
<service><serviceType>urn:schemas-upnp-org:service:RenderingControl:1</serviceType><controlURL>/MediaRenderer/RenderingControl/Control</controlURL></service>
<service><serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType><controlURL>/MediaRenderer/AVTransport/Control</controlURL></service>
</serviceList></device></deviceList></device></root>"#;

    fn at(u: &str) -> Url {
        Url::parse(u).unwrap()
    }

    #[test]
    fn a_flat_description_gives_the_renderer_and_its_controls() {
        let r = parse_description(FLAT, &at("http://192.168.1.30:49152/description.xml")).expect("renderer");
        assert_eq!(r.name, "Kitchen & hall");
        assert_eq!(r.id, "5f9ec1b3-ed59-1900-4530-00a0deb0b777");
        assert_eq!(r.model, "gmediarender");
        assert_eq!(r.kind, Kind::Upnp);
        assert_eq!(r.target, Target::Upnp { transport: "http://192.168.1.30:49152/upnp/control/avt".into(), rendering: Some("http://192.168.1.30:49152/upnp/control/rc".into()) });
        assert_eq!(r.ip(), Some("192.168.1.30".parse().unwrap()));
    }

    #[test]
    fn a_renderer_inside_another_device_is_found() {
        let r = parse_description(NESTED, &at("http://192.168.1.40:1400/xml/device_description.xml")).expect("renderer");
        assert_eq!(r.name, "Living Room");
        assert!(r.id.ends_with("_MR"));
        let Target::Upnp { transport, .. } = r.target else { panic!() };
        assert_eq!(transport, "http://192.168.1.40:1400/MediaRenderer/AVTransport/Control");
    }

    #[test]
    fn descriptions_that_are_not_renderers_or_point_elsewhere_are_refused() {
        let server_only = FLAT.replace("MediaRenderer", "MediaServer");
        assert!(parse_description(&server_only, &at("http://192.168.1.30:49152/d.xml")).is_none());
        let elsewhere = FLAT.replace("<controlURL>/upnp/control/avt</controlURL>", "<controlURL>http://10.0.0.9/avt</controlURL>");
        assert!(parse_description(&elsewhere, &at("http://192.168.1.30:49152/d.xml")).is_none(), "a control address on another host is not used");
        assert!(parse_description("not xml", &at("http://192.168.1.30/d.xml")).is_none());
    }

    #[test]
    fn the_envelope_escapes_the_address_and_the_metadata() {
        let media = Media { url: "http://nas:4533/rest/stream?id=a&t=b&s=c".into(), mime: "audio/mpeg".into(), title: "A & B".into(), ..Default::default() };
        let didl = didl_lite(&media);
        let xml = envelope(AV_TRANSPORT, "SetAVTransportURI", &[("InstanceID", "0"), ("CurrentURI", &media.url), ("CurrentURIMetaData", &didl)]);
        let doc = Document::parse(&xml).expect("well-formed");
        let arg = |name: &str| doc.descendants().find(|n| named(*n, name)).and_then(|n| n.text()).map(str::to_string);
        // One level of reading gives back the plain address and the DIDL text...
        assert_eq!(arg("CurrentURI").as_deref(), Some(media.url.as_str()));
        assert_eq!(arg("CurrentURIMetaData").as_deref(), Some(didl.as_str()));
        // ...and the DIDL text is itself a well-formed document whose address is the plain one.
        let inner = Document::parse(&didl).expect("DIDL well-formed");
        assert_eq!(inner.descendants().find(|n| named(*n, "res")).and_then(|n| n.text()), Some(media.url.as_str()));
        assert!(xml.contains("&amp;amp;"), "the ampersand is escaped twice inside the metadata");
        assert!(xml.contains("<u:SetAVTransportURI xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\">"));
    }

    #[test]
    fn a_description_nested_without_end_is_refused_not_followed() {
        let here = Url::parse("http://192.168.1.30/description.xml").unwrap();
        // As much as the search reads of a description, all of it opening tags.
        let deep = "<a>".repeat(80_000);
        let closed = format!("{}{}", "<a>".repeat(30_000), "</a>".repeat(30_000));
        // The deepest that is still read must itself fit the stack.
        let most = format!("{}{}", "<a>".repeat(ELEMENTS_MAX), "</a>".repeat(ELEMENTS_MAX));
        // On a thread as small as the one the search runs on.
        std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(move || {
                assert!(parse_description(&deep, &here).is_none());
                assert!(parse_description(&closed, &here).is_none());
                assert!(document(&closed).is_none());
                assert!(document(&most).is_some());
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn answers_and_faults_are_read() {
        let ok = "<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"><s:Body><u:GetPositionInfoResponse xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><Track>1</Track><TrackDuration>0:03:45</TrackDuration><RelTime>0:01:02</RelTime></u:GetPositionInfoResponse></s:Body></s:Envelope>";
        let got = parse_answer(ok, "GetPositionInfo").unwrap();
        assert_eq!(got["RelTime"], "0:01:02");
        assert_eq!(parse_hms(&got["TrackDuration"]), Some(225_000));
        let fault = "<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"><s:Body><s:Fault><faultcode>s:Client</faultcode><detail><UPnPError xmlns=\"urn:schemas-upnp-org:control-1-0\"><errorCode>714</errorCode><errorDescription>Illegal MIME-type</errorDescription></UPnPError></detail></s:Fault></s:Body></s:Envelope>";
        let e = parse_answer(fault, "Play").unwrap_err();
        assert!(e.0.contains("cannot play this kind of file") && e.0.contains("714"), "{e}");
        assert!(parse_answer(ok, "Play").is_err(), "an answer for another action");
        assert!(parse_answer("<<", "Play").is_err());
    }

    #[test]
    fn transport_states_map() {
        assert_eq!(raw_state("PLAYING"), Some(Raw::Playing));
        assert_eq!(raw_state("PAUSED_PLAYBACK"), Some(Raw::Paused));
        assert_eq!(raw_state("STOPPED"), Some(Raw::Stopped));
        assert_eq!(raw_state("NO_MEDIA_PRESENT"), Some(Raw::Stopped));
        assert_eq!(raw_state("TRANSITIONING"), Some(Raw::Loading));
        assert_eq!(raw_state("weird"), None);
    }
}
