use vizamba_core::activity::ActivityClient;
use vizamba_core::mixes::{self, Outcome, Reason, Run};

use super::*;

/// How often the date, the login and the library are looked at for a run that is due.
const CHECK_MS: u64 = 5_000;
/// How long after a failed run it is tried once more, without another reason to.
const RETRY_MS: u64 = 15 * 60 * 1000;

#[derive(Default)]
pub(super) struct Mixes {
    /// Saved: the logins (user@server) that answered the question, or passed the setup's own switch.
    pub asked: Vec<String>,
    /// Saved: the mixes that were pinned once, so one the user unpinned stays unpinned.
    pub pinned: Vec<String>,
    /// Whether this user shares, as the service last said.
    share: Option<bool>,
    reason: Option<Reason>,
    error: Option<String>,
    /// The question was shown since the program started (Esc leaves it for the next start).
    shown: bool,
    busy: bool,
    keeping: bool,
    /// Sharing was just switched on and its first list is not here yet.
    making: bool,
    /// Sharing is on, and the last run found nothing to make a list from.
    empty: bool,
    /// The service's address at the last run: a change leaves a list that nothing renews.
    ran_on: Option<String>,
    /// Rises when an answer still on its way no longer counts.
    turn: u64,
    ran: Option<Due>,
    retry_at: Option<u64>,
    checked_ms: u64,
}

/// What a run was for; anything else here means another run.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Due {
    date: String,
    login: Option<String>,
    synced: Option<i64>,
    /// False while the setup stands or no library is open: only the switch's value is wanted then.
    may_read: bool,
}

impl Mixes {
    /// The switch could not be read: the service did not answer, and asking again may.
    fn can_retry(&self) -> bool {
        self.share.is_none() && self.reason.is_none() && self.error.is_some()
    }

    /// Forget the failure, so that the next step asks again.
    fn retry(&mut self) {
        (self.error, self.ran, self.retry_at, self.checked_ms) = (None, None, None, 0);
    }
}

#[derive(Debug, Clone)]
pub(super) enum Msg {
    Ran(u64, Result<Box<Outcome>, String>),
    Share(bool),
    Switched(u64, bool, Result<(), String>),
    /// The switch was pressed to stop sharing: that is asked about first.
    AskStop,
    /// Ask the service for the switch's value again.
    Retry,
    Keep,
    /// The kept copy, and whether it was there already.
    Kept(Result<(bool, Box<PlaylistContents>), String>),
}

fn up(m: Msg) -> Message {
    Message::Mixes(m)
}

/// Today where this computer is, `YYYY-MM-DD`.
fn today() -> String {
    jiff::Zoned::now().date().to_string()
}

/// The login an answer to the question belongs to.
pub(super) fn login_key(user: &str, url: &str) -> String {
    format!("{user}@{}", url.trim().trim_end_matches('/'))
}

/// The copy KEEP already made under `name`: an ordinary playlist of `me`.
fn kept_copy(lists: &[Playlist], name: &str, me: &str) -> Option<String> {
    lists.iter().find(|p| p.name == name && !mixes::is_mix(p) && p.owner.as_deref().is_none_or(|o| o.eq_ignore_ascii_case(me))).map(|p| p.id.clone())
}

/// A client of its own: the long reads of a run must not hold up presence, suggestions and the party.
async fn signed_in(address: &str, server: &Client) -> Result<ActivityClient, String> {
    let mut service = ActivityClient::new(address).map_err(|e| e.to_string())?;
    service.login(&server.auth_for_service()).await.map_err(|e| e.to_string())?;
    Ok(service)
}

impl App {
    pub(super) fn is_mix(&self, id: &str) -> bool {
        self.playlists.iter().any(|p| p.id == id && mixes::is_mix(p))
    }

