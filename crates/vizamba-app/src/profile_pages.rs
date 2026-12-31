//! Profiles and people.

use iced::widget::column;

use super::*;
use crate::collection_view::{Head, HeadAction};
use crate::namebox::{cover_inks, still_box};
use crate::widget_views::card_face;
use crate::menu::Group;

#[derive(Clone, Copy, Debug, Default, PartialEq, Hash)]
pub(super) enum ProfileTab {
    #[default]
    Overview,
    Liked,
    Playlists,
}

/// One number of the line under a profile's name: its words for one and for many, and what pressing it opens.
struct Stat {
    number: u64,
    one: &'static str,
    many: &'static str,
    open: Option<(&'static str, Message)>,
}

impl Stat {
    fn new(number: u64, one: &'static str, many: &'static str) -> Self {
        Stat { number, one, many, open: None }
    }

    /// The words in the language shown, split round the number, so the number can stand out wherever the language puts it.
    fn words(&self) -> (String, String, String) {
        let (phrase, number) = if self.number == 1 {
            (i18n::tr(self.one).to_string(), "1".to_string())
        } else {
            let number = i18n::number(self.number);
            (i18n::trf(self.many, std::slice::from_ref(&number)), number)
        };
        match phrase.split_once(&number) {
            Some((before, after)) => (before.to_string(), number, after.to_string()),
            None => (phrase, String::new(), String::new()),
        }
    }
}

/// Do the counts stand in the name box? On a narrow page the box holds only the picture, the name and the buttons, and more
/// than two lines would not stand under the name: then they come after it.
fn counts_in_box(content: f32, lines: usize) -> bool {
    bp::of(content) != bp::Width::Compact && lines <= 2
}

/// How many counts stand on each line. Where one line does not hold them, those from `lists` on (the ones that open a list)
/// take a line of their own together, unless that costs a line more.
fn stat_lines(widths: &[f32], lists: Option<usize>, gap: f32, room: f32) -> Vec<usize> {
    let plain = line_counts(widths, gap, room);
    let Some(at) = lists.filter(|_| plain.len() > 1) else { return plain };
    let mut apart = line_counts(&widths[..at], gap, room);
    apart.extend(line_counts(&widths[at..], gap, room));
    if apart.len() <= plain.len() { apart } else { plain }
}

/// `stat_lines` of these counts as they are drawn, a dot between two.
fn lines_of(stats: &[Stat], room: f32) -> Vec<usize> {
    let gap = drawn_width("·", ty::BODY, body_font()) + 2.0 * space::XS;
    stat_lines(&stat_widths(stats), stats.iter().position(|s| s.open.is_some()), gap, room)
}

/// How wide each count is drawn. The number is in bold, the words round it are not. A count that opens a list is a button with
/// room at its sides.
fn stat_widths(stats: &[Stat]) -> Vec<f32> {
    let width = |s: &Stat| {
        let (before, number, after) = s.words();
        let sides = if s.open.is_some() { 2.0 * space::XS } else { 0.0 };
        sides + drawn_width(&format!("{before}{number}{after}"), ty::BODY, body_font()) + drawn_width(&number, ty::BODY, body_bold()) - drawn_width(&number, ty::BODY, body_font())
    };
    stats.iter().map(width).collect()
}

/// What another person's buttons depend on.
struct Person {
    own: bool,
    following: bool,
    blocked: bool,
    /// The song they play, which a reaction goes to.
    song: Option<String>,
    invite: bool,
    /// The reactions to them are open.
    reacting: bool,
}

/// What can be done about another person: follow, react to what they play, invite, block. Nothing about yourself.
fn person_actions(name: &str, p: &Person) -> Vec<HeadAction> {
    if p.own {
        return Vec::new();
    }
    let who = [name.to_string()];
    let (glyph, words) = if p.following { (ph::USER_MINUS, i18n::trf("Stop following {}", &who)) } else { (ph::USER_PLUS, i18n::trf("Follow {}", &who)) };
    let mut out = vec![HeadAction::new(Group::Library, glyph, words, Some(Message::FollowUser(name.to_string(), !p.following))).on(p.following)];
    if let Some(song) = &p.song {
        out.push(HeadAction::new(Group::Library, ph::SMILEY, i18n::trf("React to {}", &who), Some(Message::OpenReact(name.to_string(), song.clone()))).on(p.reacting));
    }
    if p.invite {
        out.push(HeadAction::new(Group::Library, ph::USERS_THREE, i18n::trf("Invite {} to your party", &who), Some(Message::PartyInviteUser(name.to_string()))));
    }
    let words = if p.blocked { i18n::trf("Unblock {}", &who) } else { i18n::trf("Block {}", &who) };
    out.push(HeadAction::new(Group::Avoid, ph::PROHIBIT, words, Some(Message::BlockUser(name.to_string(), !p.blocked))).on(p.blocked));
    out
}

/// What a person's card in a list offers of it: following and blocking are taken back on their profile.
fn card_actions(name: &str, p: &Person) -> Vec<HeadAction> {
    person_actions(name, p).into_iter().filter(|a| !matches!(a.glyph, ph::USER_MINUS | ph::PROHIBIT)).collect()
}

/// What stands beside Play on your own profile. The picture and online activity are the server's.
fn own_actions(online: bool, sharing: bool, custom_picture: bool, has_liked: bool) -> Vec<HeadAction> {
    let shuffle = HeadAction::new(Group::Play, ph::SHUFFLE, i18n::tr("Shuffle liked songs"), has_liked.then_some(Message::ShuffleFavourites));
    if !online {
        return vec![shuffle];
    }
    let words = if sharing { i18n::tr("Switch Online activity off") } else { i18n::tr("Switch Online activity on") };
    let mut out = vec![
        HeadAction::new(Group::Library, ph::GLOBE, words, Some(Message::ToggleShareActivity)).on(sharing),
        shuffle,
        HeadAction::new(Group::Library, ph::IMAGE, i18n::tr("Change your picture"), Some(Message::ChooseProfilePicture)),
    ];
    if custom_picture {
        out.push(HeadAction::new(Group::Destructive, ph::TRASH, i18n::tr("Remove your picture"), Some(Message::RemoveProfilePicture)));
    }
    out
}

/// Someone who listens or did.
pub(super) struct Listener<'a> {
    pub name: &'a str,
    pub song: &'a Song,
    pub minutes: u32,
    pub player: Option<&'a str>,
}

