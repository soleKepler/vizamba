//! Smart playlists (Navidrome only): the rules a playlist fills itself by.
//!
//! Navidrome keeps a smart playlist's rules as JSON on the playlist (the same shape as a `.nsp` file) and fills the
//! playlist itself whenever it is read. Subsonic has no call for the rules, so they travel through Navidrome's own
//! API (`/api/playlist`, logged in with the same user and password as everything else; see
//! [`crate::subsonic::Client::native_login`]).
//!
//! This module is the part that has no screen: the rules as a value ([`Rules`]), reading and writing their JSON,
//! checking what a person typed, saying the rules in plain words, finding out whether the server is a Navidrome, and
//! the calls that list, read, create and change smart playlists.
//!
//! What the editor knows is a fixed list of fields and operators ([`Field`], [`Op`]). Rules that use more than that
//! (a group inside a group, a field of a custom tag, "in another playlist") are **not** squeezed into it: reading them
//! gives [`RulesError::Unsupported`], so a playlist is never changed to something its owner did not write.

use std::collections::HashSet;

use serde_json::{json, Map, Value};

use crate::subsonic::{self, Client, ServerInfo};

/// The most songs a smart playlist may be limited to by the editor.
pub const MAX_LIMIT: u32 = 100_000;
/// The most things the songs are sorted by (a person can read this many).
pub const MAX_SORTS: usize = 3;
/// The most rules the editor holds (a form with more is not a form).
pub const MAX_CONDITIONS: usize = 24;
/// The longest a text in a rule may be.
pub const MAX_TEXT: usize = 200;

// ---- the server ----

/// Whether the server is a Navidrome, which is the only one that holds smart playlists. Everything about smart
/// playlists is hidden from any other server. (Navidrome says `"type": "navidrome"` and `openSubsonic: true`.)
pub fn is_navidrome(info: &ServerInfo) -> bool {
    info.server_type.as_deref().is_some_and(|t| t.trim().eq_ignore_ascii_case("navidrome"))
}

// ---- fields and operators ----

/// What a field holds, which decides the operators it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Number,
    Date,
    Flag,
}

/// A field of a song a rule can be about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Title,
    Album,
    Artist,
    AlbumArtist,
    Genre,
    Comment,
    FilePath,
    FileType,
    Codec,
    Year,
    TrackNumber,
    DiscNumber,
    Rating,
    PlayCount,
    Duration,
    Bitrate,
    Bpm,
    DateAdded,
    DateModified,
    LastPlayed,
    DateLoved,
    Loved,
    Compilation,
    HasCoverArt,
}

impl Field {
    /// Every field, in the order the editor lists them: what people filter by most first.
    pub const ALL: [Field; 24] = [
        Field::Genre,
        Field::Artist,
        Field::Album,
        Field::Title,
        Field::Year,
        Field::Rating,
        Field::PlayCount,
        Field::LastPlayed,
        Field::DateAdded,
        Field::Loved,
        Field::AlbumArtist,
        Field::Duration,
        Field::Bpm,
        Field::Bitrate,
        Field::TrackNumber,
        Field::DiscNumber,
        Field::DateModified,
        Field::DateLoved,
        Field::Comment,
        Field::Compilation,
        Field::HasCoverArt,
        Field::FileType,
        Field::Codec,
        Field::FilePath,
    ];

    /// The name Navidrome knows it by (it reads names in any case).
    pub fn key(self) -> &'static str {
        match self {
            Field::Title => "title",
            Field::Album => "album",
            Field::Artist => "artist",
            Field::AlbumArtist => "albumartist",
            Field::Genre => "genre",
            Field::Comment => "comment",
            Field::FilePath => "filepath",
            Field::FileType => "filetype",
            Field::Codec => "codec",
            Field::Year => "year",
            Field::TrackNumber => "tracknumber",
            Field::DiscNumber => "discnumber",
            Field::Rating => "rating",
            Field::PlayCount => "playcount",
            Field::Duration => "duration",
            Field::Bitrate => "bitrate",
            Field::Bpm => "bpm",
            Field::DateAdded => "dateadded",
            Field::DateModified => "datemodified",
            Field::LastPlayed => "lastplayed",
            Field::DateLoved => "dateloved",
            Field::Loved => "loved",
            Field::Compilation => "compilation",
            Field::HasCoverArt => "hascoverart",
        }
    }

    /// The field a Navidrome name stands for (any case).
    pub fn from_key(key: &str) -> Option<Field> {
        let key = key.to_ascii_lowercase();
        Field::ALL.into_iter().find(|f| f.key() == key)
    }

    /// The words for it, in English (the program translates them).
    pub fn label(self) -> &'static str {
        match self {
            Field::Title => "Title",
            Field::Album => "Album",
            Field::Artist => "Artist",
            Field::AlbumArtist => "Album artist",
            Field::Genre => "Genre",
            Field::Comment => "Comment",
            Field::FilePath => "File path",
            Field::FileType => "File type",
            Field::Codec => "Codec",
            Field::Year => "Year",
            Field::TrackNumber => "Track number",
            Field::DiscNumber => "Disc number",
            Field::Rating => "Rating",
            Field::PlayCount => "Play count",
            Field::Duration => "Length (seconds)",
            Field::Bitrate => "Bitrate (kbps)",
            Field::Bpm => "Beats per minute",
            Field::DateAdded => "Date added",
            Field::DateModified => "Date changed",
            Field::LastPlayed => "Last played",
            Field::DateLoved => "Date favourited",
            Field::Loved => "Favourite",
            Field::Compilation => "Compilation",
            Field::HasCoverArt => "Has a cover",
        }
    }

    pub fn kind(self) -> Kind {
        match self {
            Field::Title | Field::Album | Field::Artist | Field::AlbumArtist | Field::Genre | Field::Comment | Field::FilePath | Field::FileType | Field::Codec => Kind::Text,
            Field::Year | Field::TrackNumber | Field::DiscNumber | Field::Rating | Field::PlayCount | Field::Duration | Field::Bitrate | Field::Bpm => Kind::Number,
            Field::DateAdded | Field::DateModified | Field::LastPlayed | Field::DateLoved => Kind::Date,
            Field::Loved | Field::Compilation | Field::HasCoverArt => Kind::Flag,
        }
    }

    /// The operators that make sense for it, the one people mean most often first.
    pub fn ops(self) -> &'static [Op] {
        match self.kind() {
            Kind::Text => &[Op::Contains, Op::Is, Op::IsNot, Op::NotContains, Op::StartsWith, Op::EndsWith],
            Kind::Number => &[Op::Is, Op::IsNot, Op::Gt, Op::Lt, Op::InTheRange],
            Kind::Date => &[Op::InTheLast, Op::NotInTheLast, Op::After, Op::Before, Op::InTheRange],
            Kind::Flag => &[Op::Is],
        }
    }

    /// The operator a row starts with when this field is chosen.
    pub fn default_op(self) -> Op {
        self.ops()[0]
    }
}

