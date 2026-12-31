use serde_json::{json, Value};
use vizamba_core::activity::{ActivityClient, PARTY_WAIT_SECS};
use vizamba_core::partysync::{self as ps, Action, DjReport, PartySong, Report};
use std::sync::Mutex;
use std::time::Instant;

#[derive(Default)]
struct Engine {
    clock: ps::Clock,
    follower: ps::Follower,
    writer: ps::Writer,
    leader: String,
    has_sync: bool,
    /// After a refused write, the next one waits until then.
    write_after: i64,
    /// As DJ: who may add, the open suggestions, and how far the chat was looked at.
    permissions: ps::Permissions,
    suggestions: ps::Suggestions,
    seen_chat: Option<i64>,
    /// When this phone became the DJ (by the service's clock, ms).
    dj_since: i64,
    /// A listener's own open suggestions and level at the last look (for `partyNews`).
    last_mine: Vec<String>,
    last_level: Option<ps::Level>,
}

/// Whispers sent this long before the phone became the DJ still count (sent during the handover).
const HANDOVER_GRACE_MS: i64 = 60_000;

/// Now by the service's clock (the one chat messages are stamped with), or `None` before it was measured: this phone's own
/// clock may be minutes off.
fn service_now_ms(clock: &ps::Clock, mono: i64) -> Option<i64> {
    clock.known().then(|| clock.service(mono))
}

fn prune(e: &mut Engine) {
    let perms = e.permissions.clone();
    for s in &mut e.suggestions.open {
        s.by.retain(|b| perms.of(b) >= ps::Level::Suggest);
    }
    e.suggestions.open.retain(|s| !s.by.is_empty());
}

fn level_name(l: ps::Level) -> &'static str {
    match l {
        ps::Level::Nothing => "nothing",
        ps::Level::Suggest => "suggest",
        ps::Level::Add => "add",
    }
}

fn level_at(i: i64) -> ps::Level {
    match i {
        0 => ps::Level::Nothing,
        2 => ps::Level::Add,
        _ => ps::Level::Suggest,
    }
}

/// The title in a suggestion's words ("🎵 Title · Artist").
fn title_of(body: &str) -> String {
    let words = body.split_once(' ').map_or(body, |(_, rest)| rest);
    words.split(" · ").next().unwrap_or("").to_string()
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

fn mono() -> i64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as i64
}

fn with<T>(f: impl FnOnce(&mut Engine) -> T) -> T {
    let mut g = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Engine::default))
}

fn song_of(v: &Value) -> Option<PartySong> {
    serde_json::from_value(v.clone()).ok().filter(|s: &PartySong| !s.id.is_empty())
}

fn action_json(a: &Action) -> Value {
    match a {
        Action::Load { song, start_ms, play } => json!({ "type": "load", "song": song, "startMs": start_ms, "play": play }),
        Action::Seek(ms) => json!({ "type": "seek", "ms": ms }),
        Action::Play => json!({ "type": "play" }),
        Action::Pause => json!({ "type": "pause" }),
        Action::Next(n) => json!({ "type": "next", "song": n }),
    }
}

