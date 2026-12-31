//! Typed fields, avatars and what goes to and from the Activity service.

use super::*;

/// Whether `name`, as the Activity service wrote it, is the user who typed `typed`. The service keeps one spelling of a
/// name (`stored`, said at sign-in) that may differ in case, and writes either that or the typed one back.
fn names_user(name: &str, typed: &str, stored: Option<&str>) -> bool {
    name == typed || stored == Some(name)
}

/// How long quitting waits for the service to hear that this computer left its party.
const LEAVE_ON_QUIT: Duration = Duration::from_secs(2);

/// Says goodbye to the party, and gives up after `LEAVE_ON_QUIT`: a service that does not answer must not hold the
/// program open.
async fn leave_before_exit(service: Arc<tokio::sync::Mutex<vizamba_core::activity::ActivityClient>>, auth: SessionAuth) {
    let leave = service_call(service, auth, |c| Box::pin(async move { c.party_leave().await }));
    let _ = tokio::time::timeout(LEAVE_ON_QUIT, leave).await;
}

impl App {
    /// Closes the program, after telling the service that this computer leaves its party (the service would otherwise
    /// keep the member until it times out, and a DJ's party would wait for them).
    pub(super) fn exit_task(&self) -> Task<Message> {
        match (&self.party, self.activity_client.clone(), self.server.as_ref()) {
            (Some(_), Some(service), Some(client)) => Task::future(leave_before_exit(service, client.auth_for_service())).discard().chain(iced::exit()),
            _ => iced::exit(),
        }
    }

    /// Whether the service means this user by `name`.
    pub(super) fn is_me(&self, name: &str) -> bool {
        names_user(name, &self.server_user, self.party_engine.me.get().as_deref())
    }

    /// The name the party knows this user by.
    pub(super) fn party_me(&self) -> String {
        self.party.iter().flat_map(|p| &p.members).find(|m| self.is_me(m)).unwrap_or(&self.server_user).clone()
    }

    /// Is the library search on screen (so the keyboard can be sent to it)?
    pub(super) fn search_available(&self) -> bool {
        self.has_pages() && !self.edit && !self.home_focus && self.dialog.is_none() && self.popup.is_none() && self.nav != Nav::Settings && self.nav != Nav::Local && self.nav != Nav::Radio && self.nav != Nav::Profile && self.playlist_page.is_none() && self.album_page.is_none()
    }

    /// Show a new list of what the others play (from the server or from the activity service).
    pub(super) fn apply_activity(&mut self, url: String, result: Result<Vec<vizamba_core::subsonic::NowPlaying>, String>) {
        if let Ok(list) = &result {
            let names: Vec<String> = list.iter().map(|n| n.username.clone()).collect();
            self.request_avatars(names);
        }
                if url != self.server_url || !self.share_activity {
                    return;
                }
                match result {
                    Ok(list) => {
                        self.activity_error = None;
                        self.activity_heard = true;
                        let me = self.server_user.to_lowercase();
                        let now = now_ms();
                        self.activity = list.into_iter().filter(|n| n.username.to_lowercase() != me).collect();
                        for n in &self.activity {
                            let when = now.saturating_sub(n.minutes_ago as u64 * 60_000);
                            match self.seen_users.iter_mut().find(|u| u.name == n.username) {
                                Some(u) => {
                                    u.song = n.song.clone();
                                    u.seen_ms = when;
                                }
                                None => self.seen_users.push(SeenUser { name: n.username.clone(), song: n.song.clone(), seen_ms: when }),
                            }
                        }
                        self.seen_users.truncate(SEEN_USERS_MAX);
                        self.request_covers();
                    }
                    Err(e) => self.activity_error = Some(e),
                }
    }

    /// The text in a field that has a menu.
    pub(super) fn field_value(&self, f: Field) -> String {
        match f {
            Field::ServerUrl => self.form.url.clone(),
            Field::ServerUser => self.form.user.clone(),
            Field::ServerPass => self.form.pass.clone(),
            Field::Activity => self.activity_input.clone(),
            Field::Dialog => self.dialog_input.clone(),
            Field::Search => self.search.clone(),
            Field::Pause => self.gap_text.clone(),
            Field::Volume => self.volume_edit.clone().unwrap_or_default(),
            Field::DeviceName => self.device_name.clone(),
        }
    }