    /// Another server, service or login: what was known belongs to the one before.
    pub(super) fn mixes_forget(&mut self) {
        // Another address (or none): what is pinned would not be renewed by it.
        if self.mixes.ran_on.as_ref().is_some_and(|a| *a != self.activity_service) {
            self.mixes.ran_on = None;
            self.unpin_mixes();
        }
        let m = &mut self.mixes;
        (m.share, m.reason, m.error, m.ran, m.retry_at) = (None, None, None, None, None);
        (m.shown, m.busy, m.checked_ms) = (false, false, 0);
        (m.making, m.empty) = (false, false);
        m.turn += 1;
        self.choice.take_if(|c| matches!(c, Choice::Mixes | Choice::StopMixes));
    }

    /// Whether a mix is still filled: the service in use has said this user shares.
    pub(super) fn mixes_renew(&self) -> bool {
        self.mixes.share == Some(true)
    }

    fn unpin_mixes(&mut self) {
        let me = self.server_user.clone();
        let mine: Vec<String> = self.playlists.iter().filter(|p| mixes::is_today(p) && mixes::shown(p, &me)).map(|p| p.id.clone()).collect();
        for id in mine {
            if is_pinned(&self.pinned, sm::PinKind::Playlist, &id) {
                self.flip_pin(&id, String::new());
            }
            // Pinned again once a service fills it.
            self.mixes.pinned.retain(|p| *p != id);
        }
    }

    pub(super) fn mixes_answered(&mut self) {
        let login = login_key(&self.server_user, &self.server_url);
        if !self.mixes.asked.contains(&login) {
            self.mixes.asked.push(login);
        }
    }

    pub(super) fn mixes_step(&mut self) {
        let now = now_ms();
        if now.saturating_sub(self.mixes.checked_ms) < CHECK_MS {
            return;
        }
        self.mixes.checked_ms = now;
        self.mixes_ask();
        if self.mixes.busy || self.activity_client.is_none() {
            return;
        }
        let Some(server) = self.server.clone() else { return };
        let may_read = self.library.is_some();
        let due = Due { date: today(), login: self.activity_built_for.clone(), synced: self.library.as_ref().and_then(|l| l.last_sync), may_read };
        if self.mixes.ran.as_ref() == Some(&due) && self.mixes.retry_at.is_none_or(|at| now < at) {
            return;
        }
        self.mixes.ran = Some(due.clone());
        self.mixes.retry_at = None;
        self.mixes.busy = true;
        self.mixes.ran_on = Some(self.activity_service.clone());
        let (address, me, turn) = (self.activity_service.clone(), self.server_user.clone(), self.mixes.turn);
        let (library, avoided) = (self.library.clone(), self.avoided.clone());
        let name = i18n::tr("Today's playlist").to_string();
        let seed = playlist::fresh_seed();
        self.spawn(async move {
            let result = async {
                let service = signed_in(&address, &server).await?;
                let songs: &[Song] = library.as_ref().map_or(&[], |l| &l.songs);
                let run = Run { server: &server, service: &service, me: &me, songs, avoided: &|s| avoided.song(s), date: &due.date, seed, may_read, name: &name };
                mixes::run_today(run).await.map(Box::new).map_err(|e| e.to_string())
            }
            .await;
            up(Msg::Ran(turn, result))
        });
    }

    /// The question, once: a service that can make mixes, sharing off, and nothing else being asked.
    fn mixes_ask(&mut self) {
        let asked = self.mixes.asked.contains(&login_key(&self.server_user, &self.server_url));
        match self.mixes.share {
            Some(true) => self.mixes_answered(),
            Some(false) if !asked && !self.mixes.shown && self.choice.is_none() && self.filling.ask.is_none() => {
                self.mixes.shown = true;
                self.choice = Some(Choice::Mixes);
            }
            _ => {}
        }
    }

