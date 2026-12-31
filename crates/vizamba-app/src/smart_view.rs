use std::collections::HashSet;

use vizamba_core::smartplaylist::{self as sp, Failure, Field as SpField, Kept, Op, Problem, Rules, RulesError, Shape, SortBy, SortKey, Unsupported};

use iced::widget::{column, row};

use super::prefs_view::Opt;
use super::*;

/// The words of a sentence in the language the program is in.
struct Spoken;

impl sp::Words for Spoken {
    fn say(&self, english: &'static str, parts: &[String]) -> String {
        i18n::fill(i18n::tr(english), parts)
    }
}

/// What a person has typed into one rule.
#[derive(Debug, Clone)]
pub(super) struct Row {
    field: SpField,
    op: Op,
    a: String,
    b: String,
    flag: bool,
}

impl Row {
    fn new() -> Row {
        let field = SpField::Genre;
        Row { field, op: field.default_op(), a: String::new(), b: String::new(), flag: true }
    }

    fn of(c: &sp::Condition) -> Row {
        let (a, b, flag) = c.inputs();
        Row { field: c.field, op: c.op, a, b, flag }
    }

    fn condition(&self) -> Result<sp::Condition, Problem> {
        sp::Condition::from_inputs(self.field, self.op, &self.a, &self.b, self.flag)
    }
}

/// Why the rules cannot be edited here: said in words, and nothing is sent.
#[derive(Debug, Clone)]
enum Cannot {
    /// Someone else's playlist.
    NotYours,
    Rules(RulesError),
    Failed(Failure),
}

#[derive(Debug, Clone)]
enum Phase {
    /// The rules are being read from the server.
    Reading,
    Ready,
    Cannot(Cannot),
}

/// The editor's form: what is typed, not yet what is saved.
#[derive(Debug, Clone)]
pub(super) struct Draft {
    /// The playlist being changed; none for a new one.
    id: Option<String>,
    name: String,
    phase: Phase,
    match_all: bool,
    rows: Vec<Row>,
    sort: Vec<SortKey>,
    limit: String,
    /// What the rules hold that has no box here; written back as it was.
    kept: Kept,
    saving: bool,
    /// SAVE was pressed: what is missing is said now (not while the form is still being filled in).
    tried: bool,
}

impl Draft {
    fn new(id: Option<String>, name: String, phase: Phase) -> Draft {
        Draft { id, name, phase, match_all: true, rows: vec![Row::new()], sort: Vec::new(), limit: String::new(), kept: Kept::default(), saving: false, tried: false }
    }

    fn fill(&mut self, name: String, rules: &Rules) {
        self.name = name;
        self.match_all = rules.match_all;
        self.rows = rules.conditions.iter().map(Row::of).collect();
        self.sort = rules.sort.clone();
        self.limit = rules.limit.map(|n| n.to_string()).unwrap_or_default();
        self.kept = rules.kept.clone();
    }

    /// The rules as they stand, or what is wrong: the number of the rule (from 1; none for the form) and what.
    fn rules(&self) -> Result<Rules, Vec<(Option<usize>, Problem)>> {
        let mut wrong = Vec::new();
        if self.name.trim().is_empty() {
            wrong.push((None, Problem::NoName));
        }
        let mut conditions = Vec::new();
        for (i, r) in self.rows.iter().enumerate() {
            match r.condition() {
                Ok(c) => conditions.push(c),
                Err(p) => wrong.push((Some(i + 1), p)),
            }
        }
        let limit = match sp::limit_from_input(&self.limit) {
            Ok(l) => l,
            Err(p) => {
                wrong.push((None, p));
                None
            }
        };
        let rules = Rules { match_all: self.match_all, conditions, sort: self.sort.clone(), limit, kept: self.kept.clone() };
        wrong.extend(rules.problems().into_iter().map(|p| (None, p)));
        if wrong.is_empty() { Ok(rules) } else { Err(wrong) }
    }

    /// The rules that can be read so far, for the sentence under the form (a rule being typed is left out of it).
    fn so_far(&self) -> Rules {
        let limit = sp::limit_from_input(&self.limit).ok().flatten();
        Rules { match_all: self.match_all, conditions: self.rows.iter().filter_map(|r| r.condition().ok()).collect(), sort: self.sort.clone(), limit, kept: self.kept.clone() }
    }
}

