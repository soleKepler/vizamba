//! The outputs the system has now, which one it plays to, and what kind of thing each is. On Linux PipeWire is asked
//! (`pw-dump`); elsewhere, and without it, the audio library's own list.

use cpal::traits::{DeviceTrait, HostTrait};

/// What an output is, as far as the system and its name say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Speaker,
    /// Earphones or headphones: something to listen with, no microphone of its own that we know of.
    Earphones,
    /// Headphones with a microphone arm: a headset.
    Headset,
}

/// One output: a name that stays the same for that device, what to call it, and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub id: String,
    pub name: String,
    pub kind: Kind,
}

/// Everything there is to play to, and the one the system plays to now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Seen {
    pub all: Vec<Found>,
    pub current: Option<String>,
}

/// What happened to the output the sound went to, judged from a fresh look at the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moved {
    /// It is still the one in use.
    Same,
    /// The sound goes to another output that exists while the old one is still there: the user chose it, the system's
    /// default changed, or a device that was connected took over.
    Changed,
    /// The old output is gone (headphones pulled out, a Bluetooth device switched off or out of reach).
    Unplugged,
}

/// Tell an unplugged output from a change of output. `before` is the id of the output that was in use (`None` when it
/// was never known: nothing can be said, so it counts as the same).
pub fn moved(before: Option<&str>, now: &Seen) -> Moved {
    let Some(before) = before else { return Moved::Same };
    if now.current.as_deref() == Some(before) {
        Moved::Same
    } else if now.all.iter().any(|f| f.id == before) {
        Moved::Changed
    } else {
        Moved::Unplugged
    }
}

/// The host that plays to the system's own choice. On Linux that stays ALSA (which PipeWire and PulseAudio answer through
/// their plugin, and which follows the system's default), although the library would put PulseAudio first now that it is
/// built in: only a chosen output goes through PulseAudio, so what plays by default does not change.
pub(crate) fn system_host() -> cpal::Host {
    #[cfg(target_os = "linux")]
    if let Ok(host) = cpal::host_from_id(cpal::HostId::Alsa) {
        return host;
    }
    cpal::default_host()
}

/// The output device `id` names, or the system's default for `None`. Only Vizamba's own stream is pointed there: the system's
/// choice stays as it is. On Linux a chosen output is opened through the PulseAudio protocol (PipeWire answers it too, and the
/// library speaks it itself, so nothing more has to be installed); the ids are the ones [`outputs`] gives.
pub(crate) fn open(id: Option<&str>) -> anyhow::Result<cpal::Device> {
    use anyhow::Context;
    let Some(id) = id else {
        return system_host().default_output_device().context("no output device");
    };
    #[cfg(target_os = "linux")]
    let (host, wanted) = (cpal::host_from_id(cpal::HostId::PulseAudio).context("the sound server cannot be asked for an output")?, format!("pulseaudio:{id}"));
    #[cfg(not(target_os = "linux"))]
    let (host, wanted) = (system_host(), id.to_string());
    let mut devices = host.output_devices().context("the outputs cannot be listed")?;
    devices.find(|d| d.id().is_ok_and(|i| i.to_string() == wanted)).with_context(|| format!("the output {id} is not there"))
}

/// The same judgement when the user chose an output in Vizamba (`pick`): the sound is meant to be there whatever the system's
/// default is, so a pick that is still listed has not moved; one that is gone is judged as any other output that went away.
pub fn moved_with_pick(before: Option<&str>, pick: Option<&str>, now: &Seen) -> Moved {
    match pick {
        Some(p) if now.all.iter().any(|f| f.id == p) => Moved::Same,
        _ => moved(before, now),
    }
}