    pub(super) fn mixes_update(&mut self, m: Msg) {
        match m {
            Msg::Ran(turn, result) => {
                // Whoever moved the turn on has the busy flag now.
                if turn != self.mixes.turn {
                    return;
                }
                (self.mixes.busy, self.mixes.making) = (false, false);
                match result.map(|o| *o) {
                    Err(e) => {
                        eprintln!("mixes: {e}");
                        self.mixes.error = Some(e);
                        self.mixes.retry_at = Some(now_ms() + RETRY_MS);
                        return;
                    }
                    Ok(Outcome::Unsupported(reason)) => (self.mixes.share, self.mixes.reason) = (None, Some(reason)),
                    Ok(outcome) => {
                        (self.mixes.share, self.mixes.reason) = (Some(!matches!(outcome, Outcome::Off)), None);
                        self.mixes.empty = matches!(outcome, Outcome::Done(None));
                        match outcome {
                            Outcome::Off => self.drop_mixes(None),
                            Outcome::Done(Some(list)) => self.show_mix(list),
                            _ => {}
                        }
                    }
                }
                self.mixes.error = None;
                self.mixes_ask();
            }
            Msg::Share(on) => {
                let Some(server) = self.server.clone() else { return };
                self.mixes.share = Some(on);
                self.mixes_answered();
                (self.mixes.making, self.mixes.empty) = (on, false);
                self.mixes.turn += 1;
                self.mixes.busy = true;
                let (address, turn) = (self.activity_service.clone(), self.mixes.turn);
                self.spawn(async move {
                    let result = async {
                        let service = signed_in(&address, &server).await?;
                        mixes::switch(&server, &service, on).await.map_err(|e| e.to_string())
                    }
                    .await;
                    up(Msg::Switched(turn, on, result))
                });
            }
            Msg::Switched(turn, on, result) => {
                if turn != self.mixes.turn {
                    return;
                }
                self.mixes.busy = false;
                match result {
                    Ok(()) if !on => self.drop_mixes(None),
                    Ok(()) => {}
                    Err(e) => {
                        self.mixes.share = Some(!on);
                        self.mixes.making = false;
                        self.notify(i18n::trf("The activity service could not be used: {}", &[e]));
                    }
                }
                // The run that follows fills the list, or takes away what is left of it.
                (self.mixes.ran, self.mixes.checked_ms) = (None, 0);
            }
            Msg::AskStop => self.choice = Some(Choice::StopMixes),
            Msg::Retry => {
                if !self.mixes.busy {
                    self.mixes.retry();
                    self.mixes_step();
                }
            }
            Msg::Keep => {
                let (Some(server), Some(page)) = (self.server.clone(), self.playlist_page.as_ref()) else { return };
                if self.mixes.keeping || !mixes::is_mix(&page.playlist) || page.songs.is_empty() {
                    return;
                }
                self.mixes.keeping = true;
                let name = format!("{} {}", i18n::tr("Today's playlist"), today());
                let ids: Vec<String> = page.songs.iter().map(|s| s.id.clone()).collect();
                let me = self.server_user.clone();
                self.spawn(async move {
                    let result = async {
                        // The server is asked: the copy may have been made on another device since the last sync.
                        let there = kept_copy(&server.playlists().await?, &name, &me);
                        let already = there.is_some();
                        let id = match there {
                            Some(id) => id,
                            None => server.create_playlist_id(&name, &ids).await?,
                        };
                        let (playlist, songs) = server.playlist(&id).await?;
                        Ok::<_, vizamba_core::subsonic::Error>((already, Box::new(PlaylistContents { playlist, song_ids: songs.into_iter().map(|s| s.id).collect() })))
                    }
                    .await;
                    up(Msg::Kept(result.map_err(|e| e.to_string())))
                });
            }
            Msg::Kept(result) => {
                self.mixes.keeping = false;
                match result {
                    Ok((already, list)) => {
                        let name = list.playlist.name.clone();
                        if self.hold_playlist(&list) {
                            self.notify(if already { i18n::trf("“{}” is already kept.", &[name]) } else { i18n::trf("Created “{}”.", &[name]) });
                        }
                    }
                    Err(_) => self.notify(i18n::tr("Could not create the playlist.")),
                }
            }
        }
    }