/// What a rule says about a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Op {
    Is,
    IsNot,
    Contains,
    NotContains,
    StartsWith,
    EndsWith,
    Gt,
    Lt,
    InTheRange,
    Before,
    After,
    InTheLast,
    NotInTheLast,
}

impl Op {
    pub const ALL: [Op; 13] = [
        Op::Is,
        Op::IsNot,
        Op::Contains,
        Op::NotContains,
        Op::StartsWith,
        Op::EndsWith,
        Op::Gt,
        Op::Lt,
        Op::InTheRange,
        Op::Before,
        Op::After,
        Op::InTheLast,
        Op::NotInTheLast,
    ];

    /// The name in Navidrome's JSON.
    pub fn key(self) -> &'static str {
        match self {
            Op::Is => "is",
            Op::IsNot => "isNot",
            Op::Contains => "contains",
            Op::NotContains => "notContains",
            Op::StartsWith => "startsWith",
            Op::EndsWith => "endsWith",
            Op::Gt => "gt",
            Op::Lt => "lt",
            Op::InTheRange => "inTheRange",
            Op::Before => "before",
            Op::After => "after",
            Op::InTheLast => "inTheLast",
            Op::NotInTheLast => "notInTheLast",
        }
    }

    pub fn from_key(key: &str) -> Option<Op> {
        Op::ALL.into_iter().find(|o| o.key() == key)
    }

    /// The words for it on a field of this kind, in English. (The same operator reads differently on a number and on a
    /// date: "is after" a date, "is more than" a number.)
    pub fn label(self, kind: Kind) -> &'static str {
        match (self, kind) {
            (Op::Is, Kind::Flag) => "is",
            (Op::Is, _) => "is",
            (Op::IsNot, _) => "is not",
            (Op::Contains, _) => "contains",
            (Op::NotContains, _) => "does not contain",
            (Op::StartsWith, _) => "starts with",
            (Op::EndsWith, _) => "ends with",
            (Op::Gt, _) => "is more than",
            (Op::Lt, _) => "is less than",
            (Op::InTheRange, _) => "is between",
            (Op::Before, _) => "is before",
            (Op::After, _) => "is after",
            (Op::InTheLast, _) => "was in the last",
            (Op::NotInTheLast, _) => "was not in the last",
        }
    }

    /// How many boxes of typing the operator needs, and of what.
    pub fn shape(self, kind: Kind) -> Shape {
        match (self, kind) {
            (_, Kind::Flag) => Shape::Flag,
            (Op::InTheRange, Kind::Date) => Shape::DateRange,
            (Op::InTheRange, _) => Shape::NumberRange,
            (Op::InTheLast | Op::NotInTheLast, _) => Shape::Days,
            (Op::Before | Op::After, _) => Shape::Date,
            (Op::Gt | Op::Lt, _) => Shape::Number,
            (_, Kind::Number) => Shape::Number,
            (_, Kind::Date) => Shape::Date,
            _ => Shape::Text,
        }
    }
}

/// What an operator is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Text,
    Number,
    NumberRange,
    Date,
    DateRange,
    /// A number of days.
    Days,
    /// Yes or no.
    Flag,
}

impl Shape {
    /// How many boxes it is typed into (a range has two).
    pub fn boxes(self) -> usize {
        match self {
            Shape::NumberRange | Shape::DateRange => 2,
            Shape::Flag => 0,
            _ => 1,
        }
    }
}

// ---- rules ----

/// What a rule compares a field with.
#[derive(Debug, Clone, PartialEq)]
pub enum Operand {
    Text(String),
    Number(f64),
    NumberRange(f64, f64),
    /// `YYYY-MM-DD`.
    Date(String),
    DateRange(String, String),
    Days(u32),
    Flag(bool),
}

/// One rule: this field, this way, this value.
#[derive(Debug, Clone, PartialEq)]
pub struct Condition {
    pub field: Field,
    pub op: Op,
    pub value: Operand,
}

/// What the songs are put in order by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Random,
    Field(Field),
}

impl SortBy {
    /// What the editor offers: random, then every field that has an order (a yes-or-no field has not).
    pub fn all() -> Vec<SortBy> {
        std::iter::once(SortBy::Random).chain(Field::ALL.into_iter().filter(|f| f.kind() != Kind::Flag).map(SortBy::Field)).collect()
    }

    pub fn key(self) -> &'static str {
        match self {
            SortBy::Random => "random",
            SortBy::Field(f) => f.key(),
        }
    }

    pub fn from_key(key: &str) -> Option<SortBy> {
        if key.eq_ignore_ascii_case("random") {
            return Some(SortBy::Random);
        }
        Field::from_key(key).filter(|f| f.kind() != Kind::Flag).map(SortBy::Field)
    }

    pub fn label(self) -> &'static str {
        match self {
            SortBy::Random => "Random",
            SortBy::Field(f) => f.label(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortKey {
    pub by: SortBy,
    pub descending: bool,
}

/// What Navidrome's rules hold that the editor has no box for. It is kept and written back as it was, so editing the
/// rules of a playlist that has them (a refresh delay, say) does not lose them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Kept {
    pub limit_percent: Option<u64>,
    pub offset: Option<u64>,
    pub refresh_delay: Option<String>,
}

/// The rules of a smart playlist.
#[derive(Debug, Clone, PartialEq)]
pub struct Rules {
    /// Every rule must hold (`all`), or any one of them (`any`).
    pub match_all: bool,
    pub conditions: Vec<Condition>,
    pub sort: Vec<SortKey>,
    pub limit: Option<u32>,
    pub kept: Kept,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { match_all: true, conditions: Vec::new(), sort: Vec::new(), limit: None, kept: Kept::default() }
    }
}

/// Why rules could not be read into the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulesError {
    /// Not rules at all: the wrong shape, no group, or both `all` and `any`.
    Invalid,
    /// Rules the editor would have to change to show them: it says so instead of doing it.
    Unsupported(Unsupported),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unsupported {
    /// A group inside the group.
    NestedGroup,
    /// More rules or sort keys than the editor holds (saving would lose some).
    TooMany,
    /// A field the editor has no box for (a custom tag, a role): its name.
    Field(String),
    /// An operator it has none for ("in another playlist", "is missing"): its name.
    Operator(String),
    /// A value of another kind than the field takes.
    Value(String),
}

fn invalid<T>() -> Result<T, RulesError> {
    Err(RulesError::Invalid)
}

