//! The server password lives in the system keyring (KDE Wallet, GNOME Keyring,
//! Windows Credential Manager, ...), never in a file of ours.

const SERVICE: &str = "vizamba";
/// What the program was called before it was renamed, the latest first: a password saved then is still found (and
/// moved to the new name the first time it is read).
const OLD_SERVICES: [&str; 2] = ["soundera", "soundgaze"];

/// Passwords are filed under the user and server address, so two accounts do not clash.
fn account(url: &str, user: &str) -> String {
    format!("{user}@{}", url.trim().trim_end_matches('/'))
}

pub fn save(url: &str, user: &str, password: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(SERVICE, &account(url, user)).map_err(|e| e.to_string())?;
    entry.set_password(password).map_err(|e| e.to_string())
}

pub fn load(url: &str, user: &str) -> Option<String> {
    if let Some(found) = keyring::Entry::new(SERVICE, &account(url, user)).ok().and_then(|e| e.get_password().ok()) {
        return Some(found);
    }
    let (old, found) = OLD_SERVICES.iter().find_map(|service| {
        let old = keyring::Entry::new(service, &account(url, user)).ok()?;
        let found = old.get_password().ok()?;
        Some((old, found))
    })?;
    if save(url, user, &found).is_ok() {
        let _ = old.delete_credential();
    }
    Some(found)
}

pub fn forget(url: &str, user: &str) {
    for service in std::iter::once(SERVICE).chain(OLD_SERVICES) {
        if let Ok(entry) = keyring::Entry::new(service, &account(url, user)) {
            let _ = entry.delete_credential();
        }
    }
}

/// A password that cannot leak through `{:?}` (messages are `Debug`).
#[derive(Clone)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(***)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accounts_are_filed_by_user_and_server() {
        assert_eq!(account("https://music.example.com/", "alice"), "alice@https://music.example.com");
        assert_ne!(account("https://a.example", "alice"), account("https://b.example", "alice"));
    }

    #[test]
    fn a_secret_never_prints() {
        assert_eq!(format!("{:?}", Secret("hunter2".into())), "Secret(***)");
        assert!(!format!("{:?}", vec![Secret("hunter2".into())]).contains("hunter2"));
    }

    /// Needs a running keyring service (KDE Wallet, GNOME Keyring); run with `--ignored`.
    #[test]
    #[ignore]
    fn the_real_keyring_stores_and_forgets() {
        let (url, user) = ("https://test.invalid", "vizamba-test");
        save(url, user, "not-a-real-password").unwrap();
        assert_eq!(load(url, user).as_deref(), Some("not-a-real-password"));
        forget(url, user);
        assert_eq!(load(url, user), None);
    }
}