    /// Keep one playlist of the server in this copy and show it everywhere it belongs.
    fn hold_playlist(&mut self, list: &PlaylistContents) -> bool {
        let Some(storage) = self.storage.clone() else { return false };
        if let Err(e) = storage.library().upsert_playlist(list) {
            eprintln!("playlist: {e}");
            return false;
        }
        let id = list.playlist.id.clone();
        match self.playlists.iter_mut().find(|p| p.id == id) {
            Some(p) => *p = list.playlist.clone(),
            None => self.playlists.push(list.playlist.clone()),
        }
        let songs = self.library.as_ref().map(|l| playlist::songs_of(list, l)).unwrap_or_default();
        self.playlist_mosaics.insert(id.clone(), mosaic::distinct_covers(songs.iter().map(|s| s.cover_art.as_deref())));
        self.playlist_songs.insert(id.clone(), list.song_ids.iter().cloned().collect());
        if self.playlist_page.as_ref().is_some_and(|p| p.playlist.id == id) {
            self.playlist_page = Some(PlaylistPage { playlist: list.playlist.clone(), songs });
        }
        self.request_covers();
        self.load_library();
        true
    }

    /// Today's playlist as the server holds it: stored when it changed, and pinned the first time it is seen.
    fn show_mix(&mut self, list: PlaylistContents) {
        let id = list.playlist.id.clone();
        self.drop_mixes(Some(&id));
        let held = self.library.as_ref().and_then(|l| l.playlists.iter().find(|p| p.playlist.id == id)) == Some(&list);
        if !(held && self.is_mix(&id)) && !self.hold_playlist(&list) {
            return;
        }
        if self.mixes.pinned.contains(&id) {
            return;
        }
        self.mixes.pinned.push(id.clone());
        if !is_pinned(&self.pinned, sm::PinKind::Playlist, &id) {
            self.flip_pin(&id, list.playlist.name);
        }
    }

    /// Take away the daily mixes of this user, but for `keep`: from the lists, the sidebar, the open page and this copy.
    fn drop_mixes(&mut self, keep: Option<&str>) {
        let me = self.server_user.clone();
        let gone = |p: &Playlist| mixes::is_today(p) && mixes::shown(p, &me) && Some(p.id.as_str()) != keep;
        let mut ids: HashSet<String> = self.playlists.iter().filter(|p| gone(p)).map(|p| p.id.clone()).collect();
        if let Some(l) = &self.library {
            ids.extend(l.playlists.iter().filter(|p| gone(&p.playlist)).map(|p| p.playlist.id.clone()));
        }
        if ids.is_empty() {
            return;
        }
        for id in &ids {
            if is_pinned(&self.pinned, sm::PinKind::Playlist, id) {
                self.flip_pin(id, String::new());
            }
            if let Some(storage) = &self.storage {
                if let Err(e) = storage.library().remove_playlist(id) {
                    eprintln!("playlist: {e}");
                }
            }
            self.playlist_mosaics.remove(id);
            self.playlist_songs.remove(id);
        }
        if self.playlist_page.as_ref().is_some_and(|p| ids.contains(&p.playlist.id)) {
            self.playlist_page = None;
        }
        self.playlists.retain(|p| !ids.contains(&p.id));
        self.load_library();
    }

    fn flip_pin(&mut self, id: &str, name: String) {
        let Some(storage) = self.storage.clone() else { return };
        let pin = sm::Pin { kind: sm::PinKind::Playlist, id: id.to_string(), name };
        match storage.state().toggle_pin(&pin).and_then(|_| storage.state().pins()) {
            Ok(pins) => {
                self.pinned = pins;
                self.request_covers();
            }
            Err(e) => eprintln!("pin: {e}"),
        }
    }

    /// Why the switch cannot be used now, if it cannot.
    fn mixes_why(&self) -> Option<String> {
        if !self.can(Feature::Mixes) {
            return Some(i18n::tr("Mixes need a Navidrome server.").to_string());
        }
        if self.server.is_none() || self.activity_client.is_none() {
            return Some(i18n::tr("Needs a server and the Activity service.").to_string());
        }
        match (self.mixes.reason, self.mixes.share, &self.mixes.error) {
            (Some(Reason::ServiceTooOld), ..) => Some(i18n::tr("The Activity service is too old for mixes.").to_string()),
            (Some(Reason::NotNavidrome), ..) => Some(i18n::tr("Mixes need a Navidrome server.").to_string()),
            (None, Some(_), _) => None,
            (None, None, Some(e)) => Some(i18n::trf("The activity service could not be used: {}", &[e.clone()])),
            (None, None, None) => Some(i18n::tr("Checking the activity service…").to_string()),
        }
    }

