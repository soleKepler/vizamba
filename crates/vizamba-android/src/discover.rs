//! Radio and share links for the phone: the same calls as the computer's (`vizamba_core::discover`).

use serde_json::{json, Value};
use vizamba_core::discover::{self, Seed, ShareFailure};

use crate::session::Session;

impl Session {
    /// `similar` (`arg`: the seed's kind, "song", "album" or "artist", a new line and its id), `shareCreate` (the id, a new
    /// line and the name) and `shareDelete` (the share's id). The answer is JSON: the songs of a radio (the seed is not in
    /// them: the phone puts it first), `{"url", "id"}` for a share, `{}` for a deleted one, or `{"error": words, "kind":
    /// "unsupported"|"denied"|"other"}`. Each waits on the network.
    pub fn discover_call(&self, call: &str, arg: &str) -> Value {
        let Some(client) = self.client.clone() else { return json!({ "error": "no server", "kind": "other" }) };
        let (first, second) = arg.split_once('\n').unwrap_or((arg, ""));
        match call {
            "similar" => {
                let seed = match first {
                    "album" => Seed::Album,
                    "artist" => Seed::Artist,
                    _ => Seed::Song,
                };
                let found = self.rt.block_on(async {
                    let sonic = discover::has_sonic(&client.extensions().await);
                    discover::find_similar(&client, seed, second, sonic, discover::RADIO_SIZE as u32).await
                });
                match found {
                    Ok(songs) => {
                        // A song the library copy does not have yet can still be played: its file type is learnt here.
                        let lib = self.lib();
                        if let Ok(mut learned) = self.learned.lock() {
                            for s in songs.iter().filter(|s| lib.song(&s.id).is_none()) {
                                learned.insert(s.id.clone(), s.suffix.clone());
                            }
                        }
                        serde_json::to_value(songs).unwrap_or(Value::Null)
                    }
                    Err(e) => json!({ "error": e.to_string(), "kind": "other" }),
                }
            }
            "shareCreate" => match self.rt.block_on(client.create_share(&[first.to_string()], second)) {
                Ok(share) => json!({ "id": share.id, "url": share.url }),
                Err(e) => match discover::share_failure(&e) {
                    ShareFailure::Unsupported => json!({ "error": "unsupported", "kind": "unsupported" }),
                    ShareFailure::Denied => json!({ "error": "denied", "kind": "denied" }),
                    ShareFailure::Other(words) => json!({ "error": words, "kind": "other" }),
                },
            },
            "shareDelete" => match self.rt.block_on(client.delete_share(first)) {
                Ok(()) => json!({}),
                Err(e) => json!({ "error": e.to_string(), "kind": "other" }),
            },
            _ => Value::Null,
        }
    }
}
