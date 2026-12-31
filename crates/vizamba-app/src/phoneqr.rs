use qrcode::{Color, EcLevel, QrCode};

/// Everything but letters, digits and `-._~` is written as `%XX`, so any password survives the trip.
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The address the code holds. `activity` is left out when it is `None` or empty.
pub fn payload(server: &str, user: &str, password: &str, activity: Option<&str>) -> String {
    let mut s = format!("vizamba://connect?server={}&user={}&password={}", encode(server.trim()), encode(user), encode(password));
    if let Some(a) = activity.map(str::trim).filter(|a| !a.is_empty()) {
        s.push_str("&activity=");
        s.push_str(&encode(a));
    }
    s
}

/// The code as pixels (RGBA): `module` pixels to a square and four squares of quiet zone all round, dark ink on light paper (a code
/// must be dark on light to be read, whatever the theme).
pub fn image(payload: &str, module: u32, ink: [u8; 4], paper: [u8; 4]) -> Option<(u32, u32, Vec<u8>)> {
    // Medium error correction: the long address of a server still fits a code a phone reads from across a desk.
    let code = QrCode::with_error_correction_level(payload.as_bytes(), EcLevel::M).ok()?;
    let width = code.width() as u32;
    let side = (width + 8) * module;
    let colors = code.to_colors();
    let mut px = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let (mx, my) = (x / module, y / module);
            let dark = mx >= 4 && my >= 4 && mx < width + 4 && my < width + 4 && colors[((my - 4) * width + (mx - 4)) as usize] == Color::Dark;
            px.extend_from_slice(if dark { &ink } else { &paper });
        }
    }
    Some((side, side, px))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the Android side does: split at `&`, then undo the `%XX`.
    fn decode(s: &str) -> Vec<(String, String)> {
        let query = s.strip_prefix("vizamba://connect?").unwrap();
        query
            .split('&')
            .map(|pair| {
                let (k, v) = pair.split_once('=').unwrap();
                let bytes = v.as_bytes();
                let mut out = Vec::new();
                let mut i = 0;
                while i < bytes.len() {
                    if bytes[i] == b'%' {
                        out.push(u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap(), 16).unwrap());
                        i += 3;
                    } else {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
                (k.to_string(), String::from_utf8(out).unwrap())
            })
            .collect()
    }

    #[test]
    fn every_character_of_a_login_survives_the_code() {
        let p = payload("https://music.example.com:4533/path", "ali ce", "p&ss=w0rd?#%ü 日本", Some("https://activity.example.com"));
        let back = decode(&p);
        assert_eq!(back[0], ("server".into(), "https://music.example.com:4533/path".into()));
        assert_eq!(back[1], ("user".into(), "ali ce".into()));
        assert_eq!(back[2], ("password".into(), "p&ss=w0rd?#%ü 日本".into()));
        assert_eq!(back[3], ("activity".into(), "https://activity.example.com".into()));
    }

    #[test]
    fn the_activity_service_is_only_in_the_code_when_asked_for() {
        assert!(!payload("https://s", "u", "p", None).contains("activity"));
        assert!(!payload("https://s", "u", "p", Some("  ")).contains("activity"));
        assert!(payload("https://s", "u", "p", Some("https://a")).contains("&activity="));
    }

    /// Writes the picture of a code to /tmp so another reader (zbarimg) can check it: `cargo test -p vizamba-app phoneqr -- --ignored`.
    #[test]
    #[ignore]
    fn write_a_code_for_another_reader() {
        let p = payload("https://music.example.com:4533", "alice", "p&ss=w0rd?#%ü", Some("https://activity.example.com"));
        let (w, h, px) = image(&p, 8, [0, 0, 0, 255], [242, 242, 242, 255]).unwrap();
        image::save_buffer("/tmp/vizamba-qr-test.png", &px, w, h, image::ColorType::Rgba8).unwrap();
        std::fs::write("/tmp/vizamba-qr-test.txt", p).unwrap();
    }

    #[test]
    fn the_image_is_a_square_with_a_quiet_zone() {
        let (w, h, px) = image(&payload("https://s.example", "u", "p", None), 4, [0, 0, 0, 255], [255, 255, 255, 255]).unwrap();
        assert_eq!(w, h);
        assert_eq!(px.len(), (w * h * 4) as usize);
        // The corner is in the quiet zone: paper.
        assert_eq!(&px[..4], &[255, 255, 255, 255]);
        // Some of it is ink.
        assert!(px.chunks(4).any(|p| p[0] == 0));
    }
}