    /// Change a field's text the way typing would.
    pub(super) fn set_field(&mut self, f: Field, v: String) {
        let message = match f {
            Field::ServerUrl => Message::FormUrl(v),
            Field::ServerUser => Message::FormUser(v),
            Field::ServerPass => Message::FormPass(v),
            Field::Activity => Message::ActivityServiceInput(v),
            Field::Dialog => Message::DialogInput(v),
            Field::Search => Message::SearchInput(v),
            Field::Pause => Message::GapInput(v),
            Field::Volume => Message::VolumeEditInput(v),
            Field::DeviceName => Message::Devices(devices_view::Msg::Name(v)),
        };
        self.update_inner(message);
    }

    /// A text field with a right-click menu (Cut all, Copy all, Paste, Select all) and an id for Tab and the menu.
    pub(super) fn field<'a>(&self, f: Field, input: iced::widget::TextInput<'a, Message>) -> Element<'a, Message> {
        mouse_area(input.id(iced::widget::Id::new(f.id()))).on_right_press(Message::FieldMenu(f)).into()
    }

    /// Ask for the pictures of these people (from the activity service when it has one, else from the server).
    pub(super) fn request_avatars(&mut self, names: Vec<String>) {
        let Some(client) = self.server.clone() else { return };
        let now = now_ms();
        for name in names {
            if name.is_empty() || self.avatars_asked.get(&name).is_some_and(|t| now.saturating_sub(*t) < AVATAR_RETRY_MS) {
                continue;
            }
            self.avatars_asked.insert(name.clone(), now);
            let (service, auth, c2) = (self.activity_client.clone(), client.auth_for_service(), client.clone());
            self.spawn(async move {
                if let Some(service) = service {
                    let who = name.clone();
                    match service_call(service, auth, move |c| { let w = who.clone(); Box::pin(async move { c.avatar(&w).await }) }).await {
                        Ok(Some(bytes)) => return Message::UserAvatarLoaded(name, Some(bytes), true),
                        Ok(None) => {}
                        // The service could not say: the server's picture only stands in where there is none yet.
                        Err(_) => return Message::AvatarStandIn(name.clone(), c2.avatar(&name).await.ok()),
                    }
                }
                Message::UserAvatarLoaded(name.clone(), c2.avatar(&name).await.ok(), false)
            });
        }
    }

    pub(super) fn avatar_of(&self, name: &str) -> Option<&iced::widget::image::Handle> {
        self.user_avatars.get(name).map(|f| &f.picture)
    }

    pub(super) fn avatar_rounded<'a>(&self, name: &str, side: f32, radius: f32) -> Element<'a, Message> {
        match self.avatar_of(name) {
            Some(h) => iced::widget::image(h.clone()).width(Length::Fixed(side)).height(Length::Fixed(side)).content_fit(iced::ContentFit::Cover).border_radius(radius).into(),
            None => container(icon(ph::USER, side * 0.4).color(pal().text_secondary)).center(Length::Fixed(side)).style(move |_| container::Style { background: Some(Background::Color(pal().placeholder)), border: iced::Border { radius: radius.into(), ..Default::default() }, ..Default::default() }).into(),
        }
    }

    pub(super) fn avatar_view<'a>(&self, name: &str, side: f32) -> Element<'a, Message> {
        self.avatar_rounded(name, side, side / 2.0)
    }

    /// Which address and login the activity client belongs to.
    pub(super) fn activity_key(&self) -> String {
        format!("{}|{}|{}", self.activity_service, self.server_url, self.server_user)
    }

    /// Make the activity client when the saved address and the login are both known but no client exists for them yet
    /// (the settings and the connection arrive in either order after a restart).
    pub(super) fn ensure_activity_client(&mut self) {
        if self.activity_service.is_empty() || self.server.is_none() {
            return;
        }
        if self.activity_built_for.as_deref() != Some(self.activity_key().as_str()) {
            self.rebuild_activity_client();
            if self.activity_client.is_some() && self.activity_note.is_empty() {
                self.activity_ms = 0;
            }
        }
    }

    /// The activity client is made again whenever the address or the server changes, so a session never
    /// outlives the login it was made for.
    pub(super) fn rebuild_activity_client(&mut self) {
        self.mixes_forget();
        // Another service (or none): whether it keeps the party's shared state is asked again. A listener's own queue
        // is not lost with it (a change of server drops it first): the next tick without a party puts it back.
        self.party_engine.forget_party();
        // The party belonged to the service that is being left.
        self.party = None;
        self.reset_devices();
        self.activity_pushed = None;
        self.activity_push_busy = false;
        self.activity_following.clear();
        self.activity_followers.clear();
        self.activity_social_ms = 0;
        self.activity_blocked.clear();
        self.reactions_seen_ms = None;
        self.react_menu = None;
        self.activity_progress.clear();
        self.viewed_profile = None;
        self.profile_sent_ms = 0;
        self.chat.clear();
        // What a new server or address holds is not known yet, and what is there on the first look is not news.
        self.chat_loaded_once = false;
        (self.social_heard, self.social_failed, self.activity_heard) = (false, false, false);
        self.activity_ms = 0;
        self.activity_social_busy = false;
        self.chat_busy = false;
        self.activity_client = None;
        self.unshared = Default::default();
        // A new sign-in: a switch that is off is told to the service again.
        self.share_telling.signed_in(self.share_activity);
        self.activity_note.clear();
        self.activity_built_for = None;
        if self.activity_service.is_empty() || self.server.is_none() {
            return;
        }
        self.activity_built_for = Some(self.activity_key());
        if !self.can(Feature::ActivityService) {
            self.activity_note = i18n::tr("The Activity service works with Navidrome and other Subsonic servers only.").to_string();
            return;
        }
        if vizamba_core::net::is_exposed_plain_http(&self.activity_service) {
            self.activity_note = i18n::tr("Use https for the activity service unless it is on your own network.").to_string();
            return;
        }
        match vizamba_core::activity::ActivityClient::new(&self.activity_service) {
            Ok(c) => {
                self.party_engine.me = c.own_name();
                self.unshared = c.unshared();
                self.activity_client = Some(Arc::new(tokio::sync::Mutex::new(c)));
            }
            Err(_) => self.activity_note = i18n::tr("That address is not valid.").to_string(),
        }
    }

    /// Someone else's presence as a "now playing" row; the library supplies the cover when it knows the song.
    pub(super) fn entry_as_now_playing(&self, e: vizamba_core::activity::Entry) -> Option<vizamba_core::subsonic::NowPlaying> {
        if e.state != vizamba_core::activity::State::Playing {
            return None;
        }
        let song = self.library.as_ref().and_then(|l| l.song(&e.song_id)).cloned().or_else(|| {
            serde_json::from_value(serde_json::json!({"id": e.song_id, "title": e.title, "artist": e.artist, "album": e.album, "duration": e.duration_ms / 1000})).ok()
        })?;
        let minutes_ago = (now_ms().saturating_sub(e.updated_at_ms) / 60_000) as u32;
        Some(vizamba_core::subsonic::NowPlaying { username: e.user, minutes_ago, player: (!e.device.is_empty()).then_some(e.device), song })
    }

    /// What this computer plays now, for the activity service (server songs only).
    pub(super) fn current_presence(&self) -> Option<vizamba_core::activity::Presence> {
        let meta = self.queue.meta(self.queue.current()?)?;
        self.player.as_ref()?;
        presence_of(meta, self.position, self.duration, self.shows_pause(), self.device_id.clone())
    }

    /// Ask for the open person's profile and picture.
    pub(super) fn load_viewed_user(&mut self) {
        let (Some(name), Some(client)) = (self.viewed_user.clone(), self.server.clone()) else { return };
        self.viewed_ms = now_ms();
        if let Some(service) = self.activity_client.clone() {
            let auth = client.auth_for_service();
            let who = name.clone();
            self.spawn(async move { Message::UserProfileLoaded(who.clone(), service_call(service, auth, move |c| { let w = who.clone(); Box::pin(async move { c.profile(&w).await }) }).await) });
        } else {
            let why = if self.can(Feature::ActivityService) { i18n::tr("Set the address of the activity service in Settings > Online to see profiles.") } else { i18n::tr("The Activity service works with Navidrome and other Subsonic servers only.") };
            self.viewed_profile = Some((name.clone(), Err(why.to_string())));
        }
        self.request_avatars(vec![name]);
    }

    /// What this person shows on their profile: numbers and the top five artists and genres, nothing else.
    pub(super) fn own_profile_summary(&self) -> vizamba_core::activity::ProfileSummary {
        profile_summary(&self.home_data.shared, &self.favourites, &self.playlists)
    }

    /// Ask the activity service who you follow, who you blocked and which reactions came, and keep the suggestions fresh
    /// while the Party widget is on screen.
    pub(super) fn activity_social_step(&mut self) {
        let (Some(service), Some(client)) = (self.activity_client.clone(), self.server.clone()) else { return };
        if let Some(ticket) = self.share_telling.next(now_ms()) {
            let (service, auth) = (service.clone(), client.auth_for_service());
            self.spawn(async move { Message::SharingTold(ticket, service_call(service, auth, move |c| Box::pin(async move { c.set_sharing(ticket.on).await })).await) });
        }
        if self.share_activity && !self.activity_social_busy && now_ms().saturating_sub(self.activity_social_ms) >= ACTIVITY_POLL_MS {
            self.activity_social_ms = now_ms();
            self.activity_social_busy = true;
            let (service, auth) = (service.clone(), client.auth_for_service());
            self.spawn(async move {
                Message::SocialLoaded(
                    service_call(service, auth, |c| {
                        Box::pin(async move {
                            let follows = c.follows().await?;
                            let blocks = c.blocks().await?;
                            let reactions = c.reactions().await?;
                            Ok((follows, blocks, reactions))
                        })
                    })
                    .await,
                )
            });
        }
        let party_every = if self.party.is_some() { PARTY_POLL_MS } else { PARTY_IDLE_POLL_MS };
        if self.share_activity && !self.party_busy && now_ms().saturating_sub(self.party_ms) >= party_every {
            self.party_ms = now_ms();
            self.party_busy = true;
            let (service, auth) = (service.clone(), client.auth_for_service());
            self.spawn(async move { Message::PartyLoaded(service_call(service, auth, |c| Box::pin(async move { c.party().await })).await) });
        }
        let me = self.server_user.clone();
        self.request_avatars(vec![me]);
        if self.share_activity && now_ms().saturating_sub(self.profile_sent_ms) >= PROFILE_SEND_MS && self.library.is_some() {
            self.profile_sent_ms = now_ms();
            let (service, auth, summary) = (service.clone(), client.auth_for_service(), self.own_profile_summary());
            self.spawn(async move { Message::SocialDone(service_call(service, auth, move |c| { let sm = summary.clone(); Box::pin(async move { c.put_profile(&sm).await }) }).await) });
        }
        if self.viewed_user.is_some() && now_ms().saturating_sub(self.viewed_ms) >= ACTIVITY_POLL_MS {
            self.load_viewed_user();
        }
        // Open: every few seconds. Closed: a slower look, so a new message can still light the dot and play the chime.
        let chat_every = if self.layout.has(Item::Chat) || self.dock_shows(Item::Chat) { CHAT_POLL_MS } else { CHAT_CLOSED_POLL_MS };
        // Suggestions (yours, and a DJ's from the party) come as messages from the service.
        if !self.chat_busy && now_ms().saturating_sub(self.chat_ms) >= chat_every {
            self.chat_ms = now_ms();
            self.chat_busy = true;
            let auth = client.auth_for_service();
            self.spawn(async move { Message::ChatLoaded(service_call(service, auth, |c| Box::pin(async move { c.chat(0).await })).await) });
        }
    }

    /// Tell the activity service what plays: when the song or its state changes, and every `ACTIVITY_POLL_MS` as
    /// a heart-beat (the service forgets an entry after 90 s). Nothing is sent while online activity is off.
    pub(super) fn activity_push_step(&mut self) {
        let (Some(service), Some(client)) = (self.activity_client.clone(), self.server.clone()) else { return };
        if self.activity_push_busy || now_ms().saturating_sub(self.activity_push_ms) < ACTIVITY_MIN_GAP_MS {
            return;
        }
        let want = if self.share_activity { self.current_presence() } else { None };
        let key = want.as_ref().map(|p| (p.song_id.clone(), p.state));
        let heart_beat_due = key.is_some() && now_ms().saturating_sub(self.activity_push_ms) >= ACTIVITY_POLL_MS;
        if key == self.activity_pushed && !heart_beat_due {
            return;
        }
        if key.is_none() && self.activity_pushed.is_none() {
            return;
        }
        self.activity_pushed = key;
        self.activity_push_ms = now_ms();
        self.activity_push_busy = true;
        let auth = client.auth_for_service();
        let device = self.device_id.clone();
        self.spawn(async move { Message::ActivityPushed(service_push(service, auth, want, device).await) });
    }

    pub(super) fn activity_step(&mut self) {
        if !self.share_activity || self.activity_busy {
            return;
        }
        let Some(client) = self.server.clone() else { return };
        if !(self.layout.has(Item::Chat) || self.dock_shows(Item::Chat) || self.nav == Nav::Profile || self.party.is_some()) {
            return;
        }
        if now_ms().saturating_sub(self.activity_ms) < if self.party.is_some() { PARTY_POLL_MS } else { ACTIVITY_POLL_MS } {
            return;
        }
        self.activity_ms = now_ms();
        self.activity_busy = true;
        let url = self.server_url.clone();
        let c2 = client.clone();
        if let Some(service) = self.activity_client.clone() {
            let auth = client.auth_for_service();
            self.spawn(async move { Message::ActivityServiceLoaded(url, service_presence(service, auth).await) });
        } else {
            self.spawn(async move { Message::ActivityLoaded(url, c2.now_playing().await.map_err(|e| e.to_string())) });
        }
        if !self.avatar_asked && self.nav == Nav::Profile && !self.server_user.is_empty() {
            self.avatar_asked = true;
            let (url, user) = (self.server_url.clone(), self.server_user.clone());
            self.spawn(async move { Message::AvatarLoaded(url, client.avatar(&user).await.ok()) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_mine_as_typed_or_as_the_service_keeps_it() {
        assert!(names_user("Bob", "Bob", Some("bob")) && names_user("bob", "Bob", Some("bob")));
        // A service from before says no spelling; then only the typed one is mine.
        assert!(names_user("Bob", "Bob", None) && !names_user("bob", "Bob", None));
        // On a server that tells the spellings apart they are two people, and the service stores what was typed.
        assert!(!names_user("bob", "Bob", Some("Bob")));
    }

    type Seen = std::thread::JoinHandle<(Vec<String>, Vec<std::net::TcpStream>)>;

    /// A stand-in service that reads each request and answers with the next of `answers`. An empty one is never answered:
    /// its connection stays open as long as the handle is held.
    fn stand_in(answers: Vec<&'static str>) -> (Arc<tokio::sync::Mutex<vizamba_core::activity::ActivityClient>>, Seen) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = vizamba_core::activity::ActivityClient::new(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let seen = std::thread::spawn(move || {
            let mut held = Vec::new();
            let lines = answers
                .into_iter()
                .map(|answer| {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut request = [0u8; 2048];
                    let n = stream.read(&mut request).unwrap();
                    let line = String::from_utf8_lossy(&request[..n]).lines().next().unwrap_or_default().to_string();
                    if answer.is_empty() {
                        held.push(stream);
                    } else {
                        stream.write_all(answer.as_bytes()).unwrap();
                    }
                    line
                })
                .collect();
            (lines, held)
        });
        (Arc::new(tokio::sync::Mutex::new(client)), seen)
    }

    fn run(f: impl std::future::Future<Output = ()>) {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f);
    }

    #[test]
    fn quitting_leaves_the_party_and_never_waits_long_for_it() {
        let auth = || SessionAuth { server: "music.example.com".into(), user: "bob".into(), token: "t".into(), salt: "s".into() };
        const SIGNED_IN: &str = "HTTP/1.1 200 OK\r\ncontent-length: 15\r\nconnection: close\r\n\r\n{\"session\":\"s\"}";
        const DONE: &str = "HTTP/1.1 204 No Content\r\nconnection: close\r\n\r\n";
        let (service, seen) = stand_in(vec![SIGNED_IN, DONE]);
        run(leave_before_exit(service, auth()));
        assert_eq!(seen.join().unwrap().0, ["POST /activity/v1/login HTTP/1.1", "DELETE /activity/v1/party HTTP/1.1"]);
        // A service that takes the request and says nothing holds the program only as long as it says.
        let (service, _seen) = stand_in(vec![""]);
        let since = Instant::now();
        run(leave_before_exit(service, auth()));
        assert!(since.elapsed() >= LEAVE_ON_QUIT && since.elapsed() < LEAVE_ON_QUIT + Duration::from_secs(2), "{:?}", since.elapsed());
    }
}