// ---- values as typed ----

/// A date as people type it: `YYYY-MM-DD`, a real day.
pub fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let part = |r: std::ops::Range<usize>| s.get(r).filter(|p| p.bytes().all(|c| c.is_ascii_digit())).and_then(|p| p.parse::<u32>().ok());
    let (Some(y), Some(m), Some(d)) = (part(0..4), part(5..7), part(8..10)) else { return false };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    y >= 1 && (1..=days).contains(&d)
}

/// What is wrong with a box, so the editor can say so beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// A name is needed.
    NoName,
    /// At least one rule is needed (a playlist of everything is not smart).
    NoRules,
    TooManyRules,
    /// A text is empty.
    Empty,
    TooLong,
    /// Not a number.
    NotANumber,
    /// The first of two numbers or dates is after the second.
    RangeBackwards,
    /// Not a date as `YYYY-MM-DD`.
    NotADate,
    /// Not a whole number of days, one or more.
    NotDays,
    /// The limit is not a whole number from one up to [`MAX_LIMIT`].
    BadLimit,
}

fn parse_number(s: &str) -> Result<f64, Problem> {
    let s = s.trim();
    if s.is_empty() {
        return Err(Problem::Empty);
    }
    // A decimal comma is what some keyboards have.
    s.replace(',', ".").parse::<f64>().ok().filter(|n| n.is_finite()).ok_or(Problem::NotANumber)
}

fn parse_date(s: &str) -> Result<String, Problem> {
    let s = s.trim();
    if s.is_empty() {
        return Err(Problem::Empty);
    }
    if valid_date(s) {
        Ok(s.to_string())
    } else {
        Err(Problem::NotADate)
    }
}

impl Condition {
    /// A rule from what was typed into its boxes (`a`, and `b` for the end of a range, `flag` for a yes-or-no field).
    pub fn from_inputs(field: Field, op: Op, a: &str, b: &str, flag: bool) -> Result<Condition, Problem> {
        if !field.ops().contains(&op) {
            return Err(Problem::Empty);
        }
        let value = match op.shape(field.kind()) {
            Shape::Text => {
                let t = a.trim();
                if t.is_empty() {
                    return Err(Problem::Empty);
                }
                if t.chars().count() > MAX_TEXT {
                    return Err(Problem::TooLong);
                }
                Operand::Text(t.to_string())
            }
            Shape::Number => Operand::Number(parse_number(a)?),
            Shape::NumberRange => {
                let (x, y) = (parse_number(a)?, parse_number(b)?);
                if x > y {
                    return Err(Problem::RangeBackwards);
                }
                Operand::NumberRange(x, y)
            }
            Shape::Date => Operand::Date(parse_date(a)?),
            Shape::DateRange => {
                let (x, y) = (parse_date(a)?, parse_date(b)?);
                // `YYYY-MM-DD` sorts as the dates do.
                if x > y {
                    return Err(Problem::RangeBackwards);
                }
                Operand::DateRange(x, y)
            }
            Shape::Days => {
                let t = a.trim();
                if t.is_empty() {
                    return Err(Problem::Empty);
                }
                Operand::Days(t.parse::<u32>().ok().filter(|d| *d >= 1).ok_or(Problem::NotDays)?)
            }
            Shape::Flag => Operand::Flag(flag),
        };
        Ok(Condition { field, op, value })
    }

    /// The text of its boxes, to fill the editor with (the two boxes, then the yes or no).
    pub fn inputs(&self) -> (String, String, bool) {
        match &self.value {
            Operand::Text(t) => (t.clone(), String::new(), true),
            Operand::Number(n) => (number_text(*n), String::new(), true),
            Operand::NumberRange(x, y) => (number_text(*x), number_text(*y), true),
            Operand::Date(d) => (d.clone(), String::new(), true),
            Operand::DateRange(x, y) => (x.clone(), y.clone(), true),
            Operand::Days(d) => (d.to_string(), String::new(), true),
            Operand::Flag(f) => (String::new(), String::new(), *f),
        }
    }
}

/// A number as it is read and written: no `.0` on a whole one.
pub fn number_text(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

fn number_json(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        json!(n as i64)
    } else {
        json!(n)
    }
}

/// The limit from its box: empty is none.
pub fn limit_from_input(s: &str) -> Result<Option<u32>, Problem> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    s.parse::<u32>().ok().filter(|n| (1..=MAX_LIMIT).contains(n)).map(Some).ok_or(Problem::BadLimit)
}

// ---- JSON ----

impl Condition {
    fn to_json(&self) -> Value {
        let value = match &self.value {
            Operand::Text(t) => json!(t),
            Operand::Number(n) => number_json(*n),
            Operand::NumberRange(x, y) => json!([number_json(*x), number_json(*y)]),
            Operand::Date(d) => json!(d),
            Operand::DateRange(x, y) => json!([x, y]),
            Operand::Days(d) => json!(d),
            Operand::Flag(f) => json!(f),
        };
        json!({ self.op.key(): { self.field.key(): value } })
    }

    fn from_json(v: &Value) -> Result<Condition, RulesError> {
        let Some(outer) = v.as_object().filter(|o| o.len() == 1) else { return invalid() };
        let (op_name, body) = outer.iter().next().expect("one entry");
        if op_name == "all" || op_name == "any" {
            return Err(RulesError::Unsupported(Unsupported::NestedGroup));
        }
        let Some(op) = Op::from_key(op_name) else { return Err(RulesError::Unsupported(Unsupported::Operator(op_name.clone()))) };
        let Some(inner) = body.as_object().filter(|o| o.len() == 1) else { return invalid() };
        let (field_name, raw) = inner.iter().next().expect("one entry");
        let Some(field) = Field::from_key(field_name) else { return Err(RulesError::Unsupported(Unsupported::Field(field_name.clone()))) };
        if !field.ops().contains(&op) {
            return Err(RulesError::Unsupported(Unsupported::Operator(op_name.clone())));
        }
        let bad = || RulesError::Unsupported(Unsupported::Value(field_name.clone()));
        let text = |v: &Value| v.as_str().map(str::to_owned);
        let num = |v: &Value| v.as_f64().filter(|n| n.is_finite());
        let value = match op.shape(field.kind()) {
            Shape::Text => Operand::Text(text(raw).ok_or_else(bad)?),
            Shape::Number => Operand::Number(num(raw).ok_or_else(bad)?),
            Shape::NumberRange => match raw.as_array().map(Vec::as_slice) {
                Some([x, y]) => Operand::NumberRange(num(x).ok_or_else(bad)?, num(y).ok_or_else(bad)?),
                _ => return Err(bad()),
            },
            Shape::Date => Operand::Date(text(raw).filter(|d| valid_date(d)).ok_or_else(bad)?),
            Shape::DateRange => match raw.as_array().map(Vec::as_slice) {
                Some([x, y]) => Operand::DateRange(text(x).filter(|d| valid_date(d)).ok_or_else(bad)?, text(y).filter(|d| valid_date(d)).ok_or_else(bad)?),
                _ => return Err(bad()),
            },
            Shape::Days => Operand::Days(raw.as_u64().filter(|d| (1..=u32::MAX as u64).contains(d)).ok_or_else(bad)? as u32),
            Shape::Flag => Operand::Flag(raw.as_bool().ok_or_else(bad)?),
        };
        Ok(Condition { field, op, value })
    }
}

