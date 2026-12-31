//! Internet radio for the phone: the same stations and the same stream code as the computer's (`vizamba_core::radio`). The
//! stream is fetched into a live feed and the engine plays the feed's path like a file; Kotlin asks for the stream's title line.
//! A station is never a song of the library: nothing here touches the cache, the plays or the server's counts.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{json, Value};
use vizamba_audio::live::Feed;
use vizamba_core::radio;

use crate::session::Session;

/// The station that is on: what is shared with the task that fetches it.
struct Live {
    stop: Arc<AtomicBool>,
    title: Arc<Mutex<Option<String>>>,
}

static LIVE: Mutex<Option<Live>> = Mutex::new(None);

fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().expect("a runtime for the radio"))
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Let the station that is on go (its stream is dropped).
pub fn stop() {
    if let Some(live) = lock(&LIVE).take() {
        live.stop.store(true, Ordering::Release);
    }
}

/// Start fetching the station at `url`; the answer is the path to give the engine, or an empty string when the address is not a
/// web address. Any station on before is let go.
pub fn open(url: &str) -> String {
    stop();
    // The fetching checks the address again; this only keeps a bad one from opening a feed that never fills.
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return String::new();
    }
    let feed = Arc::new(vizamba_audio::live::open());
    let path = feed.path().to_string_lossy().into_owned();
    let (stop_flag, title) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)));
    *lock(&LIVE) = Some(Live { stop: stop_flag.clone(), title: title.clone() });
    let (url, fetching): (String, Arc<Feed>) = (url.to_string(), feed);
    runtime().spawn(async move {
        let result = radio::pump(&url, &fetching, &stop_flag, move |t| *lock(&title) = Some(t)).await;
        if let Err(e) = result {
            log::warn!("radio: {e}");
        }
    });
    path
}

/// The title line the station sends now, as "Artist\nTitle" (just the title without an artist); empty when it sends none.
pub fn title() -> String {
    let latest = lock(&LIVE).as_ref().and_then(|l| lock(&l.title).clone());
    match latest.as_deref().and_then(radio::now_playing) {
        Some(n) => match n.artist {
            Some(a) => format!("{a}\n{}", n.title),
            None => n.title,
        },
        None => String::new(),
    }
}

impl Session {
    /// The server's stations as JSON: `[{"id", "name", "streamUrl"}]`, or `{"error": words}`.
    pub fn radio_stations(&self) -> Value {
        let Some(client) = self.client.clone() else { return json!({ "error": "no server" }) };
        match self.rt.block_on(client.radio_stations()) {
            Ok(list) => Value::Array(list.into_iter().map(|s| json!({ "id": s.id, "name": s.name, "streamUrl": s.stream_url })).collect()),
            Err(e) => json!({ "error": e.to_string() }),
        }
    }
}

/// What a test of the server's address found, as JSON for the phone's words: `{"code", "server", "version", "millis", "status",
/// "words"}` (`vizamba_core::reach::Finding`; the phone writes the sentences, in the user's language).
pub fn reach_json(found: &vizamba_core::reach::Finding) -> Value {
    use vizamba_core::reach::Finding;
    let mut v = json!({ "code": found.code() });
    match found {
        Finding::Reached { server, version, millis } => {
            v["server"] = json!(server);
            v["version"] = json!(version);
            v["millis"] = json!(millis);
        }
        Finding::HttpStatus(code) => v["status"] = json!(code),
        Finding::ServerSays(words) | Finding::BadAddress(words) | Finding::Other(words) => v["words"] = json!(words),
        _ => {}
    }
    v
}

/// Why a sync could not read from the server: what Test would find (JSON) where that holds for a server that has answered
/// before; a reply that cannot be read is said so; anything else (this phone's own storage) is the error itself.
pub fn sync_failure(error: vizamba_core::subsonic::Error) -> String {
    use vizamba_core::reach::{self, Finding};
    use vizamba_core::subsonic::Error;
    let unreadable = matches!(error, Error::BadResponse(_) | Error::Http(_));
    let raw = error.to_string();
    match reach::find(&Err(error), 0) {
        found @ (Finding::WrongLogin | Finding::ServerSays(_) | Finding::HttpStatus(_) | Finding::Unreachable | Finding::TimedOut | Finding::Certificate) => reach_json(&found).to_string(),
        // In the app's English, which it translates.
        _ if unreadable => "The server's answer could not be read.".into(),
        _ => raw,
    }
}

/// Ask the server at `url` (with this login, which is only used for the ping and not kept) and say what was found. Blocks.
pub fn reach_test(url: &str, user: &str, password: &str) -> Value {
    use vizamba_core::reach::Finding;
    if let Err(e) = vizamba_core::subsonic::Client::new(url, user, password) {
        return reach_json(&Finding::BadAddress(e.to_string()));
    }
    match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt.block_on(async {
            // Which kind of server it is is found out first, as when connecting.
            let kind = vizamba_core::subsonic::Client::detect_kind(url).await;
            match vizamba_core::subsonic::Client::with_kind(kind, url, user, password) {
                Ok(client) => reach_json(&vizamba_core::reach::test(&client).await),
                Err(e) => reach_json(&Finding::BadAddress(e.to_string())),
            }
        }),
        Err(e) => reach_json(&Finding::Other(e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finding_is_told_to_the_phone_as_json() {
        use vizamba_core::reach::Finding;
        assert_eq!(reach_json(&Finding::Unreachable), json!({ "code": "unreachable" }));
        assert_eq!(reach_json(&Finding::HttpStatus(404)), json!({ "code": "http-status", "status": 404 }));
        assert_eq!(reach_json(&Finding::Reached { server: "navidrome".into(), version: "0.6".into(), millis: 9 }), json!({ "code": "reached", "server": "navidrome", "version": "0.6", "millis": 9 }));
        assert_eq!(reach_test("ftp://x", "u", "p")["code"], "bad-address");
    }

    #[test]
    fn a_failed_sync_is_told_to_the_phone_in_plain_words() {
        use vizamba_core::subsonic::Error;
        assert_eq!(sync_failure(Error::BadResponse("expected value at line 1".into())), "The server's answer could not be read.");
        assert_eq!(sync_failure(Error::Api { code: 40, message: "no".into() }), json!({ "code": "wrong-login" }).to_string());
        assert_eq!(sync_failure(Error::Storage("disk full".into())), "could not keep the library: disk full");
    }

    #[test]
    fn a_title_line_is_split_for_the_phone() {
        assert_eq!(title(), "", "no station on air, no title");
    }
}