    /// "Share my listening for mixes", on Settings > Online > Activity and the setup's profile step.
    pub(super) fn mixes_row(&self) -> Element<'_, Message> {
        let title = i18n::tr("Share my listening for mixes");
        let on = self.mixes.share.unwrap_or(false);
        match self.mixes_why() {
            None => {
                // What the last run came to is said in place of what the switch does.
                let line = match &self.mixes.error {
                    Some(e) => i18n::trf("The activity service could not be used: {}", &[e.clone()]),
                    None if on && self.mixes.making => i18n::tr("Making today's playlist…").to_string(),
                    None if on && self.mixes.empty => i18n::tr("There is nothing to make today's playlist from yet.").to_string(),
                    None => i18n::tr("Sends your favourites and play counts to the Activity service. Others only see the songs a mix picks.").to_string(),
                };
                self.setting_switch_row(title, &line, on, up(if on { Msg::AskStop } else { Msg::Share(true) }))
            }
            Some(why) => {
                let row = self.setting_faded_row(title, &why, toggler(on).size(size::SWITCH).style(switch_style(self.accent)));
                if self.can(Feature::Mixes) && self.activity_client.is_some() && self.mixes.can_retry() {
                    let again = text_button(i18n::tr("TRY AGAIN"), self.accent, false).on_press(up(Msg::Retry));
                    with_note(row, again)
                } else {
                    row
                }
            }
        }
    }

    /// KEEP on a mix's page; pressable while there is a server and something to keep.
    pub(super) fn keep_button<'a>(&self, songs: usize) -> Element<'a, Message> {
        let ready = self.server.is_some() && songs > 0 && !self.mixes.keeping;
        text_button(i18n::tr("KEEP"), self.accent, false).on_press_maybe(ready.then_some(up(Msg::Keep))).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn try_again_is_offered_only_while_the_switch_is_unread() {
        let mut m = Mixes { error: Some("no route".into()), ..Mixes::default() };
        assert!(m.can_retry());
        m.share = Some(true);
        assert!(!m.can_retry(), "a known switch works as it is");
        (m.share, m.reason) = (None, Some(Reason::ServiceTooOld));
        assert!(!m.can_retry(), "asking again cannot make an old service newer");
        (m.reason, m.error) = (None, None);
        assert!(!m.can_retry(), "it is still being asked");
    }

    #[test]
    fn trying_again_asks_at_the_next_step() {
        let ran = Due { date: "2026-12-24".into(), login: None, synced: None, may_read: true };
        let mut m = Mixes { error: Some("no route".into()), ran: Some(ran), retry_at: Some(9), checked_ms: 5, ..Mixes::default() };
        m.retry();
        assert_eq!((m.error, m.ran, m.retry_at, m.checked_ms), (None, None, None, 0));
    }

    #[test]
    fn keep_finds_its_own_earlier_copy_and_nothing_else() {
        let list = |id: &str, name: &str, owner: &str, comment: Option<&str>| {
            Playlist { id: id.into(), name: name.into(), song_count: None, duration: None, owner: Some(owner.into()), cover_art: None, comment: comment.map(str::to_string) }
        };
        let lists = [list("mix", "Day", "ann", Some(mixes::MARK_TODAY)), list("theirs", "Day", "bob", None), list("mine", "Day", "Ann", None)];
        assert_eq!(kept_copy(&lists, "Day", "ann"), Some("mine".into()));
        assert_eq!(kept_copy(&lists[..2], "Day", "ann"), None);
        assert_eq!(kept_copy(&lists, "Another day", "ann"), None);
    }
}