impl Rules {
    /// The rules as Navidrome's JSON: `all` or `any`, then `sort`, `limit` and whatever was kept.
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        o.insert(if self.match_all { "all" } else { "any" }.into(), Value::Array(self.conditions.iter().map(Condition::to_json).collect()));
        if !self.sort.is_empty() {
            // A minus before a name turns that one round; the separate `order` is left out, so it cannot turn them all.
            let sort: Vec<String> = self.sort.iter().map(|k| format!("{}{}", if k.descending { "-" } else { "" }, k.by.key())).collect();
            o.insert("sort".into(), json!(sort.join(",")));
        }
        if let Some(n) = self.limit {
            o.insert("limit".into(), json!(n));
        }
        if let Some(p) = self.kept.limit_percent {
            o.insert("limitPercent".into(), json!(p));
        }
        if let Some(p) = self.kept.offset {
            o.insert("offset".into(), json!(p));
        }
        if let Some(p) = &self.kept.refresh_delay {
            o.insert("refreshDelay".into(), json!(p));
        }
        Value::Object(o)
    }

    /// Read Navidrome's rules JSON.
    pub fn from_json(v: &Value) -> Result<Rules, RulesError> {
        let Some(o) = v.as_object() else { return invalid() };
        let (all, any) = (o.get("all").filter(|v| !v.is_null()), o.get("any").filter(|v| !v.is_null()));
        let (match_all, list) = match (all, any) {
            (Some(l), None) => (true, l),
            (None, Some(l)) => (false, l),
            _ => return invalid(),
        };
        let Some(list) = list.as_array() else { return invalid() };
        let conditions = list.iter().map(Condition::from_json).collect::<Result<Vec<_>, _>>()?;
        // The separate `order` turns every sort key round ("desc"), so it is folded into them.
        let flip = o.get("order").and_then(Value::as_str).is_some_and(|s| s.trim().eq_ignore_ascii_case("desc"));
        let mut sort = Vec::new();
        if let Some(s) = o.get("sort").and_then(Value::as_str) {
            for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                let (minus, name) = match part.strip_prefix('-') {
                    Some(rest) => (true, rest),
                    None => (false, part.strip_prefix('+').unwrap_or(part)),
                };
                let Some(by) = SortBy::from_key(name) else { return Err(RulesError::Unsupported(Unsupported::Field(name.to_string()))) };
                sort.push(SortKey { by, descending: minus != flip });
            }
        }
        // More than the editor shows would be lost by saving.
        if sort.len() > MAX_SORTS || conditions.len() > MAX_CONDITIONS {
            return Err(RulesError::Unsupported(Unsupported::TooMany));
        }
        let whole = |key: &str| o.get(key).and_then(Value::as_u64).filter(|n| *n > 0);
        let limit = whole("limit").map(|n| n.min(u32::MAX as u64) as u32);
        let kept = Kept {
            limit_percent: whole("limitPercent"),
            offset: whole("offset"),
            refresh_delay: o.get("refreshDelay").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned),
        };
        Ok(Rules { match_all, conditions, sort, limit, kept })
    }

    /// What is missing for the rules to be saved.
    pub fn problems(&self) -> Vec<Problem> {
        let mut p = Vec::new();
        if self.conditions.is_empty() {
            p.push(Problem::NoRules);
        }
        if self.conditions.len() > MAX_CONDITIONS {
            p.push(Problem::TooManyRules);
        }
        if self.limit.is_some_and(|n| !(1..=MAX_LIMIT).contains(&n)) {
            p.push(Problem::BadLimit);
        }
        p
    }
}

// ---- in words ----

/// The words of a sentence, in whatever language the program speaks. The English text is the key; `{}` is where a
/// part goes. The program gives its own translation; [`English`] gives them as they are.
pub trait Words {
    fn say(&self, english: &'static str, parts: &[String]) -> String;
}

/// The words as written here.
pub struct English;

impl Words for English {
    fn say(&self, english: &'static str, parts: &[String]) -> String {
        let mut out = String::new();
        let mut parts = parts.iter();
        let mut rest = english;
        while let Some(i) = rest.find("{}") {
            out.push_str(&rest[..i]);
            out.push_str(parts.next().map_or("", String::as_str));
            rest = &rest[i + 2..];
        }
        out.push_str(rest);
        out
    }
}

impl Condition {
    /// "Year is after 1990": one rule in plain words.
    pub fn in_words(&self, w: &dyn Words) -> String {
        let field = w.say(self.field.label(), &[]);
        let shown = |t: &str| format!("“{t}”");
        // Whole sentences, so a language can put the parts where it needs them.
        match (&self.value, self.op) {
            (Operand::Flag(true), _) => w.say("{} is yes", &[field]),
            (Operand::Flag(false), _) => w.say("{} is no", &[field]),
            (Operand::Text(t), op) => w.say(
                match op {
                    Op::Is => "{} is {}",
                    Op::IsNot => "{} is not {}",
                    Op::NotContains => "{} does not contain {}",
                    Op::StartsWith => "{} starts with {}",
                    Op::EndsWith => "{} ends with {}",
                    _ => "{} contains {}",
                },
                &[field, shown(t)],
            ),
            (Operand::Number(n), op) => w.say(
                match op {
                    Op::IsNot => "{} is not {}",
                    Op::Gt => "{} is more than {}",
                    Op::Lt => "{} is less than {}",
                    _ => "{} is {}",
                },
                &[field, number_text(*n)],
            ),
            (Operand::NumberRange(x, y), _) => w.say("{} is between {} and {}", &[field, number_text(*x), number_text(*y)]),
            (Operand::Date(d), op) => w.say(if op == Op::Before { "{} is before {}" } else { "{} is after {}" }, &[field, d.clone()]),
            (Operand::DateRange(x, y), _) => w.say("{} is between {} and {}", &[field, x.clone(), y.clone()]),
            (Operand::Days(d), op) => w.say(if op == Op::NotInTheLast { "{} was not in the last {} days" } else { "{} was in the last {} days" }, &[field, d.to_string()]),
        }
    }
}

impl Rules {
    /// The whole playlist in plain words: "Songs where Year is after 1990 and Genre contains “jazz”. Newest first…".
    /// Empty rules say so.
    pub fn in_words(&self, w: &dyn Words) -> String {
        if self.conditions.is_empty() {
            return w.say("Add a rule to say which songs belong.", &[]);
        }
        let joiner = w.say(if self.match_all { " and " } else { " or " }, &[]);
        let list = self.conditions.iter().map(|c| c.in_words(w)).collect::<Vec<_>>().join(&joiner);
        let mut out = w.say("Songs where {}.", &[list]);
        if !self.sort.is_empty() {
            let keys: Vec<String> = self
                .sort
                .iter()
                .map(|k| match (k.by, k.descending) {
                    (SortBy::Random, _) => w.say("random order", &[]),
                    (by, false) => w.say("{}, lowest first", &[w.say(by.label(), &[])]),
                    (by, true) => w.say("{}, highest first", &[w.say(by.label(), &[])]),
                })
                .collect();
            out.push(' ');
            out.push_str(&w.say("Sorted by {}.", &[keys.join(", ")]));
        }
        if let Some(n) = self.limit {
            out.push(' ');
            out.push_str(&w.say("At most {} songs.", &[n.to_string()]));
        }
        out
    }
}

// ---- the calls ----

/// A smart playlist as the server holds it.
#[derive(Debug, Clone, PartialEq)]
pub struct Smart {
    pub id: String,
    pub name: String,
    /// The user it belongs to (its id on the server).
    pub owner_id: String,
    pub public: bool,
    pub comment: String,
    /// The rules, or why the editor cannot show them.
    pub rules: Result<Rules, RulesError>,
}

/// Why a call failed, for a notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Not a Navidrome, or an old one without the call.
    Unsupported,
    /// Not allowed: someone else's playlist, or the login was refused.
    Denied,
    /// The playlist is not there any more.
    Gone,
    /// The server did not accept the rules (HTTP 400 or 422).
    Refused,
    /// The address is plain http: the password would travel unprotected, so nothing was sent.
    NeedsHttps,
    Other(String),
}

