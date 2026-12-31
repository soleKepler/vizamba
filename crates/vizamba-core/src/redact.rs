//! Taking secrets out of a log before the user shares it: whole addresses (they carry the login's token and salt) and the
//! values of anything that names a password, a token or a salt.

const SECRET: [&str; 6] = ["password", "passwd", "token", "salt", "secret", "authorization"];

pub fn redact(text: &str) -> String {
    text.lines().map(line).collect::<Vec<_>>().join("\n")
}

fn line(l: &str) -> String {
    let mut hide_next = false;
    l.split(' ')
        .map(|word| {
            if std::mem::take(&mut hide_next) && !word.is_empty() {
                return "<hidden>".to_string();
            }
            if let Some(at) = word.find("://") {
                // Keep what stood before the address (a bracket, `url=`), drop the address itself.
                let before = word[..at].char_indices().rev().find(|(_, c)| !c.is_ascii_alphanumeric() && *c != '+' && *c != '-');
                let start = before.map_or(0, |(i, c)| i + c.len_utf8());
                return format!("{}<address>", &word[..start]);
            }
            let lower = word.to_ascii_lowercase();
            if let Some(key) = SECRET.iter().find(|k| lower.contains(*k)) {
                let end = lower.find(key).unwrap_or(0) + key.len();
                if let Some(sep) = word[end..].find(['=', ':']) {
                    let cut = end + sep + 1;
                    if word[cut..].trim_matches(['"', '\'']).is_empty() {
                        hide_next = true;
                        return word.to_string();
                    }
                    return format!("{}<hidden>", &word[..cut]);
                }
            }
            word.to_string()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_wide_character_before_an_address_is_kept_and_nothing_breaks() {
        assert_eq!(super::redact("failed “https://music.example.com” é://x"), "failed “<address> é<address>");
    }

    #[test]
    fn addresses_and_secrets_leave_the_log() {
        let log = "GET https://music.example.com/rest/ping.view?u=me&t=abc123&s=salt9 failed\nurl=(http://10.0.0.2:4533/x) password: hunter2 token=abcdef \"salt\":\"qqq\" ok";
        let clean = super::redact(log);
        for secret in ["music.example.com", "abc123", "salt9", "10.0.0.2", "hunter2", "abcdef", "qqq"] {
            assert!(!clean.contains(secret), "{secret} is in {clean}");
        }
        assert!(clean.contains("failed") && clean.contains("<address>") && clean.contains("password: <hidden>") && clean.ends_with("ok"));
    }
}
