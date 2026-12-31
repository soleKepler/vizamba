//! The Activity service (who is listening, follows, reactions, chat, parties, profiles) for the phone. One generic call carries a
//! method name and a JSON object of arguments and answers with JSON, so Kotlin needs no model of the service.

use serde_json::{json, Value};
use vizamba_core::activity::{self as act, ActivityClient, DeviceCommand, DeviceInfo, DeviceKind, DeviceSong, NowOn, Presence, Reaction, State};

use crate::session::Session;

fn text(args: &Value, key: &str) -> String {
    args.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn number(args: &Value, key: &str) -> i64 {
    args.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn message(m: &act::ChatMessage) -> Value {
    json!({
        "id": m.id, "from": m.from, "body": m.body, "createdAtMs": m.created_at_ms,
        "reply": m.reply.as_ref().map(|r| json!({ "id": r.id, "from": r.from, "body": r.body })),
        "to": m.to, "songId": m.song_id,
        "reactions": m.reactions.iter().map(|r| json!({ "emoji": r.emoji, "count": r.count, "mine": r.mine })).collect::<Vec<_>>(),
    })
}

fn ranked(list: &[act::Ranked]) -> Vec<Value> {
    list.iter().map(|r| json!({ "name": r.name, "plays": r.plays })).collect()
}

impl Session {
    /// Signs in to the Activity service at `address` with the music server's login (never the password).
    pub fn activity_connect(&self, address: &str) -> Result<(), String> {
        let mut client = ActivityClient::new(address).map_err(|e| e.to_string())?;
        let auth = self.client_auth()?;
        self.rt_block_on(client.login(&auth)).map_err(|e| e.to_string())?;
        self.set_activity(Some((address.to_string(), client)));
        Ok(())
    }

    pub fn activity_off(&self) {
        self.set_activity(None);
    }

    /// A copy of the signed-in client, for a call that waits long and must not keep the others (or the session) waiting.
    pub fn activity_copy(&self) -> Option<ActivityClient> {
        self.activity_handle().map(|h| h.blocking_lock().clone())
    }

    /// One call to the service. A session that ran out is signed in again once.
    pub fn activity_call(&self, call: &str, args: &Value) -> Result<Value, String> {
        match self.activity_once(call, args) {
            Err(e) if e == act::Error::SessionExpired.to_string() => {
                if let Some(address) = self.activity_address() {
                    self.activity_connect(&address)?;
                }
                self.activity_once(call, args)
            }
            other => other,
        }
    }

    fn activity_once(&self, call: &str, args: &Value) -> Result<Value, String> {
        // A copy: a service that is slow to answer one call must not hold up the others.
        let c = &self.activity_copy().ok_or_else(|| "the activity service is not set up".to_string())?;
        let run = |r: act::Result<()>| r.map(|_| Value::Null).map_err(|e| e.to_string());
        let user = text(args, "user");
        // Asks nothing: whether the service refuses what others would see because another device switched sharing off.
        if call == "unshared" {
            return Ok(Value::Bool(c.unshared().get()));
        }
        // Asks nothing: how the service spells this user's name (null with an older service). The answers about a party and
        // the chat may still use the typed spelling, so either one is this user.
        if call == "myName" {
            return Ok(c.own_name().get().map_or(Value::Null, Value::String));
        }
        self.rt_block_on(async {
            match call {
                "presence" => c.presence().await.map(|v| {
                    Value::Array(
                        v.iter()
                            .map(|e| json!({
                                "user": e.user, "songId": e.song_id, "title": e.title, "artist": e.artist, "album": e.album,
                                "positionMs": e.position_ms, "durationMs": e.duration_ms, "playing": e.state == State::Playing,
                                "device": e.device, "updatedAtMs": e.updated_at_ms,
                            }))
                            .collect(),
                    )
                }),
                "putPresence" => {
                    let presence = Presence {
                        song_id: text(args, "songId"),
                        title: text(args, "title"),
                        artist: text(args, "artist"),
                        album: text(args, "album"),
                        position_ms: number(args, "positionMs").max(0) as u64,
                        duration_ms: number(args, "durationMs").max(0) as u64,
                        state: if args.get("playing").and_then(Value::as_bool).unwrap_or(true) { State::Playing } else { State::Paused },
                        device: "Android".to_string(),
                        device_id: text(args, "deviceId"),
                    };
                    return run(c.put_presence(&presence).await);
                }
                "clearPresence" => return run(c.clear_presence(&text(args, "deviceId")).await),
                // The Online activity switch. Without a word on which way, off: the private one.
                "setSharing" => return run(c.set_sharing(args.get("on").and_then(Value::as_bool).unwrap_or(false)).await),
                "follows" => c.follows().await.map(|f| json!({ "following": f.following, "followers": f.followers })),
                "follow" => return run(c.follow(&user, args.get("on").and_then(Value::as_bool).unwrap_or(true)).await),
                "chat" => c.chat(number(args, "after")).await.map(|v| Value::Array(v.iter().map(message).collect())),
                "suggest" => c.suggest(&text(args, "body"), &user, &text(args, "songId")).await.map(|m| message(&m)),
                "react" => {
                    let kind = match text(args, "kind").as_str() {
                        "fire" => Reaction::Fire,
                        "sad" => Reaction::Sad,
                        "laugh" => Reaction::Laugh,
                        _ => Reaction::Like,
                    };
                    return run(c.react(&user, &text(args, "songId"), kind).await);
                }
                "reactions" => c.reactions().await.map(|v| {
                    Value::Array(v.iter().map(|r| json!({ "from": r.from, "songId": r.song_id, "kind": r.kind, "createdAtMs": r.created_at_ms })).collect())
                }),
                "party" => c.party().await.map(|p| {
                    json!({
                        "party": p.party.as_ref().map(|x| json!({ "id": x.id, "leader": x.leader, "members": x.members })),
                        "invites": p.invites.iter().map(|i| json!({ "partyId": i.party_id, "from": i.from, "leader": i.leader, "members": i.members })).collect::<Vec<_>>(),
                    })
                }),
                "partyInvite" => return run(c.party_invite(&user).await),
                "partyAccept" => return run(c.party_accept(number(args, "id").max(0) as u64).await),
                "partyDecline" => return run(c.party_decline(number(args, "id").max(0) as u64).await),
                "partyLeave" => return run(c.party_leave().await),
                "partyMakeDj" => return run(c.party_make_dj(&user).await),
                "partyRemove" => return run(c.party_remove(&user).await),
                "blocks" => c.blocks().await.map(|v| json!(v)),
                "block" => return run(c.block(&user, args.get("on").and_then(Value::as_bool).unwrap_or(true)).await),
                "profile" => c.profile(&user).await.map(|p| {
                    json!({
                        "user": p.user, "plays": p.summary.plays, "liked": p.summary.liked, "playlists": p.summary.playlists,
                        "topArtists": ranked(&p.summary.top_artists), "topGenres": ranked(&p.summary.top_genres),
                        "followers": p.followers, "following": p.following, "youFollow": p.you_follow, "playingNow": p.playing_now,
                        "followerNames": p.follower_names, "followingNames": p.following_names,
                        "updatedAtMs": p.updated_at_ms,
                    })
                }),
                "avatar" => match c.avatar(&user).await {
                    Ok(Some(bytes)) => {
                        let path = std::path::Path::new(&text(args, "dir")).join(format!("{}.png", vizamba_storage::safe_file_stem(&user)));
                        let _ = std::fs::create_dir_all(path.parent().unwrap_or(std::path::Path::new(".")));
                        vizamba_core::safefile::write_whole(&path, &bytes, false).map(|_| Value::String(path.to_string_lossy().to_string())).map_err(|_| act::Error::BadResponse)
                    }
                    Ok(None) => Ok(Value::Null),
                    Err(e) => Err(e),
                },
                "putDevice" => {
                    let known = args.get("known").and_then(Value::as_bool).unwrap_or(false);
                    let title = text(args, "title");
                    let info = DeviceInfo {
                        name: text(args, "name"),
                        kind: DeviceKind::Phone,
                        now: (!title.is_empty()).then(|| NowOn {
                            title,
                            artist: text(args, "artist"),
                            playing: args.get("playing").and_then(Value::as_bool).unwrap_or(false),
                            movable: args.get("movable").and_then(Value::as_bool).unwrap_or(true),
                        }),
                    };
                    match if known { Ok(true) } else { c.supports_devices().await } {
                        Ok(true) => c.put_device(&text(args, "id"), &info).await.map(|_| json!(true)),
                        other => other.map(|ok| json!(ok)),
                    }
                }
                "devicesSupported" => c.supports_devices().await.map(|yes| json!(yes)),
                "removeDevice" => return run(c.remove_device(&text(args, "id")).await),
                "devices" => c.devices().await.map(|v| serde_json::to_value(v).unwrap_or(Value::Null)),
                "sendCommand" => {
                    let from = text(args, "from");
                    let command = if text(args, "kind") == "pull" {
                        DeviceCommand::Pull { from }
                    } else {
                        let songs: Vec<DeviceSong> = args.get("songs").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
                        let index = (number(args, "index").max(0) as usize).min(songs.len().saturating_sub(1));
                        let window = act::handoff_window(songs.len(), index);
                        DeviceCommand::Play {
                            from,
                            index: index - window.start,
                            songs: songs[window].to_vec(),
                            position_ms: number(args, "positionMs").max(0) as u64,
                            playing: args.get("playing").and_then(Value::as_bool).unwrap_or(true),
                        }
                    };
                    c.send_command(&text(args, "to"), &command).await.map(|there| json!(there))
                }
                other => {
                    let _ = other;
                    Err(act::Error::BadResponse)
                }
            }
            .map_err(|e| e.to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::time::{Duration, Instant};

    /// A service that signs in at once and never answers anything else.
    fn silent_service() -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let mut buffer = [0u8; 4096];
                    let n = stream.read(&mut buffer).unwrap_or(0);
                    if String::from_utf8_lossy(&buffer[..n]).contains("login") {
                        let body = r#"{"session":"s","user":"ada"}"#;
                        let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                    } else {
                        std::thread::sleep(Duration::from_secs(4));
                    }
                });
            }
        });
        address
    }

    #[test]
    fn a_service_that_does_not_answer_holds_up_no_other_call() {
        let dir = std::env::temp_dir().join(format!("se-android-activity-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = std::sync::Arc::new(Session::local(&dir, None, false, false).unwrap());
        let address = silent_service();
        let mut client = ActivityClient::new(&address).unwrap();
        let auth = vizamba_core::subsonic::ServiceAuth { server: "http://127.0.0.1:1".into(), user: "ada".into(), token: "t".into(), salt: "s".into() };
        s.rt_block_on(client.login(&auth)).unwrap();
        s.set_activity(Some((address, client)));
        let waiting = s.clone();
        std::thread::spawn(move || waiting.activity_call("presence", &Value::Null));
        std::thread::sleep(Duration::from_millis(300));
        let asked = Instant::now();
        assert_eq!(s.activity_call("myName", &Value::Null), Ok(Value::String("ada".into())));
        assert!(asked.elapsed() < Duration::from_secs(1), "waited {:?}", asked.elapsed());
    }
}
