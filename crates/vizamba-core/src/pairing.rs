use aes_gcm::aead::{Aead, KeyInit, OsRng, Payload};
use aes_gcm::{AeadCore, Aes256Gcm, Key, Nonce};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};

/// What is handed over: the music server, the login and, when it was asked for, the Activity service.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Login {
    pub server: String,
    pub user: String,
    pub password: String,
    pub activity: Option<String>,
}

impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Login").field("server", &self.server).field("user", &self.user).field("password", &"***").field("activity", &self.activity).finish()
    }
}

const VERSION: u8 = 1;

/// What the device that wants a login keeps while it waits: the id the sealed login will be left under and the key it is sealed with.
pub struct Pairing {
    pub id: String,
    key: [u8; 32],
}

impl std::fmt::Debug for Pairing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pairing").field("id", &self.id).field("key", &"***").finish()
    }
}

/// What a scanned pairing code holds.
#[derive(Clone, PartialEq, Eq)]
pub struct PairLink {
    pub id: String,
    key: [u8; 32],
    /// The Activity service the code says to leave the login with.
    pub service: String,
}

impl std::fmt::Debug for PairLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairLink").field("id", &self.id).field("service", &self.service).finish_non_exhaustive()
    }
}

impl Pairing {
    /// A new pairing: a 128 bit id and a 256 bit key, both random.
    pub fn new() -> Pairing {
        let mut id = [0u8; 16];
        let mut key = [0u8; 32];
        aes_gcm::aead::rand_core::RngCore::fill_bytes(&mut OsRng, &mut id);
        aes_gcm::aead::rand_core::RngCore::fill_bytes(&mut OsRng, &mut key);
        Pairing { id: B64.encode(id), key }
    }

    /// The address the QR code holds: `vizamba://pair?id=...&key=...&service=...`.
    pub fn link(&self, service: &str) -> String {
        let mut url = url::Url::parse("vizamba://pair").expect("a fixed address");
        url.query_pairs_mut().append_pair("id", &self.id).append_pair("key", &B64.encode(self.key)).append_pair("service", service);
        url.to_string()
    }

    /// Opens what the other device left (None when it is not what this pairing sealed).
    pub fn open(&self, sealed: &[u8]) -> Option<Login> {
        let (&version, rest) = sealed.split_first()?;
        if version != VERSION || rest.len() < 12 + 16 {
            return None;
        }
        let (nonce, cipher) = rest.split_at(12);
        let plain = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.key)).decrypt(Nonce::from_slice(nonce), Payload { msg: cipher, aad: self.id.as_bytes() }).ok()?;
        serde_json::from_slice(&plain).ok()
    }
}

impl Default for Pairing {
    fn default() -> Self {
        Pairing::new()
    }
}

/// Reads a scanned pairing code (None when it is something else).
pub fn parse_link(text: &str) -> Option<PairLink> {
    let url = url::Url::parse(text.trim()).ok()?;
    if !matches!(url.scheme(), "vizamba" | "soundera") || url.host_str() != Some("pair") {
        return None;
    }
    let get = |name: &str| url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
    let id = get("id")?;
    let key: [u8; 32] = B64.decode(get("key")?).ok()?.try_into().ok()?;
    let service = get("service")?;
    // The id is what the service accepts: 22 characters of base64url.
    if id.len() != 22 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return None;
    }
    Some(PairLink { id, key, service })
}

impl PairLink {
    /// Seals `login` for the device that showed the code.
    pub fn seal(&self, login: &Login) -> Vec<u8> {
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.key));
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let plain = serde_json::to_vec(login).expect("a login is plain text");
        let sealed = cipher.encrypt(&nonce, Payload { msg: &plain, aad: self.id.as_bytes() }).expect("sealing cannot fail");
        let mut out = vec![VERSION];
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&sealed);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login() -> Login {
        Login { server: "https://music.example.com".into(), user: "alice".into(), password: "p&ss=w0rd?#ü".into(), activity: Some("https://activity.example.com".into()) }
    }

    #[test]
    fn a_login_sealed_from_the_code_opens_on_the_device_that_showed_it() {
        let pairing = Pairing::new();
        let link = parse_link(&pairing.link("https://activity.example.com")).expect("the code reads back");
        assert_eq!(link.id, pairing.id);
        assert_eq!(link.service, "https://activity.example.com");
        assert_eq!(pairing.open(&link.seal(&login())), Some(login()));
    }

    #[test]
    fn what_is_sealed_for_another_pairing_does_not_open() {
        let (a, b) = (Pairing::new(), Pairing::new());
        let sealed = parse_link(&a.link("https://s.example")).unwrap().seal(&login());
        assert_eq!(b.open(&sealed), None);
        // Nor does a damaged one.
        let mut damaged = sealed.clone();
        *damaged.last_mut().unwrap() ^= 1;
        assert_eq!(a.open(&damaged), None);
        assert_eq!(a.open(&[]), None);
    }

    #[test]
    fn sealed_bytes_hold_no_part_of_the_login() {
        let a = Pairing::new();
        let sealed = parse_link(&a.link("https://s.example")).unwrap().seal(&login());
        assert!(!sealed.windows(5).any(|w| w == b"alice"));
        assert!(!sealed.windows(8).any(|w| w == b"password"));
    }

    #[test]
    fn only_a_pairing_code_is_read_as_one() {
        assert!(parse_link("https://example.com").is_none());
        assert!(parse_link("vizamba://connect?server=x&user=y&password=z").is_none());
        assert!(parse_link("vizamba://pair?id=short&key=AAAA&service=https%3A%2F%2Fs").is_none());
    }

    #[test]
    fn a_code_from_before_the_rename_is_still_read() {
        let a = Pairing::new();
        let old = a.link("https://s.example").replacen("vizamba:", "soundera:", 1);
        assert!(old.starts_with("soundera://pair?"));
        assert_eq!(a.open(&parse_link(&old).unwrap().seal(&login())), Some(login()));
    }

    #[test]
    fn nothing_prints_the_key_or_the_password() {
        let p = Pairing::new();
        assert!(!format!("{p:?}").contains(&B64.encode(p.key)));
        assert!(!format!("{:?}", login()).contains("w0rd"));
    }
}