#[cfg(debug_assertions)]
static DEBUG_OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Default)]
pub(super) struct Smart {
    /// Whether the server is a Navidrome: not known until it has been asked.
    navidrome: Option<bool>,
    /// The playlists of this server that fill themselves (all users').
    ids: HashSet<String>,
    draft: Option<Draft>,
    /// Rises with every question about the editor's playlist: an answer that comes after a newer one is dropped.
    turn: u64,
    /// The same for the question of what the server is (the editor's questions never make it stale).
    probe: u64,
}

#[derive(Debug, Clone)]
pub(super) enum Msg {
    /// The server was asked what it is, and which playlists are smart.
    Probed(u64, Result<(bool, HashSet<String>), String>),
    /// NEW SMART PLAYLIST.
    New,
    /// EDIT RULES of this playlist (id, name).
    Edit(String, String),
    Read(u64, Result<(String, Result<Rules, RulesError>, bool), Failure>),
    Name(String),
    MatchAll(bool),
    AddRule,
    RemoveRule(usize),
    PickField(usize, SpField),
    PickOp(usize, Op),
    A(usize, String),
    B(usize, String),
    Flag(usize, bool),
    AddSort,
    RemoveSort(usize),
    PickSort(usize, SortBy),
    Reverse(usize),
    Limit(String),
    Save,
    /// The playlist's name and whether it was changed (not made) go along, since the window may be another one by then.
    Saved(u64, String, Option<String>, Result<(Option<String>, Vec<Playlist>), Failure>),
}

fn up(m: Msg) -> Message {
    Message::Smart(m)
}

fn said(p: Problem) -> &'static str {
    match p {
        Problem::NoName => "Give the playlist a name.",
        Problem::NoRules => "Add at least one rule.",
        Problem::TooManyRules => "That is more rules than the editor holds.",
        Problem::Empty => "needs a value.",
        Problem::TooLong => "is too long.",
        Problem::NotANumber => "needs a number.",
        Problem::RangeBackwards => "starts after it ends.",
        Problem::NotADate => "needs a date like 2024-03-31.",
        Problem::NotDays => "needs a whole number of days, one or more.",
        Problem::BadLimit => "The limit is a whole number, at least one.",
    }
}

/// What to tell the person about a call that failed.
fn failed(f: &Failure) -> String {
    match f {
        Failure::Unsupported => i18n::tr("This server cannot change smart playlists.").to_string(),
        Failure::Denied => i18n::tr("The server does not let you do that to this playlist.").to_string(),
        Failure::Gone => i18n::tr("This playlist is not on the server any more.").to_string(),
        Failure::Refused => i18n::tr("The server did not accept these rules.").to_string(),
        Failure::NeedsHttps => i18n::tr("Smart playlists need an https address: the server's own login sends your password.").to_string(),
        Failure::Other(e) => i18n::trf("The server said: {}", std::slice::from_ref(e)),
    }
}

/// How wide the first column of the editor is: the same for every rule, sorting and the limit, so they stand in one column,
/// and wide enough for the longest field in the language shown.
fn smart_field_w() -> f32 {
    pick_width(SpField::ALL.iter().map(|f| i18n::tr(f.label())), size::SMART_FIELD_W)
}

impl App {
    /// Is the server a Navidrome (the only one with smart playlists)? Everything about them is shown only then.
    pub(super) fn smart_on(&self) -> bool {
        self.server.is_some() && self.smart.navidrome == Some(true)
    }

    /// Does this playlist fill itself? Songs are not added to it or taken out by hand (the server refuses).
    pub(super) fn is_smart(&self, id: &str) -> bool {
        self.smart_on() && self.smart.ids.contains(id)
    }

    /// Another server or login: what was known belongs to the one before.
    pub(super) fn smart_forget(&mut self) {
        self.smart = Smart { turn: self.smart.turn + 1, probe: self.smart.probe + 1, ..Smart::default() };
    }

