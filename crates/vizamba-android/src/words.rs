use vizamba_core::{activity as act, mixes::RunError, update};

pub const UNREACHABLE: &str = "The Activity service cannot be reached.";
pub const FAILED: &str = "The Activity service could not do that.";
pub const NOT_SET_UP: &str = "The Activity service is not set up.";
pub const NOT_CONNECTED: &str = "Not connected";
pub const SERVER: &str = "The music server could not do that.";
pub const BAD_CODE: &str = "That is not a Vizamba sign-in code.";
pub const TOO_OLD_TO_PAIR: &str = "The Activity service is too old to carry a sign-in. It needs version 0.3.1 or newer.";

/// Sentences that are written for people already and pass as they are.
const KEPT: [&str; 4] = [BAD_CODE, TOO_OLD_TO_PAIR, SERVER, "The Activity service works with Navidrome and other Subsonic servers only."];

/// The sentence for what a call to the Activity service failed with (the bridge carries errors as their text).
pub fn service(error: &str) -> &'static str {
    use act::Error as E;
    let network = E::Network(String::new()).to_string();
    if error.starts_with(network.trim_end_matches(')')) {
        return UNREACHABLE;
    }
    let known = [
        (E::BadAddress, "The Activity service address is not valid."),
        (E::Refused, "The Activity service did not accept the login."),
        (E::SessionExpired, "The Activity service asks to sign in again."),
        (E::BadResponse, "The Activity service sent something unexpected."),
        (E::LocalId, "That is only on this device, so the Activity service is not told about it."),
    ];
    if let Some((_, words)) = known.iter().find(|(e, _)| e.to_string() == error) {
        return words;
    }
    match error {
        "not connected" => NOT_CONNECTED,
        "the activity service is not set up" => NOT_SET_UP,
        other => KEPT.iter().find(|k| **k == other).copied().unwrap_or(FAILED),
    }
}

/// A mixes run fails at the music server or at the service: the two are told apart while the error still says which.
pub fn mixes(error: RunError) -> String {
    match error {
        RunError::Server(e) => {
            log::warn!("mixes, music server: {e}");
            SERVER.to_string()
        }
        RunError::Service(e) => e.to_string(),
    }
}

pub fn update(error: update::Error) -> String {
    use update::Error as E;
    log::warn!("update: {error}");
    match error {
        E::Network(_) => "The update server cannot be reached.".into(),
        E::Status(_) => "The update server answered with an error.".into(),
        E::Format(_) => "The update server sent something unexpected.".into(),
        E::Disk(_) => "The update could not be saved.".into(),
        E::RateLimited { .. } => "GitHub is limiting update checks from this network. Try again later.".into(),
        written @ (E::TooBig | E::Signature | E::Mismatch) => written.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_service_error_shows_the_library_s_own_text() {
        let network = act::Error::Network("error sending request for url: dns error".into()).to_string();
        assert_eq!(service(&network), UNREACHABLE);
        for e in [act::Error::BadAddress, act::Error::Refused, act::Error::SessionExpired, act::Error::BadResponse, act::Error::LocalId] {
            let shown = service(&e.to_string());
            assert!(shown != FAILED && shown.starts_with(char::is_uppercase), "{e}: {shown}");
        }
        assert_eq!(service("database error: disk I/O"), FAILED);
        assert_eq!(service("not connected"), NOT_CONNECTED);
        assert_eq!(service("the activity service is not set up"), NOT_SET_UP);
    }

    #[test]
    fn written_sentences_pass_as_they_are() {
        for words in KEPT {
            assert_eq!(service(words), words);
        }
    }

    #[test]
    fn an_update_that_cannot_be_fetched_says_so_without_detail() {
        assert_eq!(update(update::Error::Network("tls handshake eof".into())), "The update server cannot be reached.");
    }
}
