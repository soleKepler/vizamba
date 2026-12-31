//! DIDL-Lite: the description of one song that UPnP players are given beside its address.

use crate::Media;

/// Escapes text for XML (element content and attribute values).
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Control characters other than tab, new line and carriage return are not allowed in XML 1.0.
            c if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

/// `H:MM:SS` as UPnP writes times.
pub fn hms(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

/// Reads `H:MM:SS` or `H:MM:SS.fff` (an optional leading `+`), as milliseconds. `NOT_IMPLEMENTED` and the like give none.
pub fn parse_hms(text: &str) -> Option<u64> {
    let t = text.trim().trim_start_matches('+');
    let mut parts = t.split(':');
    let (h, m, s) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let (h, m): (u64, u64) = (h.parse().ok()?, m.parse().ok()?);
    let s: f64 = s.parse().ok()?;
    // The numbers are the speaker's own: a wild one must not overflow.
    (s.is_finite() && s >= 0.0).then(|| h.saturating_mul(3600).saturating_add(m.saturating_mul(60)).saturating_mul(1000).saturating_add((s * 1000.0).round() as u64))
}

/// The DIDL-Lite document for `media` (not yet escaped for use inside a SOAP argument: the SOAP builder does that).
pub fn didl_lite(media: &Media) -> String {
    let mut res = format!("<res protocolInfo=\"http-get:*:{}:*\"", escape(&media.mime));
    if let Some(ms) = media.duration_ms {
        res.push_str(&format!(" duration=\"{}\"", hms(ms)));
    }
    res.push('>');
    res.push_str(&escape(&media.url));
    res.push_str("</res>");
    let mut item = format!("<dc:title>{}</dc:title><upnp:class>object.item.audioItem.musicTrack</upnp:class>", escape(&media.title));
    if !media.artist.is_empty() {
        item.push_str(&format!("<upnp:artist>{0}</upnp:artist><dc:creator>{0}</dc:creator>", escape(&media.artist)));
    }
    if !media.album.is_empty() {
        item.push_str(&format!("<upnp:album>{}</upnp:album>", escape(&media.album)));
    }
    if let Some(art) = &media.art_url {
        item.push_str(&format!("<upnp:albumArtURI>{}</upnp:albumArtURI>", escape(art)));
    }
    item.push_str(&res);
    format!(
        "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\"><item id=\"0\" parentID=\"-1\" restricted=\"1\">{item}</item></DIDL-Lite>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song() -> Media {
        Media {
            url: "http://192.168.1.5:4533/rest/stream?id=a&u=me&t=abc&s=def".into(),
            mime: "audio/flac".into(),
            title: "Tom & Jerry <live>".into(),
            artist: "Ana \"A\"".into(),
            album: "It's".into(),
            art_url: Some("http://192.168.1.5:4533/rest/getCoverArt?id=c&u=me".into()),
            duration_ms: Some(225_000),
        }
    }

    #[test]
    fn escaping_covers_the_five_characters_and_drops_controls() {
        assert_eq!(escape("a&b<c>d\"e'f"), "a&amp;b&lt;c&gt;d&quot;e&apos;f");
        assert_eq!(escape("x\u{0}y\u{7}z\tw"), "xyz\tw");
    }

    #[test]
    fn a_wild_clock_from_a_speaker_does_not_overflow() {
        assert_eq!(parse_hms("18446744073709551615:00:00"), Some(u64::MAX));
        assert_eq!(parse_hms("0:18446744073709551615:00"), Some(u64::MAX));
    }

    #[test]
    fn times_are_written_and_read() {
        assert_eq!(hms(0), "0:00:00");
        assert_eq!(hms(225_000), "0:03:45");
        assert_eq!(hms(3_725_999), "1:02:05");
        assert_eq!(parse_hms("0:03:45"), Some(225_000));
        assert_eq!(parse_hms("00:03:45.500"), Some(225_500));
        assert_eq!(parse_hms("+0:00:01"), Some(1000));
        assert_eq!(parse_hms("NOT_IMPLEMENTED"), None);
        assert_eq!(parse_hms("1:2"), None);
        assert_eq!(parse_hms("1:2:3:4"), None);
    }

    #[test]
    fn the_document_is_well_formed_and_holds_the_song() {
        let xml = didl_lite(&song());
        let doc = roxmltree::Document::parse(&xml).expect("well-formed");
        let text = |tag: &str| doc.descendants().find(|n| n.tag_name().name() == tag).and_then(|n| n.text()).map(str::to_string);
        assert_eq!(text("title").as_deref(), Some("Tom & Jerry <live>"));
        assert_eq!(text("artist").as_deref(), Some("Ana \"A\""));
        assert_eq!(text("album").as_deref(), Some("It's"));
        assert_eq!(text("class").as_deref(), Some("object.item.audioItem.musicTrack"));
        // The address keeps its ampersands once read back.
        assert_eq!(text("res").as_deref(), Some("http://192.168.1.5:4533/rest/stream?id=a&u=me&t=abc&s=def"));
        let res = doc.descendants().find(|n| n.tag_name().name() == "res").unwrap();
        assert_eq!(res.attribute("protocolInfo"), Some("http-get:*:audio/flac:*"));
        assert_eq!(res.attribute("duration"), Some("0:03:45"));
    }
}