    /// Ask what the server is and which playlists fill themselves.
    pub(super) fn smart_probe(&mut self) {
        let Some(client) = self.server.clone() else { return };
        self.smart.probe += 1;
        let turn = self.smart.probe;
        self.spawn(async move {
            let found = async {
                if !sp::is_navidrome(&client.ping().await.map_err(|e| e.to_string())?) {
                    return Ok((false, HashSet::new()));
                }
                // A server on plain http is still a Navidrome; only the list of smart ones cannot be had.
                Ok((true, sp::smart_ids(&client).await.unwrap_or_default()))
            }
            .await;
            up(Msg::Probed(turn, found))
        });
    }

    /// NEW SMART PLAYLIST: beside NEW PLAYLIST, only on a Navidrome.
    pub(super) fn smart_new_button(&self) -> Option<Element<'_, Message>> {
        self.smart_on().then(|| text_button(i18n::tr("NEW SMART PLAYLIST"), self.accent, false).on_press(up(Msg::New)).into())
    }

    /// EDIT RULES: on the page of a smart playlist.
    pub(super) fn smart_edit_button(&self, p: &Playlist) -> Element<'_, Message> {
        text_button(i18n::tr("EDIT RULES"), self.accent, false).on_press(up(Msg::Edit(p.id.clone(), p.name.clone()))).into()
    }

    /// The marker of a smart playlist and the words that go with it.
    pub(super) fn smart_marker(&self) -> Element<'_, Message> {
        tip(icon(ph::LIST_MAGNIFYING_GLASS, icon_size::XS).color(pal().text_muted), i18n::tr("Smart playlist"))
    }

    /// The muted line on a smart playlist's page.
    pub(super) fn smart_line(&self) -> Element<'_, Message> {
        row![self.smart_marker(), text(i18n::tr("Updates itself.")).size(ty::CAPTION).color(pal().text_secondary)].spacing(space::XS).align_y(Alignment::Center).into()
    }

    pub(super) fn smart_update(&mut self, m: Msg) {
        match m {
            Msg::Probed(turn, found) => {
                if turn != self.smart.probe {
                    return;
                }
                if let Ok((navidrome, ids)) = found {
                    self.smart.navidrome = Some(navidrome);
                    self.smart.ids = ids;
                    // Debug builds, for screenshots: VIZAMBA_DEBUG_SMART=list (the Playlists page), page:ID (a playlist's page),
                    // new (the editor, empty) or edit:ID (the editor on a playlist); the demo server's are sp1 to sp3.
                    #[cfg(debug_assertions)]
                    if let (Ok(v), false) = (std::env::var("VIZAMBA_DEBUG_SMART"), DEBUG_OPENED.swap(true, std::sync::atomic::Ordering::Relaxed)) {
                        self.tasks.push(Task::done(match v.split_once(':') {
                            Some(("page", id)) => Message::OpenPlaylistPage(id.to_string()),
                            Some(("edit", id)) => up(Msg::Edit(id.to_string(), id.to_string())),
                            _ if v == "new" => up(Msg::New),
                            _ => Message::Navigate(Nav::Playlists),
                        }));
                    }
                }
            }
            Msg::New => {
                if self.smart_on() {
                    self.smart.draft = Some(Draft::new(None, String::new(), Phase::Ready));
                    self.dialog = Some(Dialog::SmartRules);
                }
            }
            Msg::Edit(id, name) => {
                let Some(client) = self.server.clone().filter(|_| self.is_smart(&id)) else { return };
                self.smart.turn += 1;
                let turn = self.smart.turn;
                self.smart.draft = Some(Draft::new(Some(id.clone()), name, Phase::Reading));
                self.dialog = Some(Dialog::SmartRules);
                self.spawn(async move {
                    up(Msg::Read(turn, sp::read(&client, &id).await.map(|(smart, mine)| (smart.name, smart.rules, mine)).map_err(|e| sp::failure(&e))))
                });
            }
            Msg::Read(turn, result) => {
                if turn != self.smart.turn {
                    return;
                }
                let Some(d) = self.smart.draft.as_mut() else { return };
                d.phase = match result {
                    Err(f) => Phase::Cannot(Cannot::Failed(f)),
                    Ok((_, _, false)) => Phase::Cannot(Cannot::NotYours),
                    Ok((_, Err(e), true)) => Phase::Cannot(Cannot::Rules(e)),
                    Ok((name, Ok(rules), true)) => {
                        d.fill(name, &rules);
                        Phase::Ready
                    }
                };
                // Debug builds, for checking the save path by eye: VIZAMBA_DEBUG_SAVE presses SAVE once the rules are read.
                #[cfg(debug_assertions)]
                if matches!(d.phase, Phase::Ready) && std::env::var_os("VIZAMBA_DEBUG_SAVE").is_some() {
                    self.tasks.push(Task::done(up(Msg::Save)));
                }
            }
            Msg::Save => self.smart_save(),
            Msg::Saved(turn, name, edited, result) => {
                // The window may have been closed, or another opened, while the server answered: the playlist was saved all
                // the same, so the lists follow; only the window is left alone then.
                let mine = turn == self.smart.turn;
                match result {
                    Err(f) => {
                        if mine {
                            if let Some(d) = self.smart.draft.as_mut() {
                                d.saving = false;
                            }
                        }
                        self.notify(failed(&f));
                    }
                    Ok((made, lists)) => {
                        if mine {
                            self.smart.draft = None;
                            if matches!(self.dialog, Some(Dialog::SmartRules)) {
                                self.dialog = None;
                            }
                        }
                        self.playlists = playlist::merged_playlists(lists, &self.local_lists(), &self.server_user);
                        if let Some(id) = made {
                            self.smart.ids.insert(id);
                        }
                        self.notify(if edited.is_some() { i18n::trf("Saved the rules of “{}”.", &[name]) } else { i18n::trf("Created “{}”.", &[name]) });
                        // The songs follow the rules the next time the server is asked: the open page asks again.
                        if let Some(id) = edited.filter(|id| self.playlist_page.as_ref().is_some_and(|p| &p.playlist.id == id)) {
                            self.tasks.push(Task::done(Message::OpenPlaylistPage(id)));
                        }
                        self.smart_probe();
                    }
                }
            }
            edit => {
                let Some(d) = self.smart.draft.as_mut() else { return };
                match edit {
                    Msg::Name(s) => d.name = s,
                    Msg::MatchAll(all) => d.match_all = all,
                    Msg::AddRule => {
                        if d.rows.len() < sp::MAX_CONDITIONS {
                            d.rows.push(Row::new());
                        }
                    }
                    Msg::RemoveRule(i) if i < d.rows.len() => {
                        d.rows.remove(i);
                    }
                    Msg::PickField(i, f) => {
                        if let Some(r) = d.rows.get_mut(i).filter(|r| r.field != f) {
                            // The operator and its values stay where the new field takes them as they are.
                            let keep = f.ops().contains(&r.op) && f.kind() == r.field.kind();
                            r.field = f;
                            if !keep {
                                *r = Row { field: f, op: f.default_op(), a: String::new(), b: String::new(), flag: true };
                            }
                        }
                    }
                    Msg::PickOp(i, op) => {
                        if let Some(r) = d.rows.get_mut(i).filter(|r| r.op != op) {
                            // A value of another shape (a number for a range, a date for days) does not carry over.
                            if op.shape(r.field.kind()) != r.op.shape(r.field.kind()) {
                                r.a.clear();
                                r.b.clear();
                            }
                            r.op = op;
                        }
                    }
                    Msg::A(i, s) => {
                        if let Some(r) = d.rows.get_mut(i) {
                            r.a = s;
                        }
                    }
                    Msg::B(i, s) => {
                        if let Some(r) = d.rows.get_mut(i) {
                            r.b = s;
                        }
                    }
                    Msg::Flag(i, f) => {
                        if let Some(r) = d.rows.get_mut(i) {
                            r.flag = f;
                        }
                    }
                    Msg::AddSort => {
                        if d.sort.len() < sp::MAX_SORTS {
                            // The first one not used yet.
                            let used: Vec<SortBy> = d.sort.iter().map(|k| k.by).collect();
                            let by = SortBy::all().into_iter().find(|b| !used.contains(b)).unwrap_or(SortBy::Random);
                            d.sort.push(SortKey { by, descending: false });
                        }
                    }
                    Msg::RemoveSort(i) if i < d.sort.len() => {
                        d.sort.remove(i);
                    }
                    Msg::PickSort(i, by) => {
                        if let Some(k) = d.sort.get_mut(i) {
                            k.by = by;
                        }
                    }
                    Msg::Reverse(i) => {
                        if let Some(k) = d.sort.get_mut(i) {
                            k.descending = !k.descending;
                        }
                    }
                    Msg::Limit(s) => d.limit = s,
                    _ => {}
                }
            }
        }
    }

    fn smart_save(&mut self) {
        let Some(client) = self.server.clone() else { return };
        let Some(d) = self.smart.draft.as_mut() else { return };
        if d.saving || !matches!(d.phase, Phase::Ready) {
            return;
        }
        d.tried = true;
        let Ok(rules) = d.rules() else { return };
        d.saving = true;
        let (id, name) = (d.id.clone(), d.name.trim().to_string());
        self.smart.turn += 1;
        let turn = self.smart.turn;
        self.spawn(async move {
            let done = async {
                // Only the playlist the person chose is written to: a new one, or the one whose rules were opened.
                let made = match &id {
                    Some(id) => sp::update(&client, id, &name, &rules).await.map(|()| None),
                    None => sp::create(&client, &name, &rules).await.map(Some),
                }
                .map_err(|e| sp::failure(&e))?;
                let lists = client.playlists().await.map_err(|e| Failure::Other(e.to_string()))?;
                Ok((made, lists))
            }
            .await;
            up(Msg::Saved(turn, name, id, done))
        });
    }

    // ---- the window ----

    /// A drop-down: `words` are the entries, `chosen` the one shown, `pick` what a choice sends.
    fn smart_pick<'a>(&self, words: Vec<String>, chosen: Option<usize>, width: f32, pick: impl Fn(usize) -> Message + 'a) -> Element<'a, Message> {
        let options: Vec<Opt> = words.into_iter().enumerate().map(|(i, w)| Opt(i, w)).collect();
        let selected = chosen.and_then(|i| options.get(i).cloned());
        iced::widget::pick_list(options, selected, move |o: Opt| pick(o.0))
            .text_size(ty::BODY)
            .width(Length::Fixed(width))
            .padding(pick_padding())
            .style(pick_style(self.accent))
            .menu_style(pick_menu_style(self.accent))
            .into()
    }

    fn smart_input<'a>(&self, hint: &str, value: &str, on_input: impl Fn(String) -> Message + 'a) -> iced::widget::TextInput<'a, Message> {
        text_input(hint, value).on_input(on_input).on_submit(up(Msg::Save)).padding(field_padding()).size(ty::BODY).line_height(field_line()).style(input_style(self.accent))
    }

    /// One rule: field, operator, value, and the way to take it out.
    fn smart_rule<'a>(&'a self, i: usize, r: &'a Row, wrong: bool) -> Element<'a, Message> {
        let field = self.smart_pick(
            SpField::ALL.iter().map(|f| i18n::tr(f.label()).to_string()).collect(),
            SpField::ALL.iter().position(|f| *f == r.field),
            smart_field_w(),
            move |n| up(Msg::PickField(i, SpField::ALL[n])),
        );
        let kind = r.field.kind();
        let ops = r.field.ops();
        let op = self.smart_pick(ops.iter().map(|o| i18n::tr(o.label(kind)).to_string()).collect(), ops.iter().position(|o| *o == r.op), size::SMART_OP_W, move |n| up(Msg::PickOp(i, ops[n])));
        let hint = |shape: Shape, second: bool| match (shape, second) {
            (Shape::Days, _) => i18n::tr("Days"),
            // (The two boxes of a range follow "is between", so the form of a date is all they have to say: more would be cut.)
            (Shape::Date | Shape::DateRange, _) => i18n::tr("YYYY-MM-DD"),
            (Shape::NumberRange, false) => i18n::tr("From"),
            (Shape::NumberRange, true) => i18n::tr("To"),
            (Shape::Number, _) => i18n::tr("A number"),
            _ => i18n::tr("Value"),
        };
        let shape = r.op.shape(kind);
        let value: Element<'a, Message> = match shape {
            Shape::Flag => self.smart_pick(vec![i18n::tr("Yes").to_string(), i18n::tr("No").to_string()], Some(if r.flag { 0 } else { 1 }), size::SMART_OP_W, move |n| up(Msg::Flag(i, n == 0))),
            Shape::NumberRange | Shape::DateRange => row![
                self.smart_input(hint(shape, false), &r.a, move |s| up(Msg::A(i, s))).width(Length::FillPortion(1)),
                self.smart_input(hint(shape, true), &r.b, move |s| up(Msg::B(i, s))).width(Length::FillPortion(1)),
            ]
            .spacing(space::XS)
            .width(Length::Fill)
            .into(),
            _ => self.smart_input(hint(shape, false), &r.a, move |s| up(Msg::A(i, s))).width(Length::Fill).into(),
        };
        // A rule that cannot be read says so beside its remove button, once SAVE was pressed: never by colour alone.
        let mark: Element<'a, Message> = if wrong {
            tip(icon(ph::WARNING, icon_size::S).color(pal().text_secondary), i18n::tr("This rule is not finished."))
        } else {
            Space::new().width(Length::Fixed(0.0)).into()
        };
        row![field, op, value, mark, self.item_action(ph::X, false, i18n::tr("Remove this rule"), Some(up(Msg::RemoveRule(i))))].spacing(space::XS).align_y(Alignment::Center).into()
    }

    fn smart_sort<'a>(&'a self, i: usize, k: &SortKey) -> Element<'a, Message> {
        let all = SortBy::all();
        let by = self.smart_pick(all.iter().map(|b| i18n::tr(b.label()).to_string()).collect(), all.iter().position(|b| *b == k.by), smart_field_w(), move |n| up(Msg::PickSort(i, SortBy::all()[n])));
        // Random has no direction; its place stays, so the remove buttons stand in one column.
        let way: Element<'a, Message> = if k.by == SortBy::Random {
            Space::new().width(Length::Fixed(0.0)).into()
        } else {
            tip(text_button(if k.descending { i18n::tr("HIGHEST FIRST") } else { i18n::tr("LOWEST FIRST") }, self.accent, false).on_press(up(Msg::Reverse(i))), i18n::tr("Reverse the order"))
        };
        row![by, way, Space::new().width(Length::Fill), self.item_action(ph::X, false, i18n::tr("Remove this sorting"), Some(up(Msg::RemoveSort(i))))].spacing(space::XS).align_y(Alignment::Center).into()
    }

    fn smart_section<'a>(&self, title: &str, add: &str, msg: Option<Message>) -> Element<'a, Message> {
        row![
            label(title),
            Space::new().width(Length::Fill),
            tip(icon_button(ph::PLUS, icon_size::S).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press_maybe(msg), add),
        ]
        .align_y(Alignment::Center)
        .into()
    }

    /// The editor's body and title.
    pub(super) fn smart_dialog(&self) -> (String, Option<String>, Element<'_, Message>) {
        let Some(d) = self.smart.draft.as_ref() else { return (i18n::tr("Smart playlist").to_string(), None, Space::new().into()) };
        let btn = |label: &str, on: bool, msg: Message| if on { primary_button(label.to_string(), self.accent).on_press(msg) } else { text_button(label.to_string(), self.accent, false).on_press(msg) };
        let way_out = |label: &str| quiet_button(label.to_string(), self.accent).on_press(Message::CloseDialog);
        let (title, named) = match &d.id {
            Some(_) if !d.name.is_empty() => (named_title(i18n::tr("Rules of “{}”"), &d.name, title_width), Some(d.name.clone())),
            Some(_) => (i18n::tr("Rules").to_string(), None),
            None => (i18n::tr("New smart playlist").to_string(), None),
        };
        let say = |words: String| -> Element<'_, Message> { text(words).size(ty::BODY).color(pal().text_secondary).into() };
        let body: Element<'_, Message> = match &d.phase {
            Phase::Reading => column![say(i18n::tr("Reading the rules…").to_string()), row![way_out(i18n::tr("CANCEL"))]].spacing(space::M).into(),
            Phase::Cannot(why) => {
                let words = match why {
                    Cannot::NotYours => i18n::tr("Only the person who made this playlist can change its rules.").to_string(),
                    Cannot::Rules(RulesError::Unsupported(Unsupported::NestedGroup | Unsupported::TooMany)) => {
                        i18n::tr("These rules have a group inside a group, or more than the editor shows. They are left as they are.").to_string()
                    }
                    Cannot::Rules(RulesError::Unsupported(Unsupported::Field(f) | Unsupported::Operator(f) | Unsupported::Value(f))) => {
                        i18n::trf("These rules use “{}”, which the editor does not have yet. They are left as they are.", std::slice::from_ref(f))
                    }
                    Cannot::Rules(RulesError::Invalid) => i18n::tr("The rules of this playlist could not be read. They are left as they are.").to_string(),
                    Cannot::Failed(f) => failed(f),
                };
                column![
                    row![icon(ph::WARNING, icon_size::M).color(pal().text_secondary), text(words).size(ty::BODY).width(Length::Fill)].spacing(space::XS),
                    row![btn(i18n::tr("CLOSE"), false, Message::CloseDialog)],
                ]
                .spacing(space::M)
                .into()
            }
            Phase::Ready => self.smart_form(d),
        };
        (title, named, body)
    }

    fn smart_form<'a>(&'a self, d: &'a Draft) -> Element<'a, Message> {
        let wrong = d.rules().err().unwrap_or_default();
        let bad_row = |i: usize| d.tried && wrong.iter().any(|(r, _)| *r == Some(i + 1));
        let mut rules = column![].spacing(space::XS);
        for (i, r) in d.rows.iter().enumerate() {
            rules = rules.push(self.smart_rule(i, r, bad_row(i)));
        }
        let mut sort = column![].spacing(space::XS);
        for (i, k) in d.sort.iter().enumerate() {
            sort = sort.push(self.smart_sort(i, k));
        }
        let name = self.smart_input(i18n::tr("Playlist name"), &d.name, |s| up(Msg::Name(s))).width(Length::Fill);
        let follow = column![
            label(i18n::tr("Songs must follow")),
            row![
                text_button(i18n::tr("ALL RULES"), self.accent, d.match_all).on_press(up(Msg::MatchAll(true))),
                text_button(i18n::tr("ANY RULE"), self.accent, !d.match_all).on_press(up(Msg::MatchAll(false))),
            ]
            .spacing(space::XS)
            .wrap()
            .vertical_spacing(space::XS),
        ]
        .spacing(space::XS);
        let form = column![
            name,
            follow,
            column![self.smart_section(i18n::tr("Rules"), i18n::tr("Add a rule"), (d.rows.len() < sp::MAX_CONDITIONS).then(|| up(Msg::AddRule))), rules].spacing(space::XS),
            column![self.smart_section(i18n::tr("Sorted by"), i18n::tr("Add a sorting"), (d.sort.len() < sp::MAX_SORTS).then(|| up(Msg::AddSort))), sort].spacing(space::XS),
            column![label(i18n::tr("Limit")), self.smart_input(i18n::tr("No limit"), &d.limit, |s| up(Msg::Limit(s))).width(Length::Fixed(smart_field_w()))].spacing(space::XS),
        ]
        .spacing(space::L)
        .padding(Padding { right: space::S, ..Padding::ZERO });

        // The sentence under the form: what the playlist will hold, in words, from the rules that can be read so far.
        let sentence = fit(&d.so_far().in_words(&Spoken), 3.0 * size::SMART_SENTENCE_W, ty::CAPTION);
        let mut foot = column![hairline_h(), text(sentence).size(ty::CAPTION).color(pal().text_secondary).width(Length::Fill)].spacing(space::S);
        if d.tried && !wrong.is_empty() {
            let (at, p) = wrong[0];
            let words = match at {
                Some(n) => i18n::trf("Rule {}: {}", &[n.to_string(), i18n::tr(said(p)).to_string()]),
                None => i18n::tr(said(p)).to_string(),
            };
            foot = foot.push(row![icon(ph::WARNING, icon_size::S).color(pal().text_secondary), text(words).size(ty::CAPTION).color(pal().text_secondary).width(Length::Fill)].spacing(space::XS));
        }
        let words = if d.saving { i18n::tr("SAVING…") } else { i18n::tr("SAVE") };
        let save = holding_button(words, [i18n::tr("SAVE").to_string(), i18n::tr("SAVING…").to_string()], self.accent, true).on_press_maybe((!d.saving).then(|| up(Msg::Save)));
        foot = foot.push(row![save, quiet_button(i18n::tr("CANCEL"), self.accent).on_press(Message::CloseDialog)].spacing(space::XS));
        column![container(themed_scroll(form, self.accent)).max_height(size::SMART_BODY_H), foot].spacing(space::M).into()
    }
}