pub fn failure(e: &subsonic::Error) -> Failure {
    match e {
        subsonic::Error::Http(h) => match h.status().map(|s| s.as_u16()) {
            Some(401 | 403) => Failure::Denied,
            Some(404) => Failure::Gone,
            Some(400 | 409 | 422) => Failure::Refused,
            Some(405 | 501) => Failure::Unsupported,
            _ => Failure::Other(e.to_string()),
        },
        subsonic::Error::BadAddress(_) => Failure::NeedsHttps,
        subsonic::Error::BadResponse(m) if m.contains("login was refused") => Failure::Denied,
        _ => Failure::Other(e.to_string()),
    }
}

/// A playlist of the native API: smart when it has rules.
fn read_playlist(v: &Value) -> Option<(Smart, bool)> {
    let id = v.get("id")?.as_str()?.to_string();
    let rules = v.get("rules").filter(|r| !r.is_null());
    let smart = rules.is_some_and(|r| r.as_object().is_some_and(|o| !o.is_empty()));
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    Some((
        Smart {
            id,
            name: text("name"),
            owner_id: text("ownerId"),
            public: v.get("public").and_then(Value::as_bool).unwrap_or(false),
            comment: text("comment"),
            rules: match rules {
                Some(r) => Rules::from_json(r),
                None => Err(RulesError::Invalid),
            },
        },
        smart,
    ))
}

const PAGE: usize = 100;
/// The most playlists looked through (a server with more than this has the rest read as not smart).
const MAX_PLAYLISTS: usize = 2_000;

/// The ids of this server's smart playlists, all users', as far as the login may see them.
pub async fn smart_ids(client: &Client) -> Result<HashSet<String>, subsonic::Error> {
    let session = client.native_login().await?;
    let mut ids = HashSet::new();
    let mut start = 0;
    loop {
        let query = [("_start", start.to_string()), ("_end", (start + PAGE).to_string()), ("_sort", "name".to_string()), ("_order", "ASC".to_string())];
        let page = client.native_call(&session, reqwest::Method::GET, "playlist", &query, None).await?;
        let list = page.as_ref().and_then(Value::as_array).cloned().unwrap_or_default();
        ids.extend(list.iter().filter_map(read_playlist).filter(|(_, smart)| *smart).map(|(p, _)| p.id));
        start += PAGE;
        if list.len() < PAGE || start >= MAX_PLAYLISTS {
            return Ok(ids);
        }
    }
}

/// One playlist read through the native API, with its rules, and who the login is (the one who may change it).
pub async fn read(client: &Client, id: &str) -> Result<(Smart, bool), subsonic::Error> {
    let session = client.native_login().await?;
    let answer = client.native_call(&session, reqwest::Method::GET, &format!("playlist/{}", encode(id)), &[], None).await?;
    let (smart, is_smart) = answer.as_ref().and_then(read_playlist).ok_or_else(|| subsonic::Error::BadResponse("the playlist could not be read".into()))?;
    let mine = !session.user_id.is_empty() && smart.owner_id == session.user_id;
    Ok((Smart { rules: if is_smart { smart.rules } else { Err(RulesError::Invalid) }, ..smart }, mine && is_smart))
}

/// Make a smart playlist. Returns its id. It is private, like every playlist Vizamba makes.
pub async fn create(client: &Client, name: &str, rules: &Rules) -> Result<String, subsonic::Error> {
    let session = client.native_login().await?;
    let body = json!({ "name": name, "comment": "", "public": false, "rules": rules.to_json() });
    let answer = client.native_call(&session, reqwest::Method::POST, "playlist", &[], Some(&body)).await?;
    answer.as_ref().and_then(|a| a.get("id")).and_then(Value::as_str).map(str::to_owned).ok_or_else(|| subsonic::Error::BadResponse("the server did not say which playlist it made".into()))
}

/// Change the name and rules of the playlist `id`, and nothing else of it. Only the playlist the person chose is
/// sent to, and only when it is theirs (`read` says so); the server checks again.
pub async fn update(client: &Client, id: &str, name: &str, rules: &Rules) -> Result<(), subsonic::Error> {
    let session = client.native_login().await?;
    let body = json!({ "name": name, "rules": rules.to_json() });
    client.native_call(&session, reqwest::Method::PUT, &format!("playlist/{}", encode(id)), &[], Some(&body)).await.map(|_| ())
}