pub fn outputs() -> Seen {
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = std::process::Command::new("pw-dump").output() {
            if let Some(seen) = out.status.success().then(|| from_pipewire(&out.stdout)).flatten() {
                return seen;
            }
        }
        // Without PipeWire the library lists every ALSA pseudo device, so only the default one is named.
        let all: Vec<Found> = system_host().default_output_device().and_then(|d| found(&d)).into_iter().collect();
        Seen { current: all.first().map(|f| f.id.clone()), all }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let host = system_host();
        let current = host.default_output_device().and_then(|d| found(&d));
        let mut all: Vec<Found> = host.output_devices().map(|list| list.filter_map(|d| found(&d)).collect()).unwrap_or_default();
        if let Some(c) = &current {
            if !all.iter().any(|f| f.id == c.id) {
                all.push(c.clone());
            }
        }
        Seen { current: current.map(|c| c.id), all }
    }
}

fn found(device: &cpal::Device) -> Option<Found> {
    let name = device.description().ok()?.name().to_string();
    let id = device.id().map(|i| i.to_string()).unwrap_or_else(|_| name.clone());
    let kind = kind_of(&name, None, false, false);
    Some(Found { id, name, kind })
}

/// The kind from the name first (earbuds with a microphone are still earphones), then what the system says it is, then its
/// ports: headphones that come with a headset microphone are a headset.
fn kind_of(name: &str, form: Option<&str>, headphone_port: bool, headset_mic: bool) -> Kind {
    let name = name.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if says(&["headset"]) {
        Kind::Headset
    } else if says(&["earphone", "earbud", "earpod", "airpod", "buds", "in-ear"]) {
        Kind::Earphones
    } else if matches!(form, Some("headset" | "hands-free")) {
        Kind::Headset
    } else if matches!(form, Some("headphone")) {
        Kind::Earphones
    } else if says(&["headphone"]) || headphone_port {
        if headset_mic {
            Kind::Headset
        } else {
            Kind::Earphones
        }
    } else {
        Kind::Speaker
    }
}