/// The party calls. `copy` is a copy of the signed-in client (none: the service is not set up).
pub fn handle(copy: Option<ActivityClient>, call: &str, args: &Value) -> Result<Value, String> {
    let num = |k: &str| args.get(k).and_then(|v| v.as_i64()).unwrap_or(0);
    let flag = |k: &str| args.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let text = |k: &str| args.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let client = || copy.clone().ok_or_else(|| "the activity service is not set up".to_string());
    let rt = crate::runtime();
    match call {
        "partyReset" => {
            *ENGINE.lock().unwrap_or_else(|e| e.into_inner()) = None;
            Ok(Value::Null)
        }
        "partySupported" => rt.block_on(client()?.keeps_party_sync()).map(Value::Bool).map_err(|e| e.to_string()),
        "partyClock" => {
            let c = client()?;
            let times = num("times").clamp(1, 10);
            let mut got = 0;
            for _ in 0..times {
                if let Ok(s) = rt.block_on(c.service_time(mono)) {
                    with(|e| e.clock.add(s));
                    got += 1;
                }
            }
            Ok(json!({ "measured": got, "tripMs": with(|e| e.clock.best_trip()) }))
        }
        "partyWait" => {
            let me = text("me");
            let answer = rt.block_on(client()?.party_sync(num("after").max(0) as u64, PARTY_WAIT_SECS)).map_err(|e| e.to_string())?;
            let party = answer.party.clone();
            with(|e| {
                let leader = party.as_ref().map(|p| p.leader.clone()).unwrap_or_default();
                // Taking over: carry on from the state as it is, with no command to anyone's player.
                if leader == me && e.leader != me {
                    if let Some(s) = &answer.sync {
                        let now = e.clock.service(mono());
                        e.writer.adopt(s, now);
                        // Who may add and what was suggested carry over to the new DJ.
                        e.permissions = s.permissions.clone();
                        e.suggestions.adopt(s);
                    }
                } else if leader != me {
                    e.writer.forget();
                }
                e.leader = leader;
                match answer.sync.clone() {
                    Some(s) => {
                        e.has_sync = true;
                        e.follower.state(s);
                    }
                    // No shared state (any more): the DJ's Vizamba is older, and the DJ's presence is followed.
                    None => {
                        e.has_sync = false;
                        e.follower = Default::default();
                    }
                }
                if party.is_none() {
                    *e = Engine { clock: e.clock.clone(), ..Default::default() };
                }
            });
            Ok(json!({
                "revision": answer.revision,
                "leader": party.as_ref().map(|p| p.leader.clone()),
                "members": party.as_ref().map(|p| p.members.clone()).unwrap_or_default(),
                "old": party.as_ref().map(|p| p.old.clone()).unwrap_or_default(),
                "hasSync": with(|e| e.has_sync),
            }))
        }
        "partyPauseHere" => {
            let on = flag("on");
            with(|e| {
                let now = e.clock.service(mono());
                e.follower.pause_here(on, now);
            });
            Ok(Value::Null)
        }
        "partyStep" => {
            let me = text("me");
            let (dj, known, now) = with(|e| (e.leader == me, e.clock.known() && e.has_sync, e.clock.service(mono())));
            if !known && !dj {
                return Ok(json!({ "actions": [], "active": false }));
            }
            if dj {
                let d = args.get("dj").cloned().unwrap_or(Value::Null);
                let report = DjReport {
                    permissions: with(|e| e.permissions.clone()),
                    suggestions: with(|e| e.suggestions.open.clone()),
                    answers: with(|e| e.suggestions.answers.clone()),
                    ..dj_report(&d)
                };
                if !with(|e| e.clock.known()) {
                    return Ok(json!({ "actions": [], "active": true }));
                }
                if mono() < with(|e| e.write_after) {
                    return Ok(json!({ "actions": [], "active": true }));
                }
                if let Some(state) = with(|e| e.writer.step(&me, now, &report)) {
                    if let Err(err) = rt.block_on(client()?.put_party_sync(&state)) {
                        with(|e| {
                            e.writer.forget();
                            e.write_after = mono() + 2_000;
                        });
                        return Err(err.to_string());
                    }
                }
                return Ok(json!({ "actions": [], "active": true }));
            }
            let r = args.get("report").cloned().unwrap_or(Value::Null);
            let report = Report {
                song: r.get("song").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_string),
                position_ms: r.get("positionMs").and_then(|v| v.as_i64()).unwrap_or(0),
                playing: r.get("playing").and_then(|v| v.as_bool()).unwrap_or(false),
                // The engine says when a seek could not be made (a song still arriving in a form that cannot be entered yet).
                can_seek: r.get("canSeek").and_then(|v| v.as_bool()).unwrap_or(true) && crate::with_player(true, |p| p.can_seek()),
            };
            let (actions, offset, paused_here, dj_local) = with(|e| (e.follower.step(now, &report), e.follower.last_offset, e.follower.paused_here, e.follower.current().is_some_and(|s| s.dj_local)));
            Ok(json!({ "actions": actions.iter().map(action_json).collect::<Vec<_>>(), "active": true, "offsetMs": offset, "pausedHere": paused_here, "djLocal": dj_local }))
        }
        // What the party screens show: as DJ the permissions and open suggestions, as listener the own level and suggestions.
        "partyInfo" => {
            let me = text("me");
            Ok(with(|e| {
                let dj = e.leader == me;
                let state = e.follower.current();
                let level = state.map(|s| level_name(s.permissions.of(&me)));
                let mine: Vec<&ps::Suggestion> = state.map(|s| s.suggestions.iter().filter(|x| x.by.contains(&me)).collect()).unwrap_or_default();
                json!({
                    "dj": dj,
                    "level": if dj || !e.has_sync { Value::Null } else { json!(level) },
                    "everyone": level_name(e.permissions.everyone),
                    "people": e.permissions.people.iter().map(|(k, v)| (k.clone(), json!(level_name(*v)))).collect::<serde_json::Map<_, _>>(),
                    "suggestions": e.suggestions.open,
                    "mine": mine,
                    "max": ps::SUGGEST_MAX,
                    "next": state.map(|s| s.next.clone()).unwrap_or_default(),
                    "djLocal": !dj && state.is_some_and(|s| s.dj_local),
                })
            }))
        }
        // The DJ's choice for everyone (who empty) or one person (level -1: like everyone).
        "partyLevel" => {
            let who = text("who");
            let level = num("level");
            with(|e| {
                if who.is_empty() {
                    e.permissions.everyone = level_at(level);
                } else if level < 0 {
                    e.permissions.people.remove(&who);
                } else {
                    e.permissions.people.insert(who, level_at(level));
                }
                // Someone no longer allowed to suggest: their suggestions leave the list.
                prune(e);
            });
            Ok(Value::Null)
        }
        "partySuggestionAccept" => Ok(with(|e| e.suggestions.answer(&text("id"), true)).map_or(Value::Null, |s| json!(s.song))),
        "partyReject" => {
            with(|e| e.suggestions.answer(&text("id"), false));
            Ok(Value::Null)
        }
        // Returns what was cleared, for Undo (`partyRestore`).
        "partyClear" => Ok(with(|e| {
            let before = std::mem::take(&mut e.suggestions.open);
            for s in &before {
                e.suggestions.answers.push(ps::Answer { song: s.song.clone(), by: s.by.clone(), taken: false });
            }
            let n = e.suggestions.answers.len();
            e.suggestions.answers.drain(..n.saturating_sub(ps::ANSWERS_KEPT));
            json!(before)
        })),
        "partyRestore" => {
            let back: Vec<ps::Suggestion> = args.get("suggestions").cloned().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
            with(|e| {
                let ids: Vec<String> = back.iter().map(|s| s.song.id.clone()).collect();
                e.suggestions.answers.retain(|a| !ids.contains(&a.song.id));
                e.suggestions.open = back;
            });
            Ok(Value::Null)
        }
        // A listener's news: what the DJ did with their suggestions, and a change of what they may do.
        "partyNews" => {
            let me = text("me");
            Ok(with(|e| {
                let mut news = Vec::new();
                let Some(state) = e.follower.current().cloned() else { return json!(news) };
                if e.leader == me {
                    return json!(news);
                }
                let mine: Vec<String> = state.suggestions.iter().filter(|s| s.by.contains(&me)).map(|s| s.song.id.clone()).collect();
                for id in e.last_mine.iter().filter(|id| !mine.contains(id)) {
                    if let Some(a) = state.answers.iter().rev().find(|a| a.song.id == *id && a.by.contains(&me)) {
                        news.push(json!({ "kind": if a.taken { "taken" } else { "declined" }, "title": a.song.title, "dj": state.dj }));
                    }
                }
                e.last_mine = mine;
                let level = state.permissions.of(&me);
                if e.last_level.is_some_and(|l| l != level) {
                    news.push(json!({ "kind": "level", "level": level_name(level), "dj": state.dj }));
                }
                e.last_level = Some(level);
                json!(news)
            }))
        }
        // As DJ: the chat's whispers from the party are suggestions, songs to add (returned, for the queue) and taken back.
        "partyCollect" => {
            let me = text("me");
            let members: Vec<String> = args.get("members").and_then(|v| v.as_array()).map(|l| l.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
            let messages = args.get("messages").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let newest = messages.iter().filter_map(|m| m.get("id").and_then(|v| v.as_i64())).max().unwrap_or(0);
            let mut add = Vec::new();
            with(|e| {
                if e.leader != me {
                    e.seen_chat = None;
                    return;
                }
                // What was said long before this phone became the DJ is not a request to it; the minute around the handover is.
                if e.seen_chat.is_none() {
                    // Until the service's clock is known nothing is read, so nothing is passed over either.
                    let Some(now) = service_now_ms(&e.clock, mono()) else { return };
                    e.seen_chat = Some(0);
                    e.dj_since = now;
                }
                let seen = e.seen_chat.unwrap_or(0);
                let since = e.dj_since - HANDOVER_GRACE_MS;
                e.seen_chat = Some(newest.max(seen));
                for m in &messages {
                    let id = m.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                    let from = m.get("from").and_then(|v| v.as_str()).unwrap_or_default();
                    let to = m.get("to").and_then(|v| v.as_str()).unwrap_or_default();
                    let Some(song_id) = m.get("songId").and_then(|v| v.as_str()) else { continue };
                    let at = m.get("createdAtMs").and_then(|v| v.as_i64()).unwrap_or(0);
                    if id <= seen || at < since || to != me || !members.iter().any(|x| x == from) {
                        continue;
                    }
                    let body = m.get("body").and_then(|v| v.as_str()).unwrap_or_default();
                    if let Some(sid) = song_id.strip_prefix("drop:") {
                        e.suggestions.withdraw(from, Some(sid));
                        continue;
                    }
                    if song_id.contains(':') && !song_id.starts_with("add:") {
                        continue;
                    }
                    let (wants_add, sid) = match song_id.strip_prefix("add:") {
                        Some(s) => (true, s),
                        None => (false, song_id),
                    };
                    let song = PartySong { id: sid.to_string(), title: title_of(body), ..Default::default() };
                    let level = e.permissions.of(from);
                    if wants_add && level == ps::Level::Add {
                        add.push(json!({ "song": song, "from": from }));
                    } else if level >= ps::Level::Suggest {
                        e.suggestions.add(from, song);
                    }
                }
                let gone: Vec<String> = e.suggestions.open.iter().flat_map(|s| s.by.clone()).filter(|b| !members.contains(b)).collect();
                for g in gone {
                    e.suggestions.withdraw(&g, None);
                }
            });
            Ok(json!({ "add": add }))
        }
        other => Err(format!("unknown party call {other}")),
    }
}