/// The room a ranked artist, a tag or a strip leaves for a name.
fn name_and_rest(name: &str, rest: &str, room: f32, px: f32) -> (String, String) {
    let full = if rest.is_empty() { name.to_string() } else { format!("{name}  ·  {rest}") };
    let shown = fit(&full, room, px);
    match shown.strip_prefix(name) {
        Some(after) => (name.to_string(), after.to_string()),
        None => (shown, String::new()),
    }
}

/// How many of these widths go on each line, in order, with `gap` between two on one line. Every line takes at least one.
pub(super) fn line_counts(widths: &[f32], gap: f32, room: f32) -> Vec<usize> {
    let mut lines: Vec<usize> = Vec::new();
    let mut used = 0.0;
    for &w in widths {
        match lines.last_mut() {
            Some(n) if used + gap + w <= room => {
                *n += 1;
                used += gap + w;
            }
            _ => {
                lines.push(1);
                used = w;
            }
        }
    }
    lines
}

impl App {
    pub(super) fn profile_playlists(&self) -> impl Iterator<Item = &Playlist> {
        self.playlists.iter().filter(|p| !vizamba_core::mixes::is_mix(p))
    }

    /// A thin line showing how far into the song someone is (the accent for what is played, `track` for the rest).
    pub(super) fn progress_line(&self, fraction: Option<f32>) -> Element<'_, Message> {
        let f = fraction.unwrap_or(0.0).clamp(0.0, 1.0);
        let accent = self.accent;
        let part = |w: u16, colour: Color| container(Space::new().height(Length::Fixed(stroke::SEEK_BAR))).width(Length::FillPortion(w.max(1))).style(move |_| container::Style { background: Some(Background::Color(colour)), ..Default::default() });
        let filled = (f * 1000.0).round() as u16;
        if filled == 0 {
            row![part(1000, pal().track)].into()
        } else if filled >= 1000 {
            row![part(1000, accent)].into()
        } else {
            row![part(filled, accent), part(1000 - filled, pal().track)].into()
        }
    }

    /// What `person_actions` needs to know about someone, and the song they play.
    fn person(&self, name: &str, song: Option<String>) -> Person {
        Person {
            own: name.eq_ignore_ascii_case(&self.server_user),
            following: self.activity_following.contains(name),
            blocked: self.activity_blocked.iter().any(|b| b == name),
            song,
            invite: self.can_invite(name),
            reacting: self.react_menu.as_ref().is_some_and(|(u, _)| u == name),
        }
    }

    /// The first `open` of a person's `actions`, each made by `face`, and three dots for the rest. The reactions open under
    /// the button that asks for them, or under the dots.
    fn person_buttons<'a>(&'a self, name: &str, actions: Vec<HeadAction>, open: usize, face: impl Fn(char, bool, &str, Option<Message>) -> Element<'a, Message>) -> iced::widget::Row<'a, Message> {
        let (shown, menu) = collection_view::beside_play(actions, open);
        let anchored = |button: Element<'a, Message>| -> Element<'a, Message> {
            let key = name.to_string();
            probe::probe_with(button, move |rect, _| {
                self.react_anchors.borrow_mut().insert(key.clone(), rect);
            })
            .into()
        };
        let mut line = row![].spacing(space::XS);
        for a in shown {
            let react = a.glyph == ph::SMILEY;
            let button = face(a.glyph, a.on, &a.label, a.msg);
            line = line.push(if react { anchored(button) } else { button });
        }
        if !menu.is_empty() {
            let reacts = menu.iter().any(|m| m.icon == ph::SMILEY);
            let dots = face(ph::DOTS_THREE, false, i18n::tr("More"), Some(Message::LinkMenu(menu)));
            line = line.push(if reacts { anchored(dots) } else { dots });
        }
        line
    }

    /// Someone who listens or did, as a card `w` wide: their picture, name and how long ago, the song, how far they are, and
    /// what can be done about them (the rest is in the right-click menu and on their profile). A press plays the song.
    pub(super) fn person_card(&self, l: Listener<'_>, w: f32) -> Element<'_, Message> {
        let Listener { name, song, minutes, player } = l;
        let actions = if self.activity_client.is_some() { card_actions(name, &self.person(name, Some(song.id.clone()))) } else { Vec::new() };
        let words_w = (w - 2.0 * space::XS - size::ROW_COVER - space::S - actions.len() as f32 * (size::TARGET + space::XS)).max(space::XXL);
        let when = ago_words(minutes);
        let small = |words: String| text(words).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None);
        // The name keeps its room: where both do not fit, the time goes into its tooltip.
        let beside = drawn_width(name, ty::BODY, body_bold()) + space::XS + drawn_width(&when, ty::CAPTION, iced::Font::DEFAULT) <= words_w;
        let shown_name = fit_measured(name, words_w, |t| drawn_width(t, ty::BODY, body_bold()));
        let who = clip::clip(self.text_link(shown_name.clone(), ty::BODY, true, pal().text_primary, Message::ShowUser(name.to_string())));
        let who: Element<'_, Message> = if beside {
            // What they listen on is said on the time.
            let ago = small(when);
            row![who, match player { Some(p) => tip(ago, p), None => ago.into() }].spacing(space::XS).align_y(Alignment::Center).into()
        } else {
            tip(who, &[Some(name), Some(&when), player].into_iter().flatten().collect::<Vec<_>>().join("  ·  "))
        };
        let full = format!("{} · {}", song.title, song.artist.clone().unwrap_or_default());
        let shown = fit(&full, words_w, ty::CAPTION);
        let mut details = column![who, cut_tip(&full, &shown, small(shown.clone()))].spacing(space::XXS).width(Length::Fill);
        if let Some(p) = self.activity_progress.get(name) {
            details = details.push(self.progress_line(p.fraction(now_ms())));
        }
        let mut line = row![row![self.avatar_view(name, size::ROW_COVER), details].spacing(space::S).align_y(Alignment::Center).width(Length::Fill)].spacing(space::XS).align_y(Alignment::Center);
        if !actions.is_empty() {
            line = line.push(self.person_buttons(name, actions, usize::MAX, |glyph, on, words, msg| self.item_action(glyph, on, words, msg)));
        }
        let menu = if self.activity_client.is_some() { Message::ActivityRowMenu(name.to_string(), Box::new(song.clone())) } else { Message::SongMenu(SongRef::Plain(Box::new(song.clone()))) };
        // The whole card is one button, so all of it lights up; the name and the actions in it are their own.
        let card = button(line).width(Length::Fill).padding(space::XS).style(card_button(self.accent)).on_press(Message::PlaySong(Box::new(song.clone())));
        let card = tip(card, &i18n::trf("Play “{}”", &[song.title.clone()]));
        mouse_area(card).on_right_press(menu).on_enter(Message::HoverSong(Some(song.id.clone()))).on_exit(Message::HoverSongOff(song.id.clone())).into()
    }

    pub(super) fn party_users_view(&self) -> Element<'_, Message> {
        let following_only = self.activity_only_following && self.activity_client.is_some();
        let body: Element<'_, Message> = if self.server.is_none() {
            self.empty_compact(ph::USER, i18n::tr("Online activity needs a server"), i18n::tr("Connect to a server first"), self.empty_way(i18n::tr("CONNECT A SERVER"), Message::OpenServerSettings))
        } else if !self.share_activity {
            self.empty_compact(
                ph::USER,
                i18n::tr("Online activity is off"),
                i18n::tr("Switch it on to share what you listen to and to see what the others on this server listen to."),
                Some(primary_button(i18n::tr("SWITCH ON"), self.accent).on_press(Message::ToggleShareActivity).into()),
            )
        } else if let Some(e) = &self.activity_error {
            self.empty_compact(ph::WARNING, i18n::tr("Could not ask the server"), e, None)
        } else if !self.activity_heard {
            container(self.page_note(i18n::tr("Looking…").to_string())).padding(space::L).into()
        } else if self.activity.is_empty() {
            self.empty_compact(ph::USER, i18n::tr("Nobody else is listening"), i18n::tr("When someone on your server plays a song, you will see it here."), None)
        } else if following_only && !self.activity.iter().any(|n| self.activity_following.contains(&n.username)) {
            self.empty_compact(ph::USER_PLUS, i18n::tr("Nobody you follow is listening"), i18n::tr("Follow people with the button on their row, or switch FOLLOWING off to see everyone."), self.empty_way(i18n::tr("SHOW EVERYONE"), Message::ToggleOnlyFollowing))
        } else {
            let w = self.panel_inner(Item::Chat).map_or_else(|| self.layout.panel_w(Item::Chat), |r| r.width);
            // The cards stand on the header's two edges.
            let sides = queue_row_padding();
            let mut list = column![].spacing(space::XS);
            for n in self.activity.iter().filter(|n| !following_only || self.activity_following.contains(&n.username)) {
                list = list.push(self.person_card(Listener { name: &n.username, song: &n.song, minutes: n.minutes_ago, player: n.player.as_deref() }, w - sides.left - sides.right));
            }
            container(list).padding(sides).into()
        };
        let following = self.activity_client.is_some().then(|| text_button(i18n::tr("FOLLOWING"), self.accent, self.activity_only_following).on_press(Message::ToggleOnlyFollowing).into());
        // The header's words stand on the widget's left edge, like the party's above it.
        let head = self.party_section_head(i18n::tr("Listening").to_string(), following);
        column![head, body].spacing(space::XS).into()
    }


    /// The names in one list of the open profile: `Err` says why there are none to show yet.
    pub(super) fn people_names(&self, kind: People) -> Result<Vec<String>, String> {
        let mut names = match &self.viewed_user {
            None => {
                if self.activity_client.is_none() {
                    return Err(if self.can(Feature::ActivityService) { i18n::tr("Set the address of the activity service in Settings > Online.") } else { i18n::tr("The Activity service works with Navidrome and other Subsonic servers only.") }.to_string());
                }
                // Nobody is asked while Online activity is off.
                if !self.social_heard && !self.share_activity {
                    return Err(i18n::tr("Online activity is off.").to_string());
                }
                if let Some(words) = waiting_words(self.social_heard, self.social_failed) {
                    return Err(words);
                }
                match kind {
                    People::Followers => self.activity_followers.clone(),
                    People::Following => self.activity_following.iter().cloned().collect(),
                }
            }
            Some(who) => match &self.viewed_profile {
                Some((n, Ok(p))) if n == who => match kind {
                    People::Followers => p.follower_names.clone(),
                    People::Following => p.following_names.clone(),
                }
                .ok_or_else(|| i18n::tr("The activity service has to be version 0.5.0 or newer to list another person's followers.").to_string())?,
                Some((n, Err(_))) if n == who => return Err(i18n::tr("This person shares no profile (or the activity service cannot be reached).").to_string()),
                _ => return Err(i18n::tr("Looking…").to_string()),
            },
        };
        names.sort_by_key(|n| n.to_lowercase());
        Ok(names)
    }

    pub(super) fn people_title(kind: People) -> &'static str {
        match kind {
            People::Followers => i18n::tr("Followers"),
            People::Following => i18n::tr("Following"),
        }
    }

    /// One person of a list: the picture and name (a click opens their profile) and, for others, follow.
    pub(super) fn person_row(&self, name: &str) -> Element<'_, Message> {
        let own = name.eq_ignore_ascii_case(&self.server_user);
        let inside = row![self.avatar_view(name, size::AVATAR_CHAT), text(fit(name, size::PROFILE_COL_MIN_W, ty::BODY)).size(ty::BODY).wrapping(iced::widget::text::Wrapping::None)]
            .spacing(space::S)
            .align_y(Alignment::Center);
        let open = tip(button(clip::clip(inside)).width(Length::Fill).padding([space::XS, space::S]).style(row_button(self.accent, false)).on_press(Message::ShowUser(name.to_string())), &i18n::trf("Open {}", &[name.to_string()]));
        let mut line = row![open].spacing(space::XS).align_y(Alignment::Center);
        if !own && self.activity_client.is_some() {
            let following = self.activity_following.contains(name);
            let words = if following { i18n::trf("Stop following {}", &[name.to_string()]) } else { i18n::trf("Follow {}", &[name.to_string()]) };
            line = line.push(self.item_action(if following { ph::USER_MINUS } else { ph::USER_PLUS }, following, &words, Some(Message::FollowUser(name.to_string(), !following))));
        }
        line.into()
    }

    /// The names themselves, `most` of them at most; the line that stands for an empty or unknown list.
    pub(super) fn people_list(&self, kind: People, most: usize) -> Element<'_, Message> {
        let say = |words: String| -> Element<'_, Message> { text(words).size(ty::BODY).color(pal().text_secondary).into() };
        match self.people_names(kind) {
            Err(why) => say(why),
            Ok(names) if names.is_empty() => {
                let (title, line) = match (kind, self.viewed_user.is_some()) {
                    (People::Followers, false) => (i18n::tr("Nobody follows you yet."), i18n::tr("People who follow you show up here.")),
                    (People::Following, false) => (i18n::tr("You follow nobody yet."), i18n::tr("Follow people from the list of who is listening.")),
                    _ => (i18n::tr("Nobody yet."), i18n::tr("They show up here.")),
                };
                self.empty_compact(ph::USERS_THREE, title, line, None)
            }
            Ok(names) => names.iter().take(most).fold(column![].spacing(space::XXS), |list, n| list.push(self.person_row(n))).into(),
        }
    }

    /// A list of people on a page of its own.
    pub(super) fn people_view(&self, kind: People) -> Element<'_, Message> {
        let who = self.viewed_user.clone().unwrap_or_else(|| self.server_user.clone());
        // How many, only when they are known.
        let under = match self.people_names(kind) {
            Ok(names) => format!("{who}  ·  {}", names.len()),
            Err(_) => who,
        };
        column![
            column![self.hero_name(Self::people_title(kind)), text(under).size(ty::CAPTION).color(pal().text_secondary)].spacing(space::XXS),
            self.people_list(kind, usize::MAX),
        ]
        .spacing(space::L)
        .into()
    }

    /// The counts of a profile on one line, a dot between two; where they do not fit, the next line starts with a count,
    /// never with a dot, and no line ends in one. On a name box they are all in its ink.
    fn stats_line<'a>(&self, stats: Vec<Stat>, room: f32, ink: Option<Color>) -> Element<'a, Message> {
        let counts = lines_of(&stats, room);
        let (strong, weak) = ink.map_or((pal().text_primary, pal().text_secondary), |i| (i, i));
        let mut lines = column![].spacing(space::XXS);
        let mut stats = stats.into_iter();
        for count in counts {
            let mut line = row![].align_y(Alignment::Center);
            // Beside a button the dot stands closer, since the button's own room is there too.
            let mut was_open = false;
            let mut leads_open = false;
            for (i, stat) in stats.by_ref().take(count).enumerate() {
                let open_now = stat.open.is_some();
                if i > 0 {
                    let gap = |open: bool| Space::new().width(Length::Fixed(if open { space::XXS } else { space::XS }));
                    line = line.push(gap(was_open)).push(container(text("·").size(ty::BODY).color(weak)).height(Length::Fixed(size::TARGET)).align_y(Alignment::Center)).push(gap(open_now));
                }
                leads_open |= i == 0 && open_now;
                was_open = open_now;
                let (before, number, after) = stat.words();
                let quiet = if stat.open.is_some() { strong } else { weak };
                let spans: Vec<iced::widget::text::Span<'a, ()>> = vec![
                    iced::widget::span(before).color(quiet),
                    iced::widget::span(number).color(strong).font(body_bold()),
                    iced::widget::span(after).color(quiet),
                ];
                let words = container(iced::widget::rich_text(spans).size(ty::BODY).wrapping(iced::widget::text::Wrapping::None))
                    .height(Length::Fixed(size::TARGET))
                    .align_y(Alignment::Center);
                let cell: Element<'a, Message> = match stat.open {
                    Some((name, open)) => {
                        let face = button(words).padding([0.0, space::XS]).on_press(open);
                        let face = match ink {
                            Some(ink) => face.style(box_button(ink, false)),
                            None => face.style(row_button(self.accent, false)),
                        };
                        tip(face, &i18n::trf("Open {}", &[name.to_string()]))
                    }
                    None => words.into(),
                };
                line = line.push(cell);
            }
            // A button that starts a line reaches out by its side room, so its words stay on the name's edge.
            lines = if leads_open { lines.push(container(line).padding(Padding { left: -space::XS, ..Padding::ZERO })) } else { lines.push(line) };
        }
        lines.into()
    }

    /// Followers and Following for the top of a profile: only the lists that are known.
    fn follow_stats(&self) -> Vec<Stat> {
        [(People::Followers, "1 follower", "{} followers"), (People::Following, "1 following", "{} following")]
            .into_iter()
            .filter_map(|(kind, one, many)| {
                let n = self.people_names(kind).ok()?.len() as u64;
                Some(Stat { number: n, one, many, open: Some((Self::people_title(kind), Message::OpenPeople(kind))) })
            })
            .collect()
    }

    /// The top of a profile: one name box across the page in the picture's colour, with the picture, the name, the counts and
    /// the buttons. The counts come under it where it has no room for them.
    fn profile_box<'a>(&'a self, face: Option<&'a Face>, name: &'a str, address: Option<&'a str>, stats: Vec<Stat>, buttons_w: f32, buttons: impl FnOnce(&'a Self, namebox::Inks) -> Element<'a, Message>) -> iced::widget::Column<'a, Message> {
        let content = self.page_content_width();
        let compact = bp::of(content) == bp::Width::Compact;
        let (high, side) = if compact { (size::PROFILE_BOX_COMPACT_H, size::PROFILE_FACE_COMPACT) } else { (size::PROFILE_BOX_H, size::PROFILE_FACE) };
        let (edge, gap) = ((high - side) / 2.0, if compact { space::S } else { space::L });
        let inks = cover_inks(face.and_then(|f| f.colour).map(on_theme));
        // A ring in the box's ink: the picture has the box's own colour.
        let inner = side - 2.0 * stroke::HAIRLINE;
        let picture: Element<'a, Message> = match face {
            Some(f) => iced::widget::image(f.picture.clone()).width(Length::Fixed(inner)).height(Length::Fixed(inner)).content_fit(iced::ContentFit::Cover).border_radius(inner / 2.0).into(),
            None => self.placeholder_cut(inner, ph::USER, (inner / 2.0).into()),
        };
        let ring = container(picture).padding(stroke::HAIRLINE).style(move |_| container::Style { border: iced::Border { color: alpha(inks.words, ui::theme::namebox::ICON_EDGE), width: stroke::HAIRLINE, radius: (side / 2.0).into() }, ..Default::default() });
        let room = (content - edge - side - gap - space::S - buttons_w - space::S).max(space::XXL);
        let head = Head {
            picture: Box::new(|_, _| Space::new().into()),
            name,
            line: Box::new(move |room, ink| match address {
                // One line, cut to the name's room, whole on hover.
                Some(whole) => {
                    let shown = fit(whole, room, ty::CAPTION);
                    cut_tip(whole, &shown, text(shown.clone()).size(ty::CAPTION).color(ink).wrapping(iced::widget::text::Wrapping::None))
                }
                None => Space::new().into(),
            }),
            inks,
            play: None,
            play_words: "",
            actions: Vec::new(),
            facts: String::new(),
            under: None,
        };
        let mut words = column![self.box_words(&head, room, !compact)].spacing(space::XXS).width(Length::Fixed(room));
        let inside = counts_in_box(content, lines_of(&stats, room).len());
        let (within, after) = if inside { (Some(stats), None) } else { (None, Some(stats)) };
        words = words.push(within.map(|s| self.stats_line(s, room, Some(inks.words))));
        let line = row![ring, Space::new().width(Length::Fixed(gap)), words, Space::new().width(Length::Fill), buttons(self, inks)].align_y(Alignment::Center);
        let line = container(line).width(Length::Fixed(content)).height(Length::Fixed(high)).align_y(Alignment::Center).padding(Padding { left: edge, right: space::S, ..Padding::ZERO });
        column![still_box(inks, Color::WHITE, cover_radius(high).into(), line)].push(after.filter(|s| !s.is_empty()).map(|s| self.stats_line(s, content, None))).spacing(space::S)
    }

    /// The room `n` buttons take in the box.
    fn box_buttons_w(n: usize) -> f32 {
        n as f32 * size::TARGET + n.saturating_sub(1) as f32 * space::XS
    }

    /// The picture on the open profile, whose colour its top takes.
    fn open_face(&self) -> Option<&Face> {
        match &self.viewed_user {
            Some(name) => self.user_avatars.get(name),
            None => self.user_avatars.get(&self.server_user).or(self.avatar.as_ref()),
        }
    }

    pub(super) fn profile_wash(&self) -> Element<'_, Message> {
        let high = if bp::of(self.page_content_width()) == bp::Width::Compact { size::PROFILE_BOX_COMPACT_H } else { size::PROFILE_BOX_H };
        let colour = self.open_face().and_then(|f| f.colour).map_or(self.accent, on_theme);
        self.wash(PROFILE_WASH, colour, size::PAGE_HEADER_H + high + 2.0 * space::L + space::XXL)
    }

    /// Whether a profile (yours or another person's, not a list of people) is what the page shows.
    pub(super) fn profile_shown(&self) -> bool {
        self.nav == Nav::Profile && self.all_page.is_none() && self.album_page.is_none() && self.playlist_page.is_none() && self.artist_page.is_none() && self.has_pages() && self.search.trim().is_empty() && !(self.server.is_some() && self.people_page.is_some())
    }

    /// The words of a Now playing strip: what it is in the accent, the song and the artist on one line under it.
    fn strip_words<'a>(&self, what: &str, title: &str, artist: &str, room: f32) -> Element<'a, Message> {
        let (title_shown, rest) = name_and_rest(title, artist, room, ty::BODY);
        let spans: Vec<iced::widget::text::Span<'a, ()>> = vec![iced::widget::span(title_shown).color(pal().text_primary), iced::widget::span(rest).color(pal().text_secondary)];
        column![label(what).color(self.accent), iced::widget::rich_text(spans).size(ty::BODY).wrapping(iced::widget::text::Wrapping::None)].into()
    }

    /// The top artists, ranked: the first as a wide picture, the others as numbered cards with how often they were played. A
    /// press opens the artist; one the library does not have is a card that opens nothing.
    fn top_artists(&self, rows: &[(String, u32)], width: f32) -> Element<'_, Message> {
        let plays_words = |plays: u32| if plays == 1 { i18n::tr("1 play").to_string() } else { i18n::trf("{} plays", &[i18n::number(u64::from(plays))]) };
        // As wide as the longest count needs, so the counts line up and the names get the rest.
        let widest = |words: &dyn Fn(u32) -> String| rows.iter().map(|(_, n)| drawn_width(&words(*n), ty::CAPTION, body_font())).fold(0.0, f32::max);
        let room_beside = |plays_w: f32| width - 2.0 * space::S - size::RANK_W - size::ROW_COVER - 3.0 * space::S - plays_w;
        // The word leaves before a name is cut: the number alone, as on the genre tags.
        let whole = widest(&plays_words);
        let cut = rows.iter().any(|(name, _)| fit(name, room_beside(whole).max(space::XXL), ty::BODY) != *name);
        let count_words = |plays: u32| if cut { i18n::number(u64::from(plays)) } else { plays_words(plays) };
        let plays_w = widest(&count_words);
        let room = room_beside(plays_w);
        let mut list = column![].spacing(space::XS);
        for (i, (name, plays)) in rows.iter().enumerate() {
            let artist = self.artist_named(name);
            if let (0, Some(a)) = (i, artist) {
                let line = format!("1 · {}", plays_words(*plays));
                let picture = WidePicture { id: Some(&a.id), cover: a.cover_art.as_deref(), large: None, name: &a.name, line, open: Message::ShowArtist(a.id.clone(), a.name.clone()), pin: false, words: 1.0 };
                list = list.push(self.wide_picture(picture, width, size::ARTIST_WIDE_H, None));
                continue;
            }
            let shown = fit(name, room.max(space::XXL), ty::BODY);
            let inside = row![
                container(text((i + 1).to_string()).size(ty::CAPTION).color(pal().text_secondary)).width(Length::Fixed(size::RANK_W)).align_x(iced::alignment::Horizontal::Right),
                self.artist_art(artist.and_then(|a| a.cover_art.as_deref()), size::ROW_COVER),
                container(clip::clip(text(shown.clone()).size(ty::BODY).wrapping(iced::widget::text::Wrapping::None))).width(Length::Fill),
                container(text(count_words(*plays)).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None)).width(Length::Fixed(plays_w)).align_x(iced::alignment::Horizontal::Right),
            ]
            .spacing(space::S)
            .align_y(Alignment::Center);
            let line = button(container(inside).center_y(Length::Fill)).width(Length::Fill).height(Length::Fixed(size::SONG_CARD_SLIM_H)).padding([0.0, space::S]).style(row_press(self.accent)).on_press_maybe(artist.map(|a| Message::ShowArtist(a.id.clone(), a.name.clone())));
            let line: Element<'_, Message> = match artist {
                Some(_) => tip(line, &i18n::trf("Open {}", &[name.clone()])),
                None => cut_tip(name, &shown, line),
            };
            // (A wash that needs no word from the app: these cards are no songs, whose hover it follows.)
            let line = veil::veil(line, if artist.is_some() { alpha(self.accent, tint::HOVER) } else { Color::TRANSPARENT }).rounded(cover_radius(size::SONG_CARD_H));
            list = list.push(container(line).style(card_face(self.accent, None)));
        }
        list.into()
    }

    /// The top genres as tags with their plays. A tag opens the genre.
    fn top_genres(&self, rows: &[(String, u32)], width: f32) -> Element<'_, Message> {
        let mut tags = row![].spacing(space::XS);
        for (name, plays) in rows {
            let shown = fit(name, (width - 4.0 * space::S - size::TIME_W).max(space::XXL), ty::BODY);
            let spans: Vec<iced::widget::text::Span<'_, ()>> = vec![
                iced::widget::span(shown.clone()).color(pal().text_primary),
                iced::widget::span(format!("  {}", i18n::number(*plays as u64))).color(pal().text_secondary).size(ty::CAPTION),
            ];
            let inside = container(iced::widget::rich_text(spans).size(ty::BODY).wrapping(iced::widget::text::Wrapping::None)).height(Length::Fill).align_y(Alignment::Center);
            let tag = button(inside).height(Length::Fixed(size::BUTTON_H)).padding([0.0, space::S]).style(outline_button(self.accent, false)).raised().on_press(Message::ShowGenre(Some(name.clone())));
            tags = tags.push(tip(tag, &i18n::trf("Open {}", &[name.clone()])));
        }
        tags.wrap().vertical_spacing(space::XS).into()
    }

    /// The artist of your library with this name, for a picture and a way to their page.
    fn artist_named(&self, name: &str) -> Option<&vizamba_storage::model::Artist> {
        self.library.as_ref()?.artists.iter().find(|a| a.name.eq_ignore_ascii_case(name))
    }

    /// The names of the top artists the open profile shows, whose pictures are wanted.
    fn profile_artist_names(&self) -> Vec<&str> {
        match &self.viewed_user {
            None => self.home_data.artist_plays.iter().map(|(n, _)| n.as_str()).collect(),
            Some(who) => match &self.viewed_profile {
                Some((n, Ok(p))) if n == who => p.summary.top_artists.iter().map(|r| r.name.as_str()).collect(),
                _ => Vec::new(),
            },
        }
    }

    /// The covers of the top artists on the open profile.
    pub(super) fn profile_artist_covers(&self) -> Vec<String> {
        self.profile_artist_names().into_iter().filter_map(|n| self.artist_named(n).and_then(|a| a.cover_art.clone())).collect()
    }

    /// Who is played most, which genres and, on your own profile, who else is on the server (`people`, in the width given):
    /// the artists beside the other two on a wide page, else one under the other.
    fn taste<'a>(&'a self, artists: &[(String, u32)], genres: &[(String, u32)], people: Option<&dyn Fn(f32) -> Element<'a, Message>>) -> Element<'a, Message> {
        let content = self.page_content_width();
        if artists.is_empty() && genres.is_empty() {
            let nothing = self.empty_compact(ph::CHART_BAR, i18n::tr("Nothing played yet."), i18n::tr("What you play most shows up here."), None);
            return column![nothing].push(people.map(|p| p(content))).spacing(space::XL).into();
        }
        let wide = content >= 2.0 * size::PROFILE_COL_MIN_W + space::XL && !artists.is_empty() && (!genres.is_empty() || people.is_some());
        // Three parts of the width for the artists, two for the rest (`PROFILE_ARTISTS_SHARE`).
        let between = content - space::XL;
        let (artists_w, rest_w) = if wide { (between * size::PROFILE_ARTISTS_SHARE, between * (1.0 - size::PROFILE_ARTISTS_SHARE)) } else { (content, content) };
        let artists = (!artists.is_empty()).then(|| container(column![label(i18n::tr("Top artists")), self.top_artists(artists, artists_w)].spacing(space::S)).width(Length::Fixed(artists_w)));
        let genres = (!genres.is_empty()).then(|| column![label(i18n::tr("Top genres")), self.top_genres(genres, rest_w)].spacing(space::S));
        let rest = column![genres].push(people.map(|p| p(rest_w))).spacing(space::XL);
        if wide { row![artists, container(rest).width(Length::Fixed(rest_w))].spacing(space::XL).into() } else { column![artists, rest].spacing(space::XL).into() }
    }

    /// What the Overview tab shows: your taste and who else is on the server.
    fn overview_tab(&self, online: bool) -> Element<'_, Message> {
        let people = |w: f32| self.on_this_server(w);
        self.taste(&self.home_data.artist_plays, &self.home_data.genre_plays, (online && self.share_activity).then_some(&people))
    }

    /// The others on this server, a card for each: who listens now, then who was seen since the program started.
    fn on_this_server(&self, w: f32) -> Element<'_, Message> {
        let mut cards: Vec<Element<'_, Message>> = Vec::new();
        for n in &self.activity {
            cards.push(self.person_card(Listener { name: &n.username, song: &n.song, minutes: n.minutes_ago, player: n.player.as_deref() }, w));
        }
        let now_ms_ = now_ms();
        for u in self.seen_users.iter().filter(|u| !self.activity.iter().any(|n| n.username == u.name)) {
            let minutes = (now_ms_.saturating_sub(u.seen_ms) / 60_000).min(u32::MAX as u64) as u32;
            cards.push(self.person_card(Listener { name: &u.name, song: &u.song, minutes, player: None }, w));
        }
        if cards.is_empty() {
            // Nobody is only said once the service or server has answered.
            cards.push(match &self.activity_error {
                Some(e) => text(e.clone()).size(ty::BODY).color(pal().text_secondary).into(),
                None if !self.activity_heard => text(i18n::tr("Looking…")).size(ty::BODY).color(pal().text_secondary).into(),
                None => self.empty_compact(ph::USERS_THREE, i18n::tr("Nobody else is listening"), i18n::tr("When someone on your server plays a song, you will see it here."), None),
            });
        }
        column![label(i18n::tr("On this server")), iced::widget::Column::with_children(cards).spacing(space::XS)].spacing(space::S).into()
    }

    /// The Liked tab: the songs you starred, and SHOW ALL when there are more than it holds.
    fn liked_tab(&self) -> Element<'_, Message> {
        let Some(lib) = &self.library else { return self.loading_rows(LOADING_ROWS / 2) };
        let songs: Vec<&Song> = lib.favourite_songs(&self.favourites).into_iter().take(PROFILE_LIKED_SHOWN).collect();
        if songs.is_empty() {
            return self.empty_compact(ph::STAR, i18n::tr("No favourites yet"), i18n::tr("Press the star on a song and it shows up here."), self.empty_way(&i18n::upper(i18n::tr("Browse songs")), Message::Navigate(Nav::Songs)));
        }
        let more = self.liked() > songs.len();
        let mut list = column![self.song_rows(songs.into_iter(), self.page_room())].spacing(space::M);
        if more {
            list = list.push(text_button(i18n::tr("SHOW ALL"), self.accent, false).on_press(Message::OpenFavouritesPage));
        }
        list.into()
    }

    /// The tabs of your own profile.
    fn profile_tabs(&self) -> Element<'_, Message> {
        let tab = self.profile_tab;
        let tabs = [(ph::USER, "Overview", ProfileTab::Overview), (ph::STAR, "Liked", ProfileTab::Liked), (ph::PLAYLIST, "Playlists", ProfileTab::Playlists)];
        let tabs: Vec<(char, &'static str, bool, Message)> = tabs.into_iter().map(|(glyph, name, t)| (glyph, name, t == tab, Message::ProfileTab(t))).collect();
        column![self.tab_bar(tabs, self.page_content_width(), widget_views::TabLook::Sections), hairline_h()].into()
    }

    pub(super) fn profile_page(&self) -> Element<'_, Message> {
        let online = self.server.is_some();
        // Without a server the profile is this device's: its plays, favourites and playlists.
        if !self.has_pages() {
            return self.empty_state(ph::USER, i18n::tr("Profile needs a server"), i18n::tr("Connect to a server first"), self.empty_way(i18n::tr("CONNECT A SERVER"), Message::OpenServerSettings));
        }
        if let (Some(kind), true) = (self.people_page, online) {
            return self.people_view(kind);
        }
        if let (Some(name), true) = (&self.viewed_user, online) {
            return self.user_profile_page(name);
        }
        let liked = self.liked();
        let mut stats = vec![
            Stat::new(self.home_data.total_plays as u64, "1 play", "{} plays"),
            Stat::new(liked as u64, "1 liked", "{} liked"),
            Stat::new(self.profile_playlists().count() as u64, "1 playlist", "{} playlists"),
        ];
        if online && self.activity_client.is_some() {
            stats.extend(self.follow_stats());
        }
        let has_liked = liked > 0;
        let actions = own_actions(online, self.share_activity, self.own_avatar_custom, has_liked);
        // A narrow box keeps only Play in the open, and the dots that hold the rest (one action needs no dots).
        let open = if bp::of(self.page_content_width()) == bp::Width::Compact { usize::from(actions.len() == 1) } else { 2 };
        let buttons_w = Self::box_buttons_w(open.min(actions.len()) + usize::from(actions.len() > open) + 1);
        let name = if self.server_user.is_empty() { i18n::tr("You") } else { &self.server_user };
        let hero = self.profile_box(self.open_face(), name, online.then_some(self.server_url.as_str()), stats, buttons_w, |app, inks| {
            let play = app.box_play(i18n::tr("Play liked songs"), has_liked.then_some(Message::PlayFavourites), inks);
            app.person_buttons("", actions, open, |glyph, on, words, msg| app.box_action(glyph, on, words, msg, inks)).push(play).into()
        });
        let body: Element<'_, Message> = match self.profile_tab {
            ProfileTab::Overview => self.overview_tab(online),
            ProfileTab::Liked => self.liked_tab(),
            ProfileTab::Playlists => self.playlist_grid_of(false),
        };
        // The chosen section arrives as a page does.
        let body = motion::appear(motion::key(self.profile_tab), pal().bg_base, body).settled().length(motion::PAGE);
        column![column![hero, self.profile_tabs()].spacing(space::S), body].spacing(space::L).into()
    }

    pub(super) fn user_profile_page<'a>(&'a self, name: &'a str) -> Element<'a, Message> {
        let profile = match &self.viewed_profile {
            Some((n, Ok(p))) if n == name => Some(p),
            _ => None,
        };
        let playing = self.activity.iter().find(|n| n.username == name);
        let mut stats: Vec<Stat> = Vec::new();
        if let Some(p) = profile {
            stats.push(Stat::new(p.summary.plays as u64, "1 play", "{} plays"));
            stats.push(Stat::new(p.summary.liked as u64, "1 liked", "{} liked"));
            stats.push(Stat::new(p.summary.playlists as u64, "1 playlist", "{} playlists"));
            stats.extend(self.follow_stats());
        }
        let content = self.page_content_width();
        let actions = person_actions(name, &self.person(name, playing.map(|n| n.song.id.clone())));
        // Follow stays in the open; react and invite do where the page is wide enough. Blocking is rare: it is always in the dots.
        let open = if bp::of(content) == bp::Width::Compact { 1 } else { actions.len().saturating_sub(1) };
        let buttons_w = Self::box_buttons_w(if actions.is_empty() { 0 } else { open + 1 });
        let hero = self.profile_box(self.open_face(), name, None, stats, buttons_w, |app, inks| {
            app.person_buttons(name, actions, open, |glyph, on, words, msg| app.box_action(glyph, on, words, msg, inks)).into()
        });

        // What they play now, with how far into the song they are.
        let now = playing.map(|n| {
            let progress = self.activity_progress.get(name).copied();
            let at = now_ms();
            let is_playing = progress.is_none_or(|p| p.playing);
            let times = progress.map(|p| format!("{} / {}", mmss((p.position_ms(at) / 1000) as u32), mmss((p.duration_ms / 1000) as u32))).unwrap_or_default();
            let times_w = drawn_width(&times, ty::CAPTION, body_font()).ceil();
            let room = content - 2.0 * space::XS - size::SONG_COVER - 2.0 * space::S - times_w;
            let what = if is_playing { i18n::tr("Now playing") } else { i18n::tr("Paused") };
            let mut words = column![clip::clip(self.strip_words(what, &n.song.title, n.song.artist.as_deref().unwrap_or_default(), room))].spacing(space::XXS).width(Length::Fill);
            if let Some(p) = progress {
                words = words.push(self.progress_line(p.fraction(at)));
            }
            let end = text(times).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None);
            let inside = row![self.art(n.song.cover_art.as_deref(), size::SONG_COVER), words, end].spacing(space::S).align_y(Alignment::Center);
            let play = button(container(inside).center_y(Length::Fill)).width(Length::Fill).height(Length::Fixed(size::SONG_CARD_H)).padding(Padding { left: space::XS, right: space::S, ..Padding::ZERO }).style(row_press(self.accent)).on_press(Message::PlaySong(Box::new(n.song.clone())));
            let card = container(tip(play, &i18n::trf("Play “{}”", &[n.song.title.clone()]))).style(card_face(self.accent, self.card_wash(&n.song.id, false)));
            mouse_area(card).on_enter(Message::HoverSong(Some(n.song.id.clone()))).on_exit(Message::HoverSongOff(n.song.id.clone()))
        });

        let mut page = column![hero.push(now)].spacing(space::XL);
        match (&self.viewed_profile, profile) {
            (_, Some(p)) => {
                let rank = |rows: &[vizamba_core::activity::Ranked]| -> Vec<(String, u32)> { rows.iter().map(|r| (r.name.clone(), r.plays)).collect() };
                page = page.push(self.taste(&rank(&p.summary.top_artists), &rank(&p.summary.top_genres), None));
                let private = format!("{} {}", i18n::tr("They share these numbers. Their liked songs and playlists stay private."), i18n::tr("Mixes only pick songs from them, if they share."));
                page = page.push(text(private).size(ty::CAPTION).color(pal().text_secondary));
            }
            (Some((n, Err(e))), None) if n == name => {
                page = page.push(
                    column![
                        text(i18n::tr("This person shares no profile (or the activity service cannot be reached).")).size(ty::BODY).color(pal().text_secondary),
                        text(e.clone()).size(ty::CAPTION).color(pal().text_secondary),
                    ]
                    .spacing(space::XS),
                );
            }
            _ => page = page.push(column![text(i18n::tr("Loading…")).size(ty::BODY).color(pal().text_secondary), self.loading_rows(LOADING_ROWS / 2)].spacing(space::M)),
        }
        page.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_is_split_round_its_number() {
        let _language = crate::i18n::tests::LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(Stat::new(553, "1 play", "{} plays").words(), (String::new(), "553".to_string(), " plays".to_string()));
        assert_eq!(Stat::new(1, "1 follower", "{} followers").words(), (String::new(), "1".to_string(), " follower".to_string()));
        assert_eq!(Stat::new(12_345, "1 liked", "{} liked").words().1, "12,345");
    }

    #[test]
    fn a_line_takes_what_fits_and_at_least_one() {
        assert_eq!(super::line_counts(&[40.0, 40.0, 40.0], 10.0, 100.0), [2, 1]);
        assert_eq!(super::line_counts(&[200.0, 40.0], 10.0, 100.0), [1, 1]);
        assert!(super::line_counts(&[], 10.0, 100.0).is_empty());
    }

    #[test]
    fn the_counts_leave_the_box_on_a_narrow_page() {
        assert!(counts_in_box(900.0, 1));
        assert!(counts_in_box(600.0, 2), "two lines still stand under the name");
        assert!(!counts_in_box(600.0, 3), "three would not");
        assert!(!counts_in_box(296.0, 1), "a narrow page's box is only the picture, the name and the buttons");
    }

    #[test]
    fn followers_and_following_take_the_next_line_together() {
        let w = [50.0; 5];
        assert_eq!(stat_lines(&w, Some(3), 10.0, 300.0), [5], "all on one line where it fits");
        assert_eq!(stat_lines(&w, Some(3), 10.0, 240.0), [3, 2]);
        assert_eq!(stat_lines(&w, None, 10.0, 240.0), [4, 1], "nothing to keep together");
        assert_eq!(stat_lines(&w, Some(3), 10.0, 110.0), [2, 1, 2], "together also where the others take two lines");
        assert_eq!(stat_lines(&w[..4], Some(1), 10.0, 110.0), [2, 2], "but never for a line more: apart it would be three");
        assert_eq!(stat_lines(&w[..2], Some(0), 10.0, 60.0), [1, 1]);
    }

    #[test]
    fn another_persons_box_offers_follow_react_invite() {
        let glyphs = |p: &Person| person_actions("bob", p).iter().map(|a| a.glyph).collect::<Vec<_>>();
        let listening = Person { own: false, following: false, blocked: false, song: Some("s1".into()), invite: true, reacting: false };
        assert_eq!(glyphs(&listening), [ph::USER_PLUS, ph::SMILEY, ph::USERS_THREE, ph::PROHIBIT]);
        let quiet = Person { following: true, song: None, invite: false, ..listening };
        assert_eq!(glyphs(&quiet), [ph::USER_MINUS, ph::PROHIBIT], "nothing plays, so there is nothing to react to");
        assert!(person_actions("bob", &quiet)[0].on);
        assert!(glyphs(&Person { own: true, ..quiet }).is_empty(), "nobody follows or blocks themselves");
    }

    #[test]
    fn a_card_in_a_list_offers_what_is_new() {
        let glyphs = |p: Person| card_actions("bob", &p).iter().map(|a| a.glyph).collect::<Vec<_>>();
        let stranger = || Person { own: false, following: false, blocked: false, song: Some("s1".into()), invite: false, reacting: false };
        assert_eq!(glyphs(stranger()), [ph::USER_PLUS, ph::SMILEY]);
        assert_eq!(glyphs(Person { following: true, invite: true, ..stranger() }), [ph::SMILEY, ph::USERS_THREE], "following is taken back on their profile");
        assert!(glyphs(Person { own: true, ..stranger() }).is_empty());
    }

    #[test]
    fn your_own_box_has_online_activity_beside_shuffle() {
        let glyphs = |online, custom| own_actions(online, true, custom, true).iter().map(|a| a.glyph).collect::<Vec<_>>();
        assert_eq!(glyphs(true, true), [ph::GLOBE, ph::SHUFFLE, ph::IMAGE, ph::TRASH]);
        assert_eq!(glyphs(true, false), [ph::GLOBE, ph::SHUFFLE, ph::IMAGE]);
        assert_eq!(glyphs(false, false), [ph::SHUFFLE], "the picture and online activity are the server's");
    }

    #[test]
    fn a_strip_keeps_the_title_whole_before_the_artist() {
        assert_eq!(name_and_rest("Song", "Artist", 1000.0, ty::BODY), ("Song".to_string(), "  ·  Artist".to_string()));
        assert_eq!(name_and_rest("Song", "", 1000.0, ty::BODY), ("Song".to_string(), String::new()));
        let (title, rest) = name_and_rest("A very long name of a song that does not fit", "Artist", 100.0, ty::BODY);
        assert!(title.ends_with('…') && rest.is_empty(), "{title:?} {rest:?}");
    }
}