#[cfg(target_os = "linux")]
fn from_pipewire(dump: &[u8]) -> Option<Seen> {
    use serde_json::Value;
    let objects: Vec<Value> = serde_json::from_slice(dump).ok()?;
    let props = |o: &Value| o.pointer("/info/props").cloned().unwrap_or(Value::Null);
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    let current = objects
        .iter()
        .filter(|o| o.pointer("/props/metadata.name").and_then(Value::as_str) == Some("default"))
        .flat_map(|o| o.get("metadata").and_then(Value::as_array).into_iter().flatten())
        .find(|m| m.get("key").and_then(Value::as_str) == Some("default.audio.sink"))
        .and_then(|m| m.pointer("/value/name").and_then(Value::as_str))
        .map(str::to_string);
    let mut all = Vec::new();
    for node in &objects {
        let p = props(node);
        if p.get("media.class").and_then(Value::as_str) != Some("Audio/Sink") {
            continue;
        }
        let Some(id) = text(&p, "node.name") else { continue };
        let name = text(&p, "node.description").unwrap_or_else(|| id.clone());
        let device = p.get("device.id").and_then(Value::as_u64).and_then(|n| objects.iter().find(|o| o.get("id").and_then(Value::as_u64) == Some(n)));
        let form = text(&p, "device.form-factor").or_else(|| device.and_then(|d| text(&props(d), "device.form-factor")));
        // The ports plugged into now; a built-in card lists headphone ports whether or not anything is in them.
        let ports: Vec<(&str, &str)> = device
            .and_then(|d| d.pointer("/info/params/EnumRoute").and_then(Value::as_array))
            .into_iter()
            .flatten()
            .filter(|r| r.get("available").and_then(Value::as_str) != Some("no"))
            .filter_map(|r| {
                let info = r.get("info")?.as_array()?;
                let kind = info.iter().position(|v| v.as_str() == Some("port.type")).and_then(|i| info.get(i + 1)?.as_str())?;
                Some((r.get("direction")?.as_str()?, kind))
            })
            .collect();
        // Only a USB or Bluetooth device is judged by its ports: a built-in card is speakers and jacks in one.
        let own_device = device.is_some_and(|d| matches!(props(d).get("device.bus").and_then(Value::as_str), Some("usb" | "bluetooth")));
        let headphone_port = own_device && ports.iter().any(|(way, kind)| *way == "Output" && matches!(*kind, "headphones" | "headset"));
        let headset_mic = own_device && ports.iter().any(|(way, kind)| *way == "Input" && *kind == "headset");
        let kind = kind_of(&name, form.as_deref(), headphone_port, headset_mic);
        all.push(Found { id, name, kind });
    }
    (!all.is_empty()).then_some(Seen { all, current })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_told_from_an_unplugged_output() {
        let out = |id: &str| Found { id: id.into(), name: id.into(), kind: Kind::Speaker };
        let seen = Seen { all: vec![out("speakers"), out("headphones")], current: Some("speakers".into()) };
        assert_eq!(moved(Some("speakers"), &seen), Moved::Same);
        assert_eq!(moved(Some("headphones"), &seen), Moved::Changed, "the old one is still there");
        assert_eq!(moved(Some("bluetooth"), &seen), Moved::Unplugged, "the old one is gone");
        assert_eq!(moved(None, &seen), Moved::Same, "nothing was known before");
    }

    #[test]
    fn the_name_says_most() {
        assert_eq!(kind_of("EarPods Analog Stereo", None, true, true), Kind::Earphones);
        assert_eq!(kind_of("HyperX Cloud", None, true, true), Kind::Headset);
        assert_eq!(kind_of("WH-1000XM4", Some("headphone"), false, false), Kind::Earphones);
        assert_eq!(kind_of("Jabra Evolve", Some("headset"), false, false), Kind::Headset);
        assert_eq!(kind_of("Built-in Audio Analog Stereo", None, false, false), Kind::Speaker);
    }

    #[test]
    fn a_chosen_output_is_judged_by_its_own_presence() {
        let found = |id: &str| Found { id: id.into(), name: id.into(), kind: Kind::Speaker };
        let seen = Seen { all: vec![found("speakers"), found("headphones")], current: Some("speakers".into()) };
        // Headphones chosen while the system plays to the speakers: nothing moved.
        assert_eq!(moved_with_pick(Some("headphones"), Some("headphones"), &seen), Moved::Same);
        // The chosen output is gone, the system's still there: unplugged, not "changed".
        let gone = Seen { all: vec![found("speakers")], current: Some("speakers".into()) };
        assert_eq!(moved_with_pick(Some("headphones"), Some("headphones"), &gone), Moved::Unplugged);
        // Nothing chosen: as before.
        assert_eq!(moved_with_pick(Some("speakers"), None, &seen), Moved::Same);
        assert_eq!(moved_with_pick(Some("headphones"), None, &seen), Moved::Changed);
    }

    #[test]
    fn an_output_that_is_not_there_cannot_be_opened() {
        assert!(open(Some("no-such-output-anywhere")).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn every_sink_pipewire_has_is_listed() {
        let dump = br#"[
          {"id": 1, "type": "PipeWire:Interface:Metadata", "props": {"metadata.name": "default"},
           "metadata": [{"key": "default.audio.sink", "value": {"name": "usb.pods"}}]},
          {"id": 2, "info": {"props": {"media.class": "Audio/Device", "device.bus": "usb"},
           "params": {"EnumRoute": [{"direction": "Output", "available": "unknown", "info": [1, "port.type", "headphones"]},
                                     {"direction": "Input", "available": "unknown", "info": [1, "port.type", "headset"]}]}}},
          {"id": 3, "info": {"props": {"media.class": "Audio/Sink", "node.name": "usb.pods", "node.description": "Game One", "device.id": 2}}},
          {"id": 4, "info": {"props": {"media.class": "Audio/Sink", "node.name": "hdmi"}}},
          {"id": 5, "info": {"props": {"media.class": "Audio/Source", "node.name": "mic"}}}
        ]"#;
        let seen = from_pipewire(dump).unwrap();
        assert_eq!(seen.current.as_deref(), Some("usb.pods"));
        assert_eq!(seen.all, vec![
            Found { id: "usb.pods".into(), name: "Game One".into(), kind: Kind::Headset },
            Found { id: "hdmi".into(), name: "hdmi".into(), kind: Kind::Speaker },
        ]);
    }
}