/// What the DJ's player reports, from the phone's `dj` object. The permissions, suggestions and answers are the caller's to add.
fn dj_report(d: &Value) -> DjReport {
    let flag = |key: &str| d.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
    DjReport {
        song: d.get("song").and_then(song_of),
        local: flag("local"),
        position_ms: d.get("positionMs").and_then(|v| v.as_i64()).unwrap_or(0),
        playing: flag("playing"),
        next: d.get("next").and_then(|v| v.as_array()).map(|l| l.iter().filter_map(song_of).collect()).unwrap_or_default(),
        repeat: d.get("repeat").and_then(|v| v.as_u64()).unwrap_or(0) as u8,
        shuffle: flag("shuffle"),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_dj_counts_from_the_service_clock() {
        let mut clock = ps::Clock::default();
        assert_eq!(service_now_ms(&clock, 5_000), None);
        // The service says 1 000 000 at this phone's steady time 4 000, whatever the phone's clock shows.
        clock.add(ps::Sample { sent: 3_990, service: 1_000_000, received: 4_010 });
        assert_eq!(service_now_ms(&clock, 5_000), Some(1_001_000));
    }

    #[test]
    fn the_dj_says_when_a_file_of_their_own_plays() {
        assert!(dj_report(&json!({ "song": null, "local": true, "playing": true })).local);
        assert!(!dj_report(&json!({ "song": null, "playing": true })).local);
    }
}
