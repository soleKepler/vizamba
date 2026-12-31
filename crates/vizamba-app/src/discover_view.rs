use vizamba_core::discover::{self, Seed, Share, ShareFailure};

use super::*;

/// What a radio starts from: the thing, its name for the notices and the songs that open the queue.
#[derive(Debug, Clone)]
pub(super) struct RadioFrom {
    pub kind: Seed,
    pub id: String,
    pub name: String,
    pub seed: Vec<Song>,
}

/// What a share link is for.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum ShareOf {
    Song(String, String),
    Album(String, String),
    Playlist(String, String),
}

impl ShareOf {
    fn id(&self) -> &str {
        match self {
            ShareOf::Song(id, _) | ShareOf::Album(id, _) | ShareOf::Playlist(id, _) => id,
        }
    }

    fn name(&self) -> &str {
        match self {
            ShareOf::Song(_, n) | ShareOf::Album(_, n) | ShareOf::Playlist(_, n) => n,
        }
    }
}

#[derive(Default)]
pub(super) struct Discover {
    /// Rises with every radio asked for: an answer that comes after a newer question is dropped.
    turn: u64,
}

#[derive(Debug, Clone)]
pub(super) enum Msg {
    /// Start a radio from a song, album or artist.
    Radio(Box<RadioFrom>),
    Found(u64, Box<RadioFrom>, Result<Vec<Song>, String>),
    /// Make a share link and copy it.
    Share(ShareOf),
    Shared(ShareOf, Result<Share, ShareFailure>),
    /// Take a share back (UNDO of the notice).
    Unshare(String),
    Unshared(Result<(), String>),
}

fn up(m: Msg) -> Message {
    Message::Discover(m)
}

/// Ask for a radio that starts from this.
pub(super) fn radio_message(from: RadioFrom) -> Message {
    up(Msg::Radio(Box::new(from)))
}

/// The radio entry of a menu (Play group): only for what the server holds, and not for a party member, whose player is the DJ's.
pub(super) fn radio_item(from: RadioFrom) -> MenuItem {
    MenuItem::new(Group::Play, ph::RADIO, i18n::tr("Start radio"), radio_message(from)).server_only().needs(Feature::SimilarSongs)
}

/// The share entry of a menu (Library group).
pub(super) fn share_item(of: ShareOf) -> MenuItem {
    MenuItem::new(Group::Library, ph::SHARE, i18n::tr("Share link"), up(Msg::Share(of))).server_only().needs(Feature::ShareLinks)
}

impl App {
    pub(super) fn can_radio(&self) -> bool {
        self.server.is_some() && self.can(Feature::SimilarSongs) && !self.follows_dj()
    }

    /// The playlists the ListenBrainz plugin made for this user.
    pub(super) fn made_for_you(&self) -> Vec<&Playlist> {
        if self.server.is_none() {
            return Vec::new();
        }
        discover::made_for_you(&self.playlists, &self.server_user)
    }

    /// The radio of the song that plays, if it is a song of the server's this library knows.
    pub(super) fn radio_of_playing(&self) -> Option<RadioFrom> {
        let song = self.playing_song()?;
        (!vizamba_storage::is_local(&song.id)).then(|| RadioFrom { kind: Seed::Song, id: song.id.clone(), name: song.title.clone(), seed: vec![song] })
    }

    /// The bar's radio button: one of the controls that move into the overflow menu.
    pub(super) fn radio_button(&self) -> Element<'_, Message> {
        let from = self.radio_of_playing().filter(|_| self.can_radio());
        tip(
            icon_button(ph::RADIO, icon_size::M).style(self.bar_look(ghost_button(pal().text_secondary, pal().text_primary))).on_press_maybe(from.map(|f| up(Msg::Radio(Box::new(f))))),
            i18n::tr("Start radio"),
        )
    }

    pub(super) fn discover_update(&mut self, m: Msg) {
        match m {
            Msg::Radio(from) => {
                let Some(client) = self.server.clone() else {
                    self.notify(i18n::tr("A radio needs a server."));
                    return;
                };
                if vizamba_storage::is_local(&from.id) {
                    self.notify(i18n::tr("A radio cannot start from a file on this computer."));
                    return;
                }
                self.discover.turn += 1;
                let turn = self.discover.turn;
                self.notify(i18n::trf("Looking for songs like “{}”…", &[from.name.clone()]));
                self.spawn(async move {
                    let sonic = discover::has_sonic(&client.extensions().await);
                    let found = discover::find_similar(&client, from.kind, &from.id, sonic, discover::RADIO_SIZE as u32).await.map_err(|e| e.to_string());
                    up(Msg::Found(turn, from, found))
                });
            }
            Msg::Found(turn, from, result) => {
                if turn != self.discover.turn {
                    return;
                }
                match result {
                    Err(e) => self.notify_error(i18n::trf("Could not start a radio: {}", &[e.clone()]), &e),
                    Ok(found) => {
                        let queue = discover::radio_queue(from.seed.clone(), found, &|s| self.avoided.song(s));
                        match queue {
                            None => self.notify(i18n::trf("Your server found no songs like “{}”.", &[from.name.clone()])),
                            // Like any play that replaces the queue: its notice offers UNDO ("Looking for…" goes first, or the
                            // queue's notice would take it for a problem that must stay).
                            Some(songs) => {
                                self.notice = None;
                                self.play_songs_now(songs, 0, None);
                            }
                        }
                    }
                }
            }
            Msg::Share(of) => {
                let Some(client) = self.server.clone() else {
                    self.notify(i18n::tr("Share links need a server."));
                    return;
                };
                if vizamba_storage::is_local(of.id()) {
                    self.notify(i18n::tr("A file on this computer cannot be shared as a link."));
                    return;
                }
                self.notify(i18n::tr("Making a link…"));
                self.spawn(async move {
                    let made = client.create_share(&[of.id().to_string()], of.name()).await.map_err(|e| discover::share_failure(&e));
                    up(Msg::Shared(of, made))
                });
            }
            Msg::Shared(of, result) => match result {
                Ok(share) => {
                    self.tasks.push(iced::clipboard::write(share.url.clone()));
                    self.notify_undo(i18n::trf("Link to “{}” copied: {}", &[of.name().to_string(), share.url]), UndoAction::Share(share.id));
                }
                Err(ShareFailure::Unsupported) => self.notify(i18n::tr("Your server does not offer share links. Switch sharing on in its settings.")),
                Err(ShareFailure::Denied) => self.notify(i18n::tr("Your server does not let you make share links.")),
                Err(ShareFailure::Other(e)) => self.notify_error(i18n::trf("Could not make a link: {}", &[e.clone()]), &e),
            },
            Msg::Unshare(id) => {
                let Some(client) = self.server.clone() else { return };
                self.spawn(async move { up(Msg::Unshared(client.delete_share(&id).await.map_err(|e| e.to_string()))) });
            }
            Msg::Unshared(result) => match result {
                Ok(()) => self.notify(i18n::tr("The link no longer works.")),
                Err(e) => self.notify_error(i18n::trf("Could not take the link back: {}", &[e.clone()]), &e),
            },
        }
    }
}