/// An id as a path segment (ids are plain, but never trust that for a path).
fn encode(id: &str) -> String {
    url::form_urlencoded::byte_serialize(id.as_bytes()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(kind: Option<&str>, open: bool) -> ServerInfo {
        ServerInfo { api_version: "1.16.1".into(), server_type: kind.map(str::to_owned), server_version: None, open_subsonic: open }
    }

    #[test]
    fn only_a_navidrome_is_one() {
        assert!(is_navidrome(&info(Some("navidrome"), true)));
        assert!(is_navidrome(&info(Some(" Navidrome "), true)));
        assert!(!is_navidrome(&info(Some("gonic"), true)));
        assert!(!is_navidrome(&info(None, true)));
        assert!(!is_navidrome(&info(Some("airsonic"), false)));
    }

    #[test]
    fn every_field_has_operators_and_a_name_that_reads_back() {
        for f in Field::ALL {
            assert_eq!(Field::from_key(f.key()), Some(f));
            assert_eq!(Field::from_key(&f.key().to_uppercase()), Some(f));
            assert!(!f.ops().is_empty());
            assert!(f.ops().contains(&f.default_op()));
            for op in f.ops() {
                assert_eq!(Op::from_key(op.key()), Some(*op));
            }
        }
        assert_eq!(Field::ALL.len(), Field::ALL.iter().map(|f| f.key()).collect::<HashSet<_>>().len());
        assert!(Field::from_key("mood").is_none());
    }

    #[test]
    fn a_rule_from_the_docs_is_read_and_written_back_the_same() {
        let docs = json!({"all": [{"inTheLast": {"lastplayed": 30}}], "sort": "lastplayed", "order": "desc", "limit": 100});
        let rules = Rules::from_json(&docs).unwrap();
        assert!(rules.match_all);
        assert_eq!(rules.limit, Some(100));
        // "order": "desc" turns the one sort key, so it is written as a minus.
        assert_eq!(rules.sort, vec![SortKey { by: SortBy::Field(Field::LastPlayed), descending: true }]);
        let back = rules.to_json();
        assert_eq!(back, json!({"all": [{"inTheLast": {"lastplayed": 30}}], "sort": "-lastplayed", "limit": 100}));
        assert_eq!(Rules::from_json(&back).unwrap(), rules);
    }

    #[test]
    fn every_kind_of_value_survives_a_round_trip() {
        let json = json!({"any": [
            {"contains": {"title": "love"}},
            {"is": {"year": 1999}},
            {"inTheRange": {"year": [1981, 1990]}},
            {"gt": {"rating": 3.5}},
            {"after": {"dateadded": "2024-02-29"}},
            {"inTheRange": {"lastplayed": ["2024-01-01", "2024-06-30"]}},
            {"notInTheLast": {"lastplayed": 90}},
            {"is": {"loved": true}},
            {"is": {"compilation": false}},
        ], "sort": "-year,+rating,random", "limit": 50, "refreshDelay": "1d", "limitPercent": 10, "offset": 5});
        let rules = Rules::from_json(&json).unwrap();
        assert!(!rules.match_all);
        assert_eq!(rules.conditions.len(), 9);
        assert_eq!(rules.sort.len(), 3);
        assert_eq!(rules.kept, Kept { limit_percent: Some(10), offset: Some(5), refresh_delay: Some("1d".into()) });
        let again = Rules::from_json(&rules.to_json()).unwrap();
        assert_eq!(again, rules);
        // `+rating` is written without the plus, which means the same.
        assert_eq!(rules.to_json()["sort"], json!("-year,rating,random"));
        // More sort keys than the editor holds are refused, not cut.
        let many = json!({"all": [{"is": {"loved": true}}], "sort": "year,rating,title,album"});
        assert_eq!(Rules::from_json(&many), Err(RulesError::Unsupported(Unsupported::TooMany)));
    }

    #[test]
    fn a_descending_order_turns_every_sort_key_and_a_minus_turns_it_back() {
        let r = Rules::from_json(&json!({"all": [{"is": {"loved": true}}], "sort": "-year,title", "order": "desc"})).unwrap();
        assert_eq!(r.sort.iter().map(|k| k.descending).collect::<Vec<_>>(), vec![false, true]);
    }

    #[test]
    fn rules_the_editor_cannot_show_are_refused_not_changed() {
        let nested = json!({"all": [{"any": [{"is": {"loved": true}}]}]});
        assert_eq!(Rules::from_json(&nested), Err(RulesError::Unsupported(Unsupported::NestedGroup)));
        let tag = json!({"all": [{"is": {"mood": "calm"}}]});
        assert_eq!(Rules::from_json(&tag), Err(RulesError::Unsupported(Unsupported::Field("mood".into()))));
        let playlist = json!({"all": [{"inPlaylist": {"id": "x"}}]});
        assert_eq!(Rules::from_json(&playlist), Err(RulesError::Unsupported(Unsupported::Operator("inPlaylist".into()))));
        // An operator the field does not take (a date has no "contains").
        let odd = json!({"all": [{"contains": {"year": "x"}}]});
        assert!(matches!(Rules::from_json(&odd), Err(RulesError::Unsupported(Unsupported::Operator(_)))));
        let wrong_value = json!({"all": [{"gt": {"year": "ninety"}}]});
        assert_eq!(Rules::from_json(&wrong_value), Err(RulesError::Unsupported(Unsupported::Value("year".into()))));
        let bad_date = json!({"all": [{"after": {"dateadded": "2024-13-01"}}]});
        assert!(matches!(Rules::from_json(&bad_date), Err(RulesError::Unsupported(Unsupported::Value(_)))));
        let unknown_sort = json!({"all": [{"is": {"loved": true}}], "sort": "mood"});
        assert!(matches!(Rules::from_json(&unknown_sort), Err(RulesError::Unsupported(Unsupported::Field(_)))));
    }

    #[test]
    fn json_that_is_not_rules_is_invalid() {
        for bad in [json!(null), json!("x"), json!({}), json!({"all": [], "any": []}), json!({"all": [{}]}), json!({"all": "no"}), json!({"all": [{"is": {"year": 1, "title": "x"}}]})] {
            assert_eq!(Rules::from_json(&bad), Err(RulesError::Invalid), "{bad}");
        }
        // Both keys given, but one empty or null, is read as the one with rules (as Navidrome's own export writes it).
        assert!(Rules::from_json(&json!({"all": [{"is": {"loved": true}}], "any": null})).is_ok());
    }

    #[test]
    fn what_is_typed_becomes_a_rule_or_says_what_is_wrong() {
        let ok = |f, o, a: &str, b: &str| Condition::from_inputs(f, o, a, b, true);
        assert_eq!(ok(Field::Genre, Op::Contains, "  jazz ", "").unwrap().value, Operand::Text("jazz".into()));
        assert_eq!(ok(Field::Genre, Op::Contains, "  ", ""), Err(Problem::Empty));
        assert_eq!(ok(Field::Year, Op::Gt, "1990", "").unwrap().value, Operand::Number(1990.0));
        assert_eq!(ok(Field::Rating, Op::Gt, "3,5", "").unwrap().value, Operand::Number(3.5));
        assert_eq!(ok(Field::Year, Op::Gt, "nineteen", ""), Err(Problem::NotANumber));
        assert_eq!(ok(Field::Year, Op::Gt, "NaN", ""), Err(Problem::NotANumber));
        assert_eq!(ok(Field::Year, Op::Gt, "inf", ""), Err(Problem::NotANumber));
        assert_eq!(ok(Field::Year, Op::InTheRange, "1990", "1980"), Err(Problem::RangeBackwards));
        assert_eq!(ok(Field::Year, Op::InTheRange, "1980", ""), Err(Problem::Empty));
        assert!(ok(Field::Year, Op::InTheRange, "1980", "1980").is_ok());
        assert_eq!(ok(Field::LastPlayed, Op::After, "2024-02-30", ""), Err(Problem::NotADate));
        assert_eq!(ok(Field::LastPlayed, Op::After, "24-02-03", ""), Err(Problem::NotADate));
        assert_eq!(ok(Field::LastPlayed, Op::InTheRange, "2024-05-01", "2024-04-01"), Err(Problem::RangeBackwards));
        assert_eq!(ok(Field::LastPlayed, Op::InTheLast, "0", ""), Err(Problem::NotDays));
        assert_eq!(ok(Field::LastPlayed, Op::InTheLast, "-3", ""), Err(Problem::NotDays));
        assert_eq!(ok(Field::LastPlayed, Op::InTheLast, "2.5", ""), Err(Problem::NotDays));
        assert_eq!(ok(Field::LastPlayed, Op::InTheLast, "30", "").unwrap().value, Operand::Days(30));
        assert_eq!(Condition::from_inputs(Field::Loved, Op::Is, "", "", false).unwrap().value, Operand::Flag(false));
        // An operator the field does not take is not made.
        assert!(ok(Field::Loved, Op::Contains, "x", "").is_err());
        assert_eq!(ok(Field::Title, Op::Contains, &"x".repeat(MAX_TEXT + 1), ""), Err(Problem::TooLong));
    }

    #[test]
    fn a_rule_fills_its_boxes_again_as_it_was_typed() {
        for (f, o, a, b) in [(Field::Year, Op::InTheRange, "1980", "1990"), (Field::Title, Op::EndsWith, "mix", ""), (Field::LastPlayed, Op::Before, "2024-01-01", ""), (Field::Rating, Op::Lt, "2.5", "")] {
            let c = Condition::from_inputs(f, o, a, b, true).unwrap();
            let (x, y, flag) = c.inputs();
            assert_eq!(Condition::from_inputs(f, o, &x, &y, flag).unwrap(), c);
        }
    }

    #[test]
    fn dates_are_real_days() {
        for ok in ["2024-02-29", "2000-02-29", "1999-12-31", "0001-01-01"] {
            assert!(valid_date(ok), "{ok}");
        }
        for bad in ["2023-02-29", "1900-02-29", "2024-00-10", "2024-04-31", "2024-4-1", "2024/04/01", "2024-04-1x", "", "+024-04-01", "2024-04-011"] {
            assert!(!valid_date(bad), "{bad}");
        }
    }

    #[test]
    fn the_limit_is_empty_or_a_whole_number_in_range() {
        assert_eq!(limit_from_input(""), Ok(None));
        assert_eq!(limit_from_input(" 100 "), Ok(Some(100)));
        for bad in ["0", "-1", "1.5", "x", "100001"] {
            assert_eq!(limit_from_input(bad), Err(Problem::BadLimit), "{bad}");
        }
        assert_eq!(limit_from_input("100000"), Ok(Some(100_000)));
    }

    #[test]
    fn rules_without_a_rule_cannot_be_saved() {
        assert_eq!(Rules::default().problems(), vec![Problem::NoRules]);
        let mut r = Rules::default();
        r.conditions.push(Condition::from_inputs(Field::Loved, Op::Is, "", "", true).unwrap());
        assert!(r.problems().is_empty());
        r.limit = Some(0);
        assert_eq!(r.problems(), vec![Problem::BadLimit]);
    }

    #[test]
    fn the_rules_are_said_in_plain_words() {
        let mut r = Rules::default();
        assert_eq!(r.in_words(&English), "Add a rule to say which songs belong.");
        r.conditions.push(Condition::from_inputs(Field::Genre, Op::Contains, "jazz", "", true).unwrap());
        r.conditions.push(Condition::from_inputs(Field::Year, Op::InTheRange, "1960", "1969", true).unwrap());
        assert_eq!(r.in_words(&English), "Songs where Genre contains “jazz” and Year is between 1960 and 1969.");
        r.match_all = false;
        r.conditions.push(Condition::from_inputs(Field::LastPlayed, Op::NotInTheLast, "90", "", true).unwrap());
        r.conditions.push(Condition::from_inputs(Field::Loved, Op::Is, "", "", true).unwrap());
        r.sort = vec![SortKey { by: SortBy::Field(Field::Rating), descending: true }, SortKey { by: SortBy::Random, descending: false }];
        r.limit = Some(100);
        assert_eq!(
            r.in_words(&English),
            "Songs where Genre contains “jazz” or Year is between 1960 and 1969 or Last played was not in the last 90 days or Favourite is yes. \
             Sorted by Rating, highest first, random order. At most 100 songs."
        );
    }

    #[test]
    fn every_sentence_part_the_words_use_is_an_english_text_with_matching_holes() {
        // The program translates by these texts: a hole count that drifts would break a translation.
        assert_eq!(English.say("{} is between {} and {}", &["a".into(), "b".into(), "c".into()]), "a is between b and c");
        assert_eq!(English.say("no holes", &["x".into()]), "no holes");
    }

    // ---- the calls, against a server that answers what Navidrome answers ----

    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    type Seen = Arc<Mutex<Vec<String>>>;

    /// A server on this computer: for each request, the first route whose start matches the request line answers;
    /// every request is written down (line, the login header, body).
    fn serve(routes: Vec<(&'static str, u16, Value)>) -> (Client, Seen) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen: Seen = Arc::default();
        let log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let mut length = 0;
                let mut login = String::new();
                loop {
                    let mut h = String::new();
                    reader.read_line(&mut h).unwrap();
                    if h.trim().is_empty() {
                        break;
                    }
                    let lower = h.to_lowercase();
                    if let Some(v) = lower.strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap();
                    }
                    if lower.starts_with("x-nd-authorization:") {
                        login = h.trim().to_string();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let line = line.trim_end_matches(" HTTP/1.1\r\n").to_string();
                log.lock().unwrap().push(format!("{line} | {login} | {}", String::from_utf8_lossy(&body)));
                let (status, answer) = routes.iter().find(|(start, ..)| line.starts_with(start)).map_or((404, Value::Null), |(_, s, v)| (*s, v.clone()));
                let text = if answer.is_null() { String::new() } else { answer.to_string() };
                let _ = write!(reader.get_mut(), "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}", text.len());
            }
        });
        (Client::new(&format!("http://127.0.0.1:{port}"), "alice", "pw-secret").unwrap(), seen)
    }

    fn login_ok() -> (&'static str, u16, Value) {
        ("POST /auth/login", 200, json!({"id": "u1", "isAdmin": false, "token": "jwt-1"}))
    }

    fn playlist(id: &str, owner: &str, rules: Value) -> Value {
        json!({"id": id, "name": format!("P {id}"), "ownerId": owner, "public": false, "comment": "", "rules": rules})
    }

    #[tokio::test]
    async fn the_smart_ones_among_the_playlists_are_found() {
        let list = json!([playlist("a", "u1", Value::Null), playlist("b", "u1", json!({"all": [{"is": {"loved": true}}]})), playlist("c", "u2", json!({"any": [{"is": {"year": 2000}}]}))]);
        let (client, seen) = serve(vec![login_ok(), ("GET /api/playlist?", 200, list)]);
        let ids = smart_ids(&client).await.unwrap();
        assert_eq!(ids, HashSet::from(["b".to_string(), "c".to_string()]));
        let seen = seen.lock().unwrap();
        // The password is sent once, to log in; the token goes in the header after.
        assert!(seen[0].starts_with("POST /auth/login") && seen[0].contains("pw-secret"));
        assert!(seen[1].to_lowercase().contains("x-nd-authorization: bearer jwt-1"));
        assert!(!seen[1].contains("pw-secret"));
    }

    #[tokio::test]
    async fn a_playlist_is_read_with_its_rules_and_whether_it_is_the_users() {
        let one = playlist("b", "u1", json!({"all": [{"contains": {"genre": "jazz"}}], "limit": 20, "sort": "random"}));
        let (client, seen) = serve(vec![login_ok(), ("GET /api/playlist/b", 200, one)]);
        let (smart, mine) = read(&client, "b").await.unwrap();
        assert!(mine);
        assert_eq!(smart.name, "P b");
        let rules = smart.rules.unwrap();
        assert_eq!(rules.limit, Some(20));
        assert_eq!(rules.conditions.len(), 1);
        assert_eq!(seen.lock().unwrap().len(), 2);

        // Someone else's is shown but is not the user's to change.
        let theirs = playlist("c", "u2", json!({"all": [{"is": {"loved": true}}]}));
        let (client, _) = serve(vec![login_ok(), ("GET /api/playlist/c", 200, theirs)]);
        assert!(!read(&client, "c").await.unwrap().1);

        // A playlist with no rules is not smart, and is not offered for editing.
        let plain = playlist("d", "u1", Value::Null);
        let (client, _) = serve(vec![login_ok(), ("GET /api/playlist/d", 200, plain)]);
        let (smart, mine) = read(&client, "d").await.unwrap();
        assert!(!mine && smart.rules.is_err());
    }

    #[tokio::test]
    async fn rules_the_editor_cannot_show_come_back_as_such() {
        let nested = playlist("n", "u1", json!({"all": [{"any": [{"is": {"loved": true}}]}]}));
        let (client, _) = serve(vec![login_ok(), ("GET /api/playlist/n", 200, nested)]);
        let (smart, mine) = read(&client, "n").await.unwrap();
        assert!(mine);
        assert_eq!(smart.rules, Err(RulesError::Unsupported(Unsupported::NestedGroup)));
    }

    #[tokio::test]
    async fn a_new_smart_playlist_is_posted_private_with_its_rules_and_its_id_returned() {
        let (client, seen) = serve(vec![login_ok(), ("POST /api/playlist", 200, json!({"id": "new1"}))]);
        let mut rules = Rules::default();
        rules.conditions.push(Condition::from_inputs(Field::Genre, Op::Contains, "jazz", "", true).unwrap());
        rules.limit = Some(25);
        assert_eq!(create(&client, "Jazz", &rules).await.unwrap(), "new1");
        let seen = seen.lock().unwrap();
        let body: Value = serde_json::from_str(seen[1].rsplit(" | ").next().unwrap()).unwrap();
        assert_eq!(body, json!({"name": "Jazz", "comment": "", "public": false, "rules": {"all": [{"contains": {"genre": "jazz"}}], "limit": 25}}));
    }

    #[tokio::test]
    async fn changing_rules_sends_the_name_and_rules_to_that_playlist_only() {
        let (client, seen) = serve(vec![login_ok(), ("PUT /api/playlist/b", 200, json!({"id": "b"}))]);
        let mut rules = Rules::default();
        rules.conditions.push(Condition::from_inputs(Field::Loved, Op::Is, "", "", true).unwrap());
        update(&client, "b", "Loved", &rules).await.unwrap();
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert!(seen[1].starts_with("PUT /api/playlist/b |"));
        let body: Value = serde_json::from_str(seen[1].rsplit(" | ").next().unwrap()).unwrap();
        assert_eq!(body, json!({"name": "Loved", "rules": {"all": [{"is": {"loved": true}}]}}));
    }

    #[tokio::test]
    async fn a_server_that_says_no_is_told_apart() {
        let rules = {
            let mut r = Rules::default();
            r.conditions.push(Condition::from_inputs(Field::Loved, Op::Is, "", "", true).unwrap());
            r
        };
        for (status, want) in [(403, Failure::Denied), (404, Failure::Gone), (422, Failure::Refused), (501, Failure::Unsupported)] {
            let (client, _) = serve(vec![login_ok(), ("PUT /api/playlist/b", status, Value::Null)]);
            let e = update(&client, "b", "x", &rules).await.unwrap_err();
            assert_eq!(failure(&e), want, "{status}");
        }
        // A refused login is a refusal, not a network problem.
        let (client, _) = serve(vec![("POST /auth/login", 401, Value::Null)]);
        let e = smart_ids(&client).await.unwrap_err();
        assert_eq!(failure(&e), Failure::Denied);
    }

    #[tokio::test]
    async fn the_password_is_never_sent_over_plain_http_to_another_computer() {
        let client = Client::new("http://music.example.com", "alice", "pw-secret").unwrap();
        let e = smart_ids(&client).await.unwrap_err();
        assert_eq!(failure(&e), Failure::NeedsHttps);
        assert!(!e.to_string().contains("pw-secret"));
    }
}
