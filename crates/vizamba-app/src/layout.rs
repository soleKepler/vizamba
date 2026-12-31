//! Rearrangeable window layout.
//!
//! The window has two independent dimensions:
//!  * the *band*: an ordered row of panels (sidebar, page, queue, and whatever
//!    gets added later), which can be reordered left to right;
//!  * the *bar*: the now-playing bar, pinned to the top or the bottom.
//!
//! Everything here is pure (no UI types except plain geometry), so the drop
//! rules are unit-tested.

use iced::{Point, Rectangle, Size};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Item {
    Sidebar,
    Middle,
    Queue,
    Bar,
    Lyrics,
    Visualizer,
    Equalizer,
    /// The Party widget: the party and the list of who is listening (it began as the chat widget, and the Online activity widget is part of it now; saved layouts that name either one get this).
    #[serde(alias = "Activity")]
    Chat,
}

impl Item {
    pub const ALL: [Item; 8] = [Item::Sidebar, Item::Middle, Item::Queue, Item::Lyrics, Item::Visualizer, Item::Equalizer, Item::Chat, Item::Bar];

    pub fn name(self) -> &'static str {
        match self {
            Item::Sidebar => crate::i18n::tr("Navigation"),
            Item::Middle => crate::i18n::tr("Page"),
            Item::Queue => crate::i18n::tr("Queue"),
            Item::Lyrics => crate::i18n::tr("Lyrics"),
            Item::Visualizer => crate::i18n::tr("Visualizer"),
            Item::Equalizer => crate::i18n::tr("Equalizer"),
            Item::Chat => crate::i18n::tr("Party"),
            Item::Bar => crate::i18n::tr("Player bar"),
        }
    }

    pub fn min_height(self) -> f32 {
        match self {
            Item::Queue => crate::size::WIDGET_MIN_H_QUEUE,
            Item::Equalizer => crate::size::WIDGET_MIN_H_EQ,
            _ => crate::size::STACK_MIN_H,
        }
    }

    /// Narrowest a resizable band panel may get, or `None` if it takes the remaining space.
    pub fn min_width(self) -> Option<f32> {
        match self {
            Item::Sidebar => Some(crate::size::SIDEBAR_ICON_W),
            Item::Queue => Some(crate::QUEUE_W),
            Item::Lyrics => Some(crate::size::LYRICS_W),
            Item::Visualizer => Some(crate::size::VISUALIZER_W),
            Item::Equalizer => Some(crate::size::EQUALIZER_W),
            Item::Chat => Some(crate::size::CHAT_W),
            Item::Middle | Item::Bar => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BarPos {
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drop {
    Bar(BarPos),
    /// Bar at this edge and under just this one column (the others stretch over its row).
    BarUnder(BarPos, Item),
    /// Bar at this edge spanning exactly these two neighbouring columns.
    BarBetween(BarPos, Item, Item),
    Stack(Item, bool),
    SwapStack,
    /// Insert into the band at this index (counted without the dragged panel).
    Column(usize),
}

pub const STACKABLE: [Item; 6] = [Item::Sidebar, Item::Queue, Item::Lyrics, Item::Visualizer, Item::Equalizer, Item::Chat];
pub const SPLIT_MIN: f32 = crate::size::STACK_SPLIT_MIN;
pub const SPLIT_MAX: f32 = crate::size::STACK_SPLIT_MAX;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stack {
    pub host: Item,
    pub other: Item,
    pub other_on_top: bool,
    pub split: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub columns: Vec<Item>,
    pub bar: BarPos,
    /// Height of the player bar; the band takes whatever is left.
    pub bar_h: f32,
    /// Panels that stretch over the bar's row, so the bar only spans the others.
    /// Only panels at the left or right edge can do this (see `normalize`).
    pub eaters: Vec<Item>,
    /// Current widths of the resizable panels (never below their `min_width`).
    pub sidebar_w: f32,
    pub queue_w: f32,
    #[serde(default = "default_lyrics_w")]
    pub lyrics_w: f32,
    #[serde(default = "default_visualizer_w")]
    pub visualizer_w: f32,
    #[serde(default = "default_equalizer_w")]
    pub equalizer_w: f32,
    #[serde(default = "default_chat_w")]
    pub chat_w: f32,
    /// Whether the player bar is part of the layout (it can be deleted and re-added).
    pub bar_on: bool,
    /// Panels that keep their place: they cannot be dragged, and the others move around them.
    #[serde(default)]
    pub pinned: Vec<Item>,
    #[serde(default)]
    pub stacks: Vec<Stack>,
    /// Space reserved above everything (the edit bar). Set by the app, not part of a saved layout.
    #[serde(skip)]
    pub top_inset: f32,
    /// What the bar's frame has on top of `bar_h` for the party's strip (0 outside a party), so the strip takes nothing
    /// from the controls. Set by the app, not part of a saved layout.
    #[serde(skip)]
    pub bar_strip: f32,
}

fn default_lyrics_w() -> f32 {
    crate::size::LYRICS_W
}

fn default_visualizer_w() -> f32 {
    crate::size::VISUALIZER_W
}

fn default_equalizer_w() -> f32 {
    crate::size::EQUALIZER_W
}

fn default_chat_w() -> f32 {
    crate::size::CHAT_W
}

/// Smallest and default player-bar heights.
pub const BAR_MIN: f32 = crate::ui::theme::size::BAR_MIN;
pub const BAR_DEFAULT: f32 = crate::ui::theme::size::BAR_DEFAULT;

impl Default for Layout {
    fn default() -> Self {
        Self {
            columns: vec![Item::Sidebar, Item::Middle, Item::Queue],
            bar: BarPos::Bottom,
            bar_h: BAR_DEFAULT,
            eaters: Vec::new(),
            sidebar_w: crate::SIDEBAR_W,
            queue_w: crate::QUEUE_W,
            lyrics_w: crate::size::LYRICS_W,
            visualizer_w: crate::size::VISUALIZER_W,
            equalizer_w: crate::size::EQUALIZER_W,
            chat_w: crate::size::CHAT_W,
            bar_on: true,
            pinned: Vec::new(),
            stacks: Vec::new(),
            top_inset: 0.0,
            bar_strip: 0.0,
        }
    }
}

/// Where everything sits for a given window.
pub struct Geometry {
    pub columns: Vec<(Item, Rectangle)>,
    pub bar: Rectangle,
    pub splits: Vec<(Item, f32)>,
}

impl Layout {
    /// Current width of a resizable panel, or `None` if it fills the remaining space.
    pub fn fixed_width(&self, item: Item) -> Option<f32> {
        match item {
            Item::Sidebar => Some(self.sidebar_w),
            Item::Queue => Some(self.queue_w),
            Item::Lyrics => Some(self.lyrics_w),
            Item::Visualizer => Some(self.visualizer_w),
            Item::Equalizer => Some(self.equalizer_w),
            Item::Chat => Some(self.chat_w),
            Item::Middle | Item::Bar => None,
        }
    }

    /// Is this the same arrangement as `other`? (What the app reserves, for the edit bar and the party's strip, does not count.)
    pub fn same_arrangement(&self, other: &Layout) -> bool {
        Layout { top_inset: 0.0, bar_strip: 0.0, ..self.clone() } == Layout { top_inset: 0.0, bar_strip: 0.0, ..other.clone() }
    }

    pub fn is_pinned(&self, item: Item) -> bool {
        self.pinned.contains(&item)
    }

    /// Can this section be pinned? Any section that is part of the layout can.
    pub fn can_pin(&self, item: Item) -> bool {
        self.has(item)
    }

    /// Pin the panel where it is, or unpin it. Returns whether it is pinned now.
    pub fn toggle_pin(&mut self, item: Item) -> bool {
        if !self.can_pin(item) {
            return false;
        }
        if let Some(k) = self.pinned.iter().position(|i| *i == item) {
            self.pinned.remove(k);
            false
        } else {
            self.pinned.push(item);
            true
        }
    }

    /// Is there a column that takes whatever room the panels leave (the page)?
    pub fn has_fill_column(&self) -> bool {
        self.columns.iter().any(|&i| self.fixed_width(i).is_none())
    }

    /// Narrowest the panel of column `item` may be: its widget's own minimum, or that of the one stacked with it.
    fn least_width(&self, item: Item) -> f32 {
        let own = item.min_width().unwrap_or(0.0);
        self.stacks.iter().find(|s| s.host == item).map_or(own, |s| own.max(s.other.min_width().unwrap_or(0.0)))
    }

    /// Widest `item` may get: the page (and the other panel) keep their room.
    pub fn panel_max(&self, item: Item, window: Size) -> f32 {
        let g = crate::EDIT_GAP;
        let others: f32 = self.columns.iter().filter(|&&i| i != item).filter_map(|&i| self.fixed_width(i)).sum();
        let gaps = g * (self.columns.len() as f32 + 1.0);
        let max = window.width - gaps - others - crate::PAGE_MIN_W;
        max.max(item.min_width().unwrap_or(0.0))
    }

    /// After the window got smaller (leaving full screen, say): narrow the panels, in proportion, so the page keeps
    /// its minimum width. A panel never gets narrower than its own minimum.
    pub fn fit_to_window(&mut self, window: Size) -> bool {
        if !self.has_fill_column() {
            return false;
        }
        let g = crate::EDIT_GAP;
        let panels: Vec<Item> = self.columns.iter().copied().filter(|&i| self.fixed_width(i).is_some()).collect();
        let need: f32 = panels.iter().filter_map(|&i| self.fixed_width(i)).sum();
        let avail = window.width - g * (self.columns.len() as f32 + 1.0) - crate::PAGE_MIN_W;
        if need <= avail || need <= 0.0 {
            return false;
        }
        let ratio = (avail / need).max(0.0);
        for item in panels {
            if let Some(w) = self.fixed_width(item) {
                self.set_panel_w(item, w * ratio, window);
            }
        }
        true
    }

    /// The layout as it fits `window`: the panels narrowed in proportion and, when they cannot all stand beside a page of
    /// its minimum width even then, widgets put away one at a time (party, equalizer, visualizer, lyrics, then the queue;
    /// never the navigation, the page or the player bar). With the layout, what was put away.
    pub fn fitted(&self, window: Size) -> (Layout, Vec<Item>) {
        let mut base = self.clone();
        let mut away = Vec::new();
        let mut next = [Item::Chat, Item::Equalizer, Item::Visualizer, Item::Lyrics, Item::Queue].into_iter();
        loop {
            let mut shown = base.clone();
            shown.fit_to_window(window);
            let page = shown.geometry(window, 0.0).columns.iter().find(|(i, _)| *i == Item::Middle).map(|(_, r)| r.width);
            // Without a page, the widgets' own minimums must fit side by side.
            let fits = page.map_or_else(|| shown.columns.iter().map(|&i| shown.least_width(i)).sum::<f32>() <= window.width + 0.5, |w| w >= crate::PAGE_MIN_W - 0.5);
            if fits {
                return (shown, away);
            }
            let Some(item) = next.find(|i| base.has(*i)) else { return (shown, away) };
            base.remove(item);
            away.push(item);
        }
    }

    /// This layout with `away` (widgets put away for lack of room) in it again, for one the user changed meanwhile.
    pub fn with_back(&self, away: &[Item]) -> Layout {
        let mut l = self.clone();
        for &item in away.iter().rev() {
            if !l.has(item) {
                l.add(item);
            }
        }
        l
    }

    pub fn set_panel_w(&mut self, item: Item, w: f32, window: Size) {
        let item = self.host_of(item);
        let Some(min) = item.min_width() else { return };
        let min = match self.stack_of(item) {
            Some(s) => min.max(s.other.min_width().unwrap_or(0.0)),
            None => min,
        };
        // (A stack's other widget can need more than this one's own minimum: the maximum never goes below it, or `clamp` would panic.)
        let mut w = w.clamp(min, self.panel_max(item, window).max(min));
        if item == Item::Sidebar && w < crate::size::SIDEBAR_MIN_W {
            w = crate::size::SIDEBAR_ICON_W;
        }
        // A panel that is all the bar spans cannot be narrower than the bar's controls need.
        if self.bar_on {
            if let (Some((lo, hi)), Some(k)) = (self.run(), self.columns.iter().position(|i| *i == item)) {
                if lo == k && hi == k {
                    w = w.max(crate::size::BAR_MIN_W.min(self.panel_max(item, window)));
                }
            }
        }
        match item {
            Item::Sidebar => self.sidebar_w = w,
            Item::Queue => self.queue_w = w,
            Item::Lyrics => self.lyrics_w = w,
            Item::Visualizer => self.visualizer_w = w,
            Item::Equalizer => self.equalizer_w = w,
            Item::Chat => self.chat_w = w,
            _ => {}
        }
    }

    pub fn eats(&self, item: Item) -> bool {
        self.eaters.contains(&self.host_of(item))
    }

    pub fn stack_of(&self, item: Item) -> Option<&Stack> {
        self.stacks.iter().find(|s| s.host == item || s.other == item)
    }

    pub fn is_stacked(&self, item: Item) -> bool {
        self.stack_of(item).is_some()
    }

    pub fn host_of(&self, item: Item) -> Item {
        self.stacks.iter().find(|s| s.other == item).map_or(item, |s| s.host)
    }

    pub fn can_stack(&self, item: Item, onto: Item) -> bool {
        STACKABLE.contains(&item)
            && STACKABLE.contains(&onto)
            && item != onto
            && self.columns.contains(&item)
            && self.columns.contains(&onto)
            && !self.is_stacked(item)
            && !self.is_stacked(onto)
            && !self.is_pinned(item)
            && !self.is_pinned(onto)
            && self.eaters.contains(&item) == self.eaters.contains(&onto)
    }

    pub fn panel_w(&self, item: Item) -> f32 {
        self.fixed_width(self.host_of(item)).unwrap_or(0.0)
    }

    pub fn stack(&mut self, item: Item, onto: Item, on_top: bool) -> bool {
        if !self.can_stack(item, onto) {
            return false;
        }
        self.columns.retain(|i| *i != item);
        self.eaters.retain(|i| *i != item);
        self.stacks.push(Stack { host: onto, other: item, other_on_top: on_top, split: 0.5 });
        let need = item.min_width().unwrap_or(0.0).max(onto.min_width().unwrap_or(0.0));
        if self.fixed_width(onto).unwrap_or(0.0) < need {
            match onto {
                Item::Sidebar => self.sidebar_w = need,
                Item::Queue => self.queue_w = need,
                Item::Lyrics => self.lyrics_w = need,
                Item::Visualizer => self.visualizer_w = need,
                Item::Equalizer => self.equalizer_w = need,
                Item::Chat => self.chat_w = need,
                _ => {}
            }
        }
        self.normalize();
        true
    }

    pub fn unstack(&mut self, item: Item) -> bool {
        let Some(k) = self.stacks.iter().position(|s| s.host == item || s.other == item) else { return false };
        if self.is_pinned(self.stacks[k].other) || self.is_pinned(self.stacks[k].host) {
            return false;
        }
        let s = self.stacks.remove(k);
        if let Some(at) = self.columns.iter().position(|i| *i == s.host) {
            self.columns.insert(at + 1, s.other);
        }
        self.normalize();
        true
    }

    pub fn swap_stack(&mut self, item: Item) -> bool {
        if let Some(s) = self.stack_of(item) {
            if self.is_pinned(s.host) || self.is_pinned(s.other) {
                return false;
            }
        }
        let Some(s) = self.stacks.iter_mut().find(|s| s.host == item || s.other == item) else { return false };
        s.other_on_top = !s.other_on_top;
        s.split = 1.0 - s.split;
        true
    }

    pub fn set_split(&mut self, item: Item, fraction: f32) -> bool {
        let Some(s) = self.stacks.iter_mut().find(|s| s.host == item || s.other == item) else { return false };
        let next = fraction.clamp(SPLIT_MIN, SPLIT_MAX);
        let changed = (next - s.split).abs() > f32::EPSILON;
        s.split = next;
        changed
    }

    /// Drop eating flags that no longer make sense: an eater must be reachable
    /// from the left or right edge through other eaters (so the bar stays one
    /// piece), and at least one panel must stay under the bar.
    fn normalize(&mut self) {
        let flag = |l: &Layout, i: usize| l.eaters.contains(&l.columns[i]);
        let n = self.columns.len();
        let keep: Vec<Item> = (0..n)
            .filter(|&i| flag(self, i) && ((0..=i).all(|k| flag(self, k)) || (i..n).all(|k| flag(self, k))))
            .map(|i| self.columns[i])
            .collect();
        self.eaters = if keep.len() == n { Vec::new() } else { keep };
    }

    /// Switch eating for `item`; returns false if that is not possible right now.
    pub fn toggle_eat(&mut self, item: Item) -> bool {
        let item = self.host_of(item);
        if item == Item::Bar || !self.columns.contains(&item) || !self.bar_on {
            return false;
        }
        // A pinned section is never the one that gets eaten: a panel eating the bar swallows the
        // bar, the bar taking a column back swallows the panel.
        let eating = self.eats(item);
        if (!eating && self.is_pinned(Item::Bar)) || (eating && self.is_pinned(item)) {
            return false;
        }
        let mut next = self.clone();
        if let Some(k) = next.eaters.iter().position(|i| *i == item) {
            next.eaters.remove(k);
        } else {
            next.eaters.push(item);
        }
        next.normalize();
        // Taking columns from the bar must leave it wide enough for its controls: the panel it ends
        // up under grows to that width.
        next.widen_run();
        let ok = next.eats(item) != self.eats(item);
        if ok {
            *self = next;
        }
        ok
    }

    pub fn can_toggle_eat(&self, item: Item) -> bool {
        self.clone().toggle_eat(item)
    }

    /// Rectangles of every panel and of the bar. `g` is the margin around the
    /// window and between sections (0 outside edit mode).
    pub fn geometry(&self, window: Size, g: f32) -> Geometry {
        self.geometry_with(window, g, g)
    }

    pub fn geometry_with(&self, window: Size, g: f32, gap: f32) -> Geometry {
        let n = self.columns.len();
        let y0 = g + self.top_inset;
        let inner = Size::new((window.width - 2.0 * g).max(0.0), (window.height - y0 - g).max(0.0));
        let fixed: f32 = self.columns.iter().filter_map(|&i| self.fixed_width(i)).sum();
        let fills = self.columns.iter().filter(|&&i| self.fixed_width(i).is_none()).count() as f32;
        let gaps = gap * n.saturating_sub(1) as f32;
        let fill_w = ((inner.width - fixed - gaps) / fills.max(1.0)).max(0.0);
        let shared = (fills == 0.0 && fixed > 0.0).then(|| {
            let want: Vec<f32> = self.columns.iter().filter_map(|&i| self.fixed_width(i)).collect();
            let least: Vec<f32> = self.columns.iter().map(|&i| self.least_width(i)).collect();
            share_width(&want, &least, (inner.width - gaps).max(0.0))
        });

        let bar_on = self.bar_on;
        // In Edit Mode the bar's frame also holds its controls row, so the bar itself keeps the
        // size it has outside Edit Mode.
        let bar_h = self.bar_total() + Self::bar_extra(g);
        let band_h = if bar_on { (inner.height - bar_h - gap).max(0.0) } else { inner.height };
        let band_y = if bar_on && self.bar == BarPos::Top { y0 + bar_h + gap } else { y0 };
        let bar_y = if self.bar == BarPos::Top { y0 } else { (window.height - g - bar_h).max(0.0) };

        let mut x = g;
        let mut splits: Vec<(Item, f32)> = Vec::new();
        let mut columns = Vec::with_capacity(n);
        let (mut bar_l, mut bar_r) = (f32::MAX, f32::MIN);
        for (k, &item) in self.columns.iter().enumerate() {
            let w = shared.as_ref().map_or_else(|| self.fixed_width(item).unwrap_or(fill_w), |s| s[k]);
            let r = if !bar_on || self.eats(item) {
                Rectangle::new(Point::new(x, y0), Size::new(w, inner.height))
            } else {
                bar_l = bar_l.min(x);
                bar_r = bar_r.max(x + w);
                Rectangle::new(Point::new(x, band_y), Size::new(w, band_h))
            };
            match self.stacks.iter().find(|s| s.host == item) {
                Some(s) => {
                    let (first, second) = if s.other_on_top { (s.other, s.host) } else { (s.host, s.other) };
                    let room = (r.height - gap).max(0.0);
                    let extra = if g > 0.0 { crate::size::EDIT_TAG_H + crate::size::EDIT_CONTROLS_H } else { 0.0 };
                    let (need_top, need_bottom) = (first.min_height() + extra, second.min_height() + extra);
                    // Each half keeps its widget's own minimum; when the panel cannot give both, they share it in proportion.
                    let top_h = if room >= need_top + need_bottom { (room * s.split).clamp(need_top, room - need_bottom) } else { room * need_top / (need_top + need_bottom) };
                    splits.push((s.host, if room > 0.0 { top_h / room } else { 0.5 }));
                    columns.push((first, Rectangle::new(Point::new(r.x, r.y), Size::new(r.width, top_h))));
                    columns.push((second, Rectangle::new(Point::new(r.x, r.y + top_h + gap), Size::new(r.width, (r.height - top_h - gap).max(0.0)))));
                }
                None => columns.push((item, r)),
            }
            x += w + gap;
        }
        if bar_l > bar_r {
            (bar_l, bar_r) = (g, g + inner.width);
        }
        let bar = if bar_on {
            Rectangle::new(Point::new(bar_l, bar_y), Size::new(bar_r - bar_l, bar_h))
        } else {
            Rectangle::new(Point::ORIGIN, Size::ZERO)
        };
        Geometry { columns, bar, splits }
    }

    /// What the two halves of the stack hosted by `host` need at least, top first (`extra` is the Edit Mode bands).
    pub fn stack_needs(&self, host: Item, extra: f32) -> Option<(f32, f32)> {
        let s = self.stacks.iter().find(|s| s.host == host)?;
        let (first, second) = if s.other_on_top { (s.other, s.host) } else { (s.host, s.other) };
        Some((first.min_height() + extra, second.min_height() + extra))
    }

    /// Is `item` part of the layout right now?
    pub fn has(&self, item: Item) -> bool {
        if item == Item::Bar { self.bar_on } else { self.columns.contains(&item) || self.stacks.iter().any(|s| s.other == item) }
    }

    /// Delete a section from the layout (it can be added back from the widget list).
    pub fn remove(&mut self, item: Item) -> bool {
        if !self.has(item) {
            return false;
        }
        self.pinned.retain(|i| *i != item);
        if let Some(k) = self.stacks.iter().position(|s| s.other == item) {
            self.stacks.remove(k);
            return true;
        }
        if let Some(k) = self.stacks.iter().position(|s| s.host == item) {
            let s = self.stacks.remove(k);
            for c in self.columns.iter_mut().chain(self.eaters.iter_mut()) {
                if *c == item {
                    *c = s.other;
                }
            }
            self.normalize();
            return true;
        }
        if item == Item::Bar {
            self.bar_on = false;
        } else {
            self.columns.retain(|i| *i != item);
            self.eaters.retain(|i| *i != item);
            self.normalize();
        }
        true
    }

    /// Put a deleted section back where it normally belongs.
    pub fn add(&mut self, item: Item) -> bool {
        if self.has(item) {
            return false;
        }
        match item {
            Item::Bar => self.bar_on = true,
            Item::Sidebar => self.columns.insert(0, item),
            Item::Middle => {
                let at = self.columns.iter().position(|i| *i == Item::Sidebar).map_or(0, |k| k + 1);
                self.columns.insert(at, item);
            }
            Item::Queue | Item::Visualizer | Item::Equalizer | Item::Chat => self.columns.push(item),
            Item::Lyrics => {
                self.columns.push(item);
                if self.columns.contains(&Item::Queue) {
                    self.stack(Item::Lyrics, Item::Queue, false);
                }
            }
        }
        self.normalize();
        true
    }

    /// Make a layout read from a file safe to use: every panel at most once, sizes within
    /// their limits, eating flags that make sense. (A hand-edited or older file may be off.)
    pub fn sanitized(mut self, window: Size) -> Layout {
        let mut seen = Vec::new();
        self.columns.retain(|i| *i != Item::Bar && !seen.contains(i) && {
            seen.push(*i);
            true
        });
        self.eaters.retain(|i| self.columns.contains(i));
        let cols = self.columns.clone();
        let mut used: Vec<Item> = Vec::new();
        self.stacks.retain_mut(|s| {
            let ok = STACKABLE.contains(&s.host)
                && STACKABLE.contains(&s.other)
                && s.host != s.other
                && cols.contains(&s.host)
                && !cols.contains(&s.other)
                && !used.contains(&s.host)
                && !used.contains(&s.other);
            if ok {
                used.push(s.host);
                used.push(s.other);
                s.split = s.split.clamp(SPLIT_MIN, SPLIT_MAX);
            }
            ok
        });
        let pinned = std::mem::take(&mut self.pinned);
        let mut kept: Vec<Item> = Vec::new();
        for i in pinned {
            if !kept.contains(&i) && self.has(i) {
                kept.push(i);
            }
        }
        self.pinned = kept;
        self.set_bar_h(self.bar_h, window);
        for item in [Item::Sidebar, Item::Queue, Item::Lyrics, Item::Visualizer, Item::Equalizer, Item::Chat] {
            if !self.columns.contains(&item) {
                continue;
            }
            let w = self.fixed_width(item).unwrap_or(0.0);
            self.set_panel_w(item, w, window);
        }
        self.normalize();
        self
    }

    /// Back to the factory layout (keeps the app-owned `top_inset` and `bar_strip`).
    pub fn reset(&mut self) -> bool {
        let fresh = Layout { top_inset: self.top_inset, bar_strip: self.bar_strip, ..Layout::default() };
        let changed = *self != fresh;
        *self = fresh;
        changed
    }

    /// Where would `item` land if dropped with the cursor at `cursor`?
    ///
    /// A panel moves past a neighbour once the cursor crosses that
    /// neighbour's centre, measured where the neighbours are right now.
    pub fn drop_for(&self, item: Item, cursor: Point, window: Size) -> Option<Drop> {
        if item == Item::Bar {
            let pos = if cursor.y < (window.height + self.top_inset) / 2.0 { BarPos::Top } else { BarPos::Bottom };
            // A bar that sits under a single column can be moved to another column;
            // it then takes that column's width.
            // (not when it already spans everything: then it only snaps to an edge)
            if self.columns.len() > 1 && !self.eaters.is_empty() {
                let geo = self.geometry(window, crate::EDIT_GAP);
                let cols: Vec<(Item, Rectangle)> = geo.columns.iter().filter(|(i, _)| self.columns.contains(i)).cloned().collect();
                // Right on the seam between two columns: span both.
                for w in cols.windows(2) {
                    let seam = (w[0].1.x + w[0].1.width + w[1].1.x) / 2.0;
                    if (cursor.x - seam).abs() < 36.0 {
                        return Some(Drop::BarBetween(pos, w[0].0, w[1].0));
                    }
                }
                let under = cols
                    .iter()
                    .min_by(|a, b| {
                        let dist = |r: &Rectangle| (cursor.x - r.center_x()).abs() - r.width / 2.0;
                        dist(&a.1).total_cmp(&dist(&b.1))
                    })
                    .map(|(i, _)| *i);
                if let Some(i) = under {
                    return Some(Drop::BarUnder(pos, i));
                }
            }
            return Some(Drop::Bar(pos));
        }
        if !self.has(item) {
            return None;
        }
        let geo = self.geometry(window, crate::EDIT_GAP);
        // Over the bar: the panel takes the bar's edge and the bar goes to the other one.
        if self.bar_on && geo.bar.contains(cursor) {
            return Some(Drop::Bar(if self.bar == BarPos::Top { BarPos::Bottom } else { BarPos::Top }));
        }
        if let Some(s) = self.stack_of(item) {
            let partner = if s.host == item { s.other } else { s.host };
            let inside = |i: Item| geo.columns.iter().find(|(c, _)| *c == i).is_some_and(|(_, r)| r.contains(cursor));
            if inside(partner) {
                return Some(Drop::SwapStack);
            }
            if inside(item) {
                return None;
            }
        }
        if STACKABLE.contains(&item) && !self.is_stacked(item) && !self.is_pinned(item) {
            for (target, r) in &geo.columns {
                if *target != item && self.can_stack(item, *target) && r.contains(cursor) {
                    let across = (cursor.x - r.x) / r.width.max(1.0);
                    if (crate::size::STACK_DROP_EDGE..=1.0 - crate::size::STACK_DROP_EDGE).contains(&across) {
                        return Some(Drop::Stack(*target, cursor.y < r.center_y()));
                    }
                }
            }
        }
        let partner = self.stacks.iter().find(|s| s.host == item).map(|s| s.other);
        let index = geo
            .columns
            .iter()
            .filter(|(i, r)| *i != item && (self.columns.contains(i) || Some(*i) == partner) && r.center_x() < cursor.x)
            .count();
        Some(Drop::Column(index))
    }

    /// Largest bar height that still leaves the panels a useful area.
    pub fn bar_max(window: Size) -> f32 {
        // Never above BAR_MAX, and never below BAR_MIN even in a tiny window (clamp would panic there).
        let cap = (window.height * 0.45).min(crate::ui::theme::size::BAR_MAX);
        cap.max(BAR_MIN)
    }

    /// What the bar's frame has on top of its height in Edit Mode (`g` > 0): the frame's
    /// padding and the row of controls at its bottom.
    pub fn bar_extra(g: f32) -> f32 {
        use crate::ui::theme::{size, stroke};
        if g > 0.0 { 2.0 * (crate::ui::theme::space::XXS + stroke::HAIRLINE) + size::EDIT_CONTROLS_H } else { 0.0 }
    }

    /// The bar's height as drawn outside Edit Mode: the user's own, and the party's strip above it.
    pub fn bar_total(&self) -> f32 {
        self.bar_h + self.bar_strip
    }

    pub fn set_bar_h(&mut self, h: f32, window: Size) {
        self.bar_h = h.clamp(BAR_MIN, Self::bar_max(window));
    }

    pub fn apply(&mut self, item: Item, drop: Drop) {
        // A pinned panel never moves; a pinned bar keeps its edge and its span.
        if self.is_pinned(item) || (self.is_pinned(Item::Bar) && !matches!(drop, Drop::Column(_) | Drop::Stack(..) | Drop::SwapStack)) {
            return;
        }
        let before = self.clone();
        match drop {
            Drop::Bar(pos) => self.bar = pos,
            Drop::BarBetween(pos, a, b) => {
                self.bar = pos;
                self.eaters = self.columns.iter().copied().filter(|i| *i != a && *i != b).collect();
                self.normalize();
            }
            Drop::BarUnder(pos, under) => {
                self.bar = pos;
                self.eaters = self.columns.iter().copied().filter(|i| *i != under).collect();
            }
            Drop::Stack(onto, on_top) => {
                self.stack(item, onto, on_top);
            }
            Drop::SwapStack => {
                self.swap_stack(item);
            }
            Drop::Column(index) => {
                self.unstack(item);
                if let Some(from) = self.columns.iter().position(|i| *i == item) {
                    let before_cols = self.columns.clone();
                    self.columns.remove(from);
                    self.columns.insert(index.min(self.columns.len()), item);
                    self.keep_pinned_places(&before_cols);
                    self.normalize();
                }
            }
        }
        // Whatever the drop did, a pinned panel that was under the bar's row still is not, and a
        // pinned bar keeps exactly the span it had (reordering panels can change who may eat).
        let swallowed = self.pinned.iter().any(|p| *p != Item::Bar && before.eats(*p) && !self.eats(*p));
        if swallowed || (self.is_pinned(Item::Bar) && self.eaters != before.eaters) {
            *self = before;
        }
    }

    /// After a panel was moved, put every pinned panel back in the place it had in `before`;
    /// the others fill the remaining places in their new order.
    fn keep_pinned_places(&mut self, before: &[Item]) {
        let mut movable = self.columns.iter().copied().filter(|i| !self.pinned.contains(i)).collect::<Vec<_>>().into_iter();
        let rebuilt: Option<Vec<Item>> = before.iter().map(|&was| if self.pinned.contains(&was) { Some(was) } else { movable.next() }).collect();
        if let Some(cols) = rebuilt {
            self.columns = cols;
        }
    }

    /// First and last column index under the bar (the ones that do not eat it).
    /// Would the bar be too narrow for its controls over these columns? (Only the fixed-width
    /// panels can be that narrow: with the page under it the bar is wide enough.)
    fn run_too_narrow(&self, lo: usize, hi: usize) -> bool {
        let cols = &self.columns[lo..=hi];
        !cols.contains(&Item::Middle) && cols.iter().map(|i| self.fixed_width(*i).unwrap_or(0.0)).sum::<f32>() < crate::size::BAR_MIN_W
    }

    /// Make the panels under the bar at least as wide as the bar's controls need (only matters
    /// when the bar is under panels alone, without the page): the last of them grows.
    fn widen_run(&mut self) {
        let Some((lo, hi)) = self.run() else { return };
        if !self.run_too_narrow(lo, hi) {
            return;
        }
        let have: f32 = self.columns[lo..=hi].iter().map(|i| self.fixed_width(*i).unwrap_or(0.0)).sum();
        let deficit = crate::size::BAR_MIN_W - have;
        let Some(item) = self.columns[lo..=hi].iter().rev().copied().find(|i| self.fixed_width(*i).is_some()) else { return };
        let width = self.fixed_width(item).unwrap_or(0.0) + deficit;
        match item {
            Item::Sidebar => self.sidebar_w = width,
            Item::Queue => self.queue_w = width,
            Item::Lyrics => self.lyrics_w = width,
            Item::Visualizer => self.visualizer_w = width,
            Item::Equalizer => self.equalizer_w = width,
            Item::Chat => self.chat_w = width,
            _ => {}
        }
    }

    fn run(&self) -> Option<(usize, usize)> {
        let idx: Vec<usize> = (0..self.columns.len()).filter(|&i| !self.eats(self.columns[i])).collect();
        Some((*idx.first()?, *idx.last()?))
    }

    /// The bar eats the neighbouring panel on that side: it now spans that column too.
    pub fn bar_extend(&mut self, dir: Dir) -> bool {
        let Some((lo, hi)) = self.run() else { return false };
        let next = match dir {
            Dir::Left => lo.checked_sub(1),
            Dir::Right => Some(hi + 1).filter(|&k| k < self.columns.len()),
            _ => None,
        };
        let Some(k) = next else { return false };
        let item = self.columns[k];
        if self.is_pinned(item) {
            return false; // the bar may not swallow a pinned panel
        }
        self.eaters.retain(|i| *i != item);
        true
    }

    pub fn can_bar_shrink(&self, dir: Dir) -> bool {
        self.clone().bar_shrink(dir)
    }

    pub fn can_bar_extend(&self, dir: Dir) -> bool {
        self.clone().bar_extend(dir)
    }

    /// The reverse: the outermost panel on that side takes its column back.
    pub fn bar_shrink(&mut self, dir: Dir) -> bool {
        let Some((lo, hi)) = self.run() else { return false };
        if lo == hi {
            return false;
        }
        let item = match dir {
            Dir::Left => self.columns[lo],
            Dir::Right => self.columns[hi],
            _ => return false,
        };
        if self.is_pinned(Item::Bar) {
            return false; // a panel may not swallow the pinned bar
        }
        self.eaters.push(item);
        // The bar keeps room for its controls: the panel it is left under grows to that width.
        self.widen_run();
        true
    }

    /// Drag one end of the bar to `x`: it grows over, or gives back, whole columns.
    pub fn bar_span_to(&mut self, dir: Dir, x: f32, window: Size, g: f32) -> bool {
        let mut changed = false;
        for _ in 0..=self.columns.len() {
            let Some((lo, hi)) = self.run() else { break };
            let geo = self.geometry(window, g);
            let centre = |k: usize| geo.columns.iter().find(|(i, _)| *i == self.columns[k]).map_or(0.0, |(_, r)| r.center_x());
            let step = match dir {
                Dir::Right if hi + 1 < self.columns.len() && x > centre(hi + 1) => self.bar_extend(dir),
                Dir::Right if hi > lo && x < centre(hi) => self.bar_shrink(dir),
                Dir::Left if lo > 0 && x < centre(lo - 1) => self.bar_extend(dir),
                Dir::Left if hi > lo && x > centre(lo) => self.bar_shrink(dir),
                _ => false,
            };
            if !step {
                break;
            }
            changed = true;
        }
        changed
    }

    /// The section next to `from` in direction `dir`, by where they actually are.
    pub fn neighbor(&self, from: Item, dir: Dir, window: Size) -> Option<Item> {
        let geo = self.geometry(window, crate::EDIT_GAP);
        let mut all = geo.columns;
        if self.bar_on {
            all.push((Item::Bar, geo.bar));
        }
        let c = all.iter().find(|(i, _)| *i == from)?.1.center();
        all.iter()
            .filter(|(i, _)| *i != from)
            .filter_map(|(i, r)| {
                let p = r.center();
                let (along, across) = match dir {
                    Dir::Right => (p.x - c.x, p.y - c.y),
                    Dir::Left => (c.x - p.x, p.y - c.y),
                    Dir::Down => (p.y - c.y, p.x - c.x),
                    Dir::Up => (c.y - p.y, p.x - c.x),
                };
                (along > 1.0).then_some((*i, along + 2.0 * across.abs()))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// Move `item` one step in `dir` (the keyboard version of dragging it).
    /// Returns false if it is already as far as it can go.
    pub fn move_item(&mut self, item: Item, dir: Dir) -> bool {
        if self.is_pinned(item) || self.is_stacked(item) {
            return false;
        }
        let before = self.clone();
        let single_parent = self.columns.len() > 1 && self.eaters.len() + 1 == self.columns.len();
        match (item, dir) {
            (Item::Bar, Dir::Up) => self.apply(item, Drop::Bar(BarPos::Top)),
            (Item::Bar, Dir::Down) => self.apply(item, Drop::Bar(BarPos::Bottom)),
            (Item::Bar, Dir::Left | Dir::Right) if !self.eaters.is_empty() && !single_parent => {
                // Spanning several columns: pull in to just the outermost one on that side.
                let (lo, hi) = self.run().unwrap_or((0, 0));
                let k = if dir == Dir::Left { lo } else { hi };
                self.apply(item, Drop::BarUnder(self.bar, self.columns[k]));
            }
            (Item::Bar, Dir::Left | Dir::Right) if single_parent => {
                let at = self.columns.iter().position(|i| !self.eats(*i)).unwrap_or(0);
                let to = if dir == Dir::Left { at.checked_sub(1) } else { Some(at + 1).filter(|&k| k < self.columns.len()) };
                if let Some(k) = to {
                    self.apply(item, Drop::BarUnder(self.bar, self.columns[k]));
                }
            }
            (Item::Bar, _) => {}
            (_, Dir::Left | Dir::Right) => {
                if let Some(i) = self.columns.iter().position(|c| *c == item) {
                    let to = if dir == Dir::Left { i.checked_sub(1) } else { Some(i + 1).filter(|&k| k < self.columns.len()) };
                    if let Some(k) = to {
                        self.apply(item, Drop::Column(k));
                    }
                }
            }
            // Up/Down: a panel goes to the edge the bar is on, which sends the bar to the other one.
            (_, Dir::Up) if self.bar == BarPos::Top => self.apply(item, Drop::Bar(BarPos::Bottom)),
            (_, Dir::Down) if self.bar == BarPos::Bottom => self.apply(item, Drop::Bar(BarPos::Top)),
            _ => {}
        }
        *self != before
    }

    /// The rectangle `item` will occupy after `drop`, in edit-mode geometry
    /// (an `EDIT_GAP` margin around the window and between sections).
    pub fn drop_rect(&self, item: Item, drop: Drop, window: Size) -> Rectangle {
        let g = crate::EDIT_GAP;
        let mut after = self.clone();
        after.apply(item, drop);
        let geo = after.geometry(window, g);
        if item == Item::Bar {
            return geo.bar;
        }
        let r = geo.columns.into_iter().find(|(i, _)| *i == item).map_or(Rectangle::new(Point::ORIGIN, Size::ZERO), |(_, r)| r);
        // A panel that is the bar's only parent moves as one block with the bar:
        // show the whole column, bar included.
        if after.bar_on && after.columns.len() > 1 && after.eaters.len() + 1 == after.columns.len() && !after.eats(item) {
            return Rectangle::new(Point::new(r.x, g + after.top_inset), Size::new(r.width, (window.height - 2.0 * g - after.top_inset).max(0.0)));
        }
        r
    }
}

/// `room` split in proportion to `want`, no part below its `least`; in proportion alone when the minimums do not fit.
fn share_width(want: &[f32], least: &[f32], room: f32) -> Vec<f32> {
    let total: f32 = want.iter().sum();
    if least.iter().sum::<f32>() > room {
        return want.iter().map(|w| w * room / total).collect();
    }
    let mut held = vec![false; want.len()];
    loop {
        let left = room - held.iter().zip(least).filter(|(h, _)| **h).map(|(_, l)| l).sum::<f32>();
        let free: f32 = held.iter().zip(want).filter(|(h, _)| !**h).map(|(_, w)| w).sum();
        let ratio = left / free;
        let mut more = false;
        for ((held, want), least) in held.iter_mut().zip(want).zip(least) {
            if !*held && want * ratio < *least {
                (*held, more) = (true, true);
            }
        }
        if !more {
            return held.iter().zip(want).zip(least).map(|((h, w), l)| if *h { *l } else { w * ratio }).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn without_a_page_no_widget_goes_below_its_minimum_and_one_is_put_away_when_they_cannot_all_stand() {
        let mut l = Layout::default();
        l.remove(Item::Middle);
        l.add(Item::Lyrics);
        l.stacks.clear();
        l.columns = vec![Item::Sidebar, Item::Queue, Item::Lyrics];
        l.queue_w = 600.0;
        let window = Size::new(900.0, 700.0);
        let g = l.geometry(window, 0.0);
        for (item, r) in &g.columns {
            assert!(r.width + 0.5 >= item.min_width().unwrap(), "{item:?} {}", r.width);
        }
        assert!((g.columns.iter().map(|(_, r)| r.width).sum::<f32>() - 900.0).abs() < 1.0);
        // Four cannot: one is put away.
        l.columns.push(Item::Chat);
        let (shown, away) = l.fitted(window);
        assert_eq!(away, vec![Item::Chat]);
        assert!(!shown.has(Item::Chat));
    }

    #[test]
    fn a_stack_of_queue_and_equalizer_keeps_each_minimum_when_it_can_and_shares_in_proportion_when_it_cannot() {
        let mut l = Layout::default();
        assert!(l.add(Item::Equalizer));
        let stacked = |l: &Layout| l.stacks.iter().find(|s| s.host == Item::Queue || s.other == Item::Queue).cloned();
        let Some(s) = stacked(&l) else { return };
        let (first, second) = if s.other_on_top { (s.other, s.host) } else { (s.host, s.other) };
        for h in [1400.0_f32, 900.0, 700.0, 560.0, 400.0, 300.0] {
            let g = l.geometry(Size::new(1920.0, h), 0.0);
            let (a, b) = (g.columns.iter().find(|(i, _)| *i == first).unwrap().1, g.columns.iter().find(|(i, _)| *i == second).unwrap().1);
            assert!(a.height >= 0.0 && b.height >= 0.0, "{h}");
            let room = a.height + b.height;
            if room >= first.min_height() + second.min_height() {
                assert!(a.height + 0.5 >= first.min_height() && b.height + 0.5 >= second.min_height(), "{h}: {} {}", a.height, b.height);
            } else if room > 0.0 {
                // Too short for both: they share what there is in the ratio of their minimums.
                let want = first.min_height() / (first.min_height() + second.min_height());
                assert!((a.height / room - want).abs() < 0.01, "{h}: {} of {room}", a.height);
            }
        }
    }

    /// The window sizes the layout must hold at (the debug switcher's list, in the size the app draws at).
    const SIZES: [(f32, f32); 7] = [(900.0, 520.0), (900.0, 560.0), (1000.0, 600.0), (1280.0, 720.0), (1920.0, 1080.0), (2560.0, 1080.0), (900.0, 1400.0)];

    /// Add `item` the way the app does: not when it would squeeze the Page below its minimum at the smallest window.
    fn guarded_add(l: &mut Layout, item: Item) {
        let mut trial = l.clone();
        if !trial.add(item) {
            return;
        }
        let page = trial.geometry(Size::new(crate::size::MIN_WINDOW_W, crate::size::MIN_WINDOW_H), 0.0).columns.iter().find(|(i, _)| *i == Item::Middle).map(|(_, r)| r.width);
        if page.is_some_and(|w| w + 0.5 >= crate::size::PAGE_MIN_W) {
            *l = trial;
        }
    }

    fn layouts() -> Vec<Layout> {
        let mut all = vec![Layout::default()];
        // Everything that can be added, one at a time and in sequence (stacks form by themselves).
        for item in Item::ALL {
            let mut l = Layout::default();
            guarded_add(&mut l, item);
            all.push(l);
        }
        let mut full = Layout::default();
        for item in Item::ALL {
            guarded_add(&mut full, item);
        }
        all.push(full);
        all
    }

    #[test]
    fn every_layout_stays_inside_every_window_and_halves_keep_their_minimum() {
        for (w, h) in SIZES {
            for mut l in layouts() {
                let win = Size::new(w, h);
                l.fit_to_window(win);
                for gap in [0.0, crate::size::EDIT_GAP] {
                    let g = l.geometry(win, gap);
                    for (item, r) in &g.columns {
                        assert!(r.x.is_finite() && r.y.is_finite() && r.width.is_finite() && r.height.is_finite(), "{item:?} at {w}x{h}");
                        assert!(r.width >= 0.0 && r.height >= 0.0, "{item:?} negative at {w}x{h}: {r:?}");
                        assert!(r.x + r.width <= w + 0.5, "{item:?} runs off the right edge at {w}x{h}: {r:?}");
                    }
                    assert!(g.bar.width >= 0.0 && g.bar.height >= 0.0 && g.bar.width <= w + 0.5, "bar at {w}x{h}: {:?}", g.bar);
                    // The Page keeps its minimum width whenever the layout can give it.
                    if let Some((_, page)) = g.columns.iter().find(|(i, _)| *i == Item::Middle) {
                        let wanted: f32 = l.columns.iter().filter_map(|c| l.fixed_width(*c)).sum();
                        if wanted + crate::size::PAGE_MIN_W <= w {
                            assert!(page.width + 0.5 >= crate::size::PAGE_MIN_W, "Page {} at {w}x{h} for {:?}", page.width, l.columns);
                        }
                    }
                    // Two widgets of one stack: each gets its widget's own minimum when the panel is tall enough for both.
                    for s in &l.stacks {
                        let (a, b) = if s.other_on_top { (s.other, s.host) } else { (s.host, s.other) };
                        let (ra, rb) = (
                            g.columns.iter().find(|(i, _)| *i == a).map(|(_, r)| *r),
                            g.columns.iter().find(|(i, _)| *i == b).map(|(_, r)| *r),
                        );
                        if let (Some(ra), Some(rb)) = (ra, rb) {
                            let extra = if gap > 0.0 { crate::size::EDIT_TAG_H + crate::size::EDIT_CONTROLS_H } else { 0.0 };
                            let room = ra.height + rb.height;
                            if room >= a.min_height() + b.min_height() + 2.0 * extra {
                                assert!(ra.height + 0.5 >= a.min_height() + extra && rb.height + 0.5 >= b.min_height() + extra, "{a:?}/{b:?} at {w}x{h}: {} and {}", ra.height, rb.height);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn minimum_heights_are_at_least_the_common_floor() {
        for item in Item::ALL {
            assert!(item.min_height() >= crate::size::STACK_MIN_H, "{item:?}");
        }
    }

    use super::*;

    const WIN: Size = Size { width: 1280.0, height: 800.0 };

    fn at(x: f32, y: f32) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn bar_goes_to_nearest_edge() {
        let l = Layout::default();
        assert_eq!(l.drop_for(Item::Bar, at(600.0, 100.0), WIN), Some(Drop::Bar(BarPos::Top)));
        assert_eq!(l.drop_for(Item::Bar, at(600.0, 700.0), WIN), Some(Drop::Bar(BarPos::Bottom)));
    }

    #[test]
    fn dragging_queue_to_far_left_puts_it_first() {
        let mut l = Layout::default();
        let d = l.drop_for(Item::Queue, at(5.0, 300.0), WIN).unwrap();
        assert_eq!(d, Drop::Column(0));
        l.apply(Item::Queue, d);
        assert_eq!(l.columns, vec![Item::Queue, Item::Sidebar, Item::Middle]);
    }

    #[test]
    fn dragging_sidebar_to_far_right_puts_it_last() {
        let mut l = Layout::default();
        let d = l.drop_for(Item::Sidebar, at(1270.0, 300.0), WIN).unwrap();
        l.apply(Item::Sidebar, d);
        assert_eq!(l.columns, vec![Item::Middle, Item::Queue, Item::Sidebar]);
    }

    #[test]
    fn dropping_in_place_changes_nothing() {
        let mut l = Layout::default();
        // The page is the wide centre panel; dropping it near the middle keeps the order.
        let d = l.drop_for(Item::Middle, at(640.0, 300.0), WIN).unwrap();
        l.apply(Item::Middle, d);
        assert_eq!(l.columns, vec![Item::Sidebar, Item::Middle, Item::Queue]);
    }

    #[test]
    fn drop_box_matches_where_the_panel_will_sit() {
        let l = Layout::default();
        // Queue first: starts at the left margin, keeps its width, spans the band above the bar.
        let r = l.drop_rect(Item::Queue, Drop::Column(0), WIN);
        assert_eq!((r.x, r.width), (crate::EDIT_GAP, crate::QUEUE_W));
        assert_eq!((r.y, r.height), (crate::EDIT_GAP, 800.0 - 2.0 * crate::EDIT_GAP - BAR_DEFAULT - Layout::bar_extra(crate::EDIT_GAP) - crate::EDIT_GAP));
        // Queue in the middle: after the sidebar and one gap.
        let r = l.drop_rect(Item::Queue, Drop::Column(1), WIN);
        assert_eq!(r.x, crate::EDIT_GAP + crate::SIDEBAR_W + crate::EDIT_GAP);
        // Unchanged: flush with the right margin.
        let r = l.drop_rect(Item::Queue, Drop::Column(2), WIN);
        assert_eq!(r.x + r.width, 1280.0 - crate::EDIT_GAP);
        // Bar on top pushes the band down; the bar box sits at the top margin.
        let mut t = l.clone();
        t.apply(Item::Bar, Drop::Bar(BarPos::Top));
        assert_eq!(t.drop_rect(Item::Queue, Drop::Column(2), WIN).y, crate::EDIT_GAP + BAR_DEFAULT + Layout::bar_extra(crate::EDIT_GAP) + crate::EDIT_GAP);
        let b = l.drop_rect(Item::Bar, Drop::Bar(BarPos::Top), WIN);
        assert_eq!((b.y, b.height, b.width), (crate::EDIT_GAP, BAR_DEFAULT + Layout::bar_extra(crate::EDIT_GAP), 1280.0 - 2.0 * crate::EDIT_GAP));
    }

    #[test]
    fn a_pinned_panel_keeps_its_place_and_the_others_move_around_it() {
        let mut l = Layout::default(); // Sidebar Middle Queue
        assert!(l.toggle_pin(Item::Sidebar));
        l.apply(Item::Queue, Drop::Column(0));
        assert_eq!(l.columns, [Item::Sidebar, Item::Queue, Item::Middle], "the sidebar stayed first");
        // A pinned panel cannot be moved, by dragging or by key.
        l.apply(Item::Sidebar, Drop::Column(2));
        assert!(!l.move_item(Item::Sidebar, Dir::Right));
        assert_eq!(l.columns, [Item::Sidebar, Item::Queue, Item::Middle]);
        // Deleting a panel or resetting the layout drops its pin.
        let mut m = l.clone();
        assert!(m.remove(Item::Sidebar) && !m.is_pinned(Item::Sidebar));
        assert!(l.reset() && l.pinned.is_empty());
    }

    #[test]
    fn a_pinned_section_is_never_the_one_that_gets_eaten() {
        // The page can be pinned like any panel; a section that is not there cannot.
        let mut l = Layout::default();
        assert!(l.can_pin(Item::Middle) && !Layout { columns: vec![Item::Sidebar], ..Layout::default() }.can_pin(Item::Middle));
        // A pinned queue cannot be swallowed by the bar (it keeps eating the bar's row).
        assert!(l.toggle_eat(Item::Queue));
        assert!(l.toggle_pin(Item::Queue));
        assert!(!l.toggle_eat(Item::Queue), "it cannot stop eating, which would let the bar take its column");
        assert!(!l.can_bar_extend(Dir::Right));
        // A pinned bar cannot be swallowed by a panel.
        let mut m = Layout::default();
        assert!(m.toggle_pin(Item::Bar));
        assert!(!m.toggle_eat(Item::Sidebar));
        assert!(!m.bar_shrink(Dir::Right));
        // And a pinned bar does not move to the other edge either.
        m.apply(Item::Bar, Drop::Bar(BarPos::Top));
        assert_eq!(m.bar, BarPos::Bottom);
    }

    #[test]
    fn dragging_a_panel_never_changes_the_span_of_a_pinned_bar() {
        let mut l = Layout::default(); // Sidebar Middle Queue
        assert!(l.toggle_eat(Item::Sidebar)); // the sidebar runs over the bar's row
        let span = l.eaters.clone();
        assert!(l.toggle_pin(Item::Bar));
        // Moving the queue to the front would leave the sidebar cut off from the edge, which
        // used to widen the bar to every column.
        l.apply(Item::Queue, Drop::Column(0));
        assert_eq!(l.eaters, span);
        assert_eq!(l.columns, [Item::Sidebar, Item::Middle, Item::Queue], "the move was refused");
    }

    #[test]
    fn panels_take_the_room_of_a_deleted_page() {
        let mut l = Layout::default();
        assert!(l.remove(Item::Middle));
        assert!(!l.has_fill_column());
        for g in [0.0, 8.0] {
            let cols = l.geometry(WIN, g).columns;
            assert_eq!(cols.len(), 2);
            let (first, last) = (cols[0].1, cols[1].1);
            assert!((first.x - g).abs() < 0.01, "starts at the margin");
            assert!((last.x + last.width - (WIN.width - g)).abs() < 0.01, "ends at the other margin: {last:?}");
            assert!((last.x - (first.x + first.width) - g).abs() < 0.01, "only the gap between them");
        }
        // They keep their proportions.
        let cols = l.geometry(WIN, 0.0).columns;
        let ratio = |a: f32, b: f32| (a / b - l.sidebar_w / l.queue_w).abs() < 0.001;
        assert!(ratio(cols[0].1.width, cols[1].1.width));
    }

    #[test]
    fn bar_height_is_clamped_and_shrinks_the_band() {
        let mut l = Layout::default();
        l.set_bar_h(10.0, WIN);
        assert_eq!(l.bar_h, BAR_MIN);
        l.set_bar_h(5000.0, WIN);
        assert_eq!(l.bar_h, crate::ui::theme::size::BAR_MAX);
        l.set_bar_h(140.0, WIN);
        let q = l.drop_rect(Item::Queue, Drop::Column(2), WIN);
        assert_eq!(q.height, 800.0 - 2.0 * crate::EDIT_GAP - 140.0 - Layout::bar_extra(crate::EDIT_GAP) - crate::EDIT_GAP);
    }

    #[test]
    fn edge_panels_can_eat_the_bar() {
        let mut l = Layout::default();
        assert!(l.toggle_eat(Item::Queue));
        let g = l.geometry(WIN, 8.0);
        let q = g.columns.iter().find(|(i, _)| *i == Item::Queue).unwrap().1;
        assert_eq!((q.y, q.height), (8.0, 800.0 - 16.0)); // full height, over the bar's row
        assert_eq!(g.bar.x, 8.0);
        assert_eq!(g.bar.x + g.bar.width, q.x - 8.0); // the bar stops where the queue starts
        assert_eq!(g.bar.y + g.bar.height, 800.0 - 8.0); // still at the bottom edge
        let m = g.columns.iter().find(|(i, _)| *i == Item::Middle).unwrap().1;
        assert_eq!(m.height, 800.0 - 16.0 - BAR_DEFAULT - Layout::bar_extra(8.0) - 8.0);
    }

    #[test]
    fn eating_works_with_the_bar_on_top() {
        let mut l = Layout::default();
        l.apply(Item::Bar, Drop::Bar(BarPos::Top));
        l.toggle_eat(Item::Sidebar);
        let g = l.geometry(WIN, 8.0);
        assert_eq!(g.bar.y, 8.0);
        assert_eq!(g.bar.x, 8.0 + crate::SIDEBAR_W + 8.0);
        let s = g.columns[0].1;
        assert_eq!((s.y, s.height), (8.0, 784.0));
    }

    #[test]
    fn a_middle_panel_cannot_eat_and_nothing_can_eat_everything() {
        let mut l = Layout::default();
        assert!(!l.toggle_eat(Item::Middle)); // sidebar and queue are not eating
        assert!(l.toggle_eat(Item::Sidebar));
        assert!(l.toggle_eat(Item::Queue));
        assert!(!l.toggle_eat(Item::Middle)); // would leave no bar
        // With the sidebar eating, the page next to it can eat too once the queue stops.
        assert!(l.toggle_eat(Item::Queue));
        assert!(l.toggle_eat(Item::Middle));
        assert_eq!(l.eaters.len(), 2);
    }

    #[test]
    fn moving_a_panel_drops_eating_that_no_longer_reaches_an_edge() {
        let mut l = Layout::default();
        l.toggle_eat(Item::Queue);
        l.apply(Item::Queue, Drop::Column(1)); // now [Sidebar, Queue, Middle]
        assert!(l.eaters.is_empty());
        l.toggle_eat(Item::Sidebar);
        l.apply(Item::Middle, Drop::Column(0)); // [Middle, Sidebar, Queue]: sidebar is no longer at the edge
        assert!(l.eaters.is_empty());
    }

    #[test]
    fn a_stack_with_a_wide_partner_survives_a_small_window() {
        let mut l = Layout::default();
        l.add(Item::Chat);
        assert!(l.stack(Item::Chat, Item::Sidebar, false));
        l.sidebar_w = 600.0;
        l.queue_w = 700.0;
        for w in [1900.0, 900.0, 1500.0, 900.0] {
            let win = Size::new(w, 560.0);
            l.fit_to_window(win);
            l.set_panel_w(Item::Sidebar, 40.0, win);
            let _ = l.geometry(win, 0.0);
        }
    }

    #[test]
    fn a_smaller_window_narrows_the_panels_so_the_page_keeps_its_minimum() {
        // Wide panels, from a full-screen window.
        let mut l = Layout { sidebar_w: 330.0, queue_w: 840.0, ..Layout::default() };
        let small = Size::new(1100.0, 700.0);
        assert!(l.fit_to_window(small));
        let page = l.geometry(small, 0.0).columns.iter().find(|(i, _)| *i == Item::Middle).map(|(_, r)| r.width).unwrap();
        assert!(page >= crate::PAGE_MIN_W - 0.5, "page is {page}");
        assert!(!l.fit_to_window(small)); // nothing more to do
        assert!(l.queue_w >= Item::Queue.min_width().unwrap());
    }

    #[test]
    fn dropping_a_panel_on_the_bar_swaps_their_edges() {
        let mut l = Layout::default();
        let d = l.drop_for(Item::Middle, at(600.0, 760.0), WIN).unwrap(); // over the bottom bar
        assert_eq!(d, Drop::Bar(BarPos::Top));
        l.apply(Item::Middle, d);
        assert_eq!(l.bar, BarPos::Top);
        // And back: now the bar is on top, so dropping on it sends it to the bottom.
        assert_eq!(l.drop_for(Item::Queue, at(600.0, 40.0), WIN), Some(Drop::Bar(BarPos::Bottom)));
    }

    #[test]
    fn panels_widen_but_never_below_their_minimum() {
        let mut l = Layout::default();
        l.set_panel_w(Item::Queue, 100.0, WIN);
        assert_eq!(l.queue_w, crate::QUEUE_W);
        l.set_panel_w(Item::Sidebar, 300.0, WIN);
        assert_eq!(l.sidebar_w, 300.0);
        l.set_panel_w(Item::Sidebar, 5000.0, WIN);
        // The page always keeps its minimum width.
        assert_eq!(l.sidebar_w, 1280.0 - crate::EDIT_GAP * 4.0 - crate::QUEUE_W - crate::PAGE_MIN_W);
        let g = l.geometry(WIN, crate::EDIT_GAP);
        assert!(g.columns[1].1.width >= crate::PAGE_MIN_W - 0.01);
    }

    #[test]
    fn a_single_column_bar_can_move_under_another_column() {
        let mut l = Layout::default();
        l.toggle_eat(Item::Middle.min_width().map_or(Item::Queue, |_| Item::Queue));
        l.toggle_eat(Item::Sidebar); // bar now only under the page
        assert_eq!(l.eaters.len(), 2);
        let d = l.drop_for(Item::Bar, at(1200.0, 750.0), WIN).unwrap();
        assert_eq!(d, Drop::BarUnder(BarPos::Bottom, Item::Queue));
        l.apply(Item::Bar, d);
        let g = l.geometry(WIN, 8.0);
        assert_eq!((g.bar.x, g.bar.width), (g.columns[2].1.x, crate::QUEUE_W)); // inherits the queue's width
        assert!(l.eats(Item::Sidebar) && l.eats(Item::Middle) && !l.eats(Item::Queue));
        // A full-width bar still just snaps to an edge.
        let full = Layout::default();
        assert_eq!(full.drop_for(Item::Bar, at(1200.0, 750.0), WIN), Some(Drop::Bar(BarPos::Bottom)));
    }

    #[test]
    fn the_bars_only_parent_shows_its_whole_column() {
        let mut l = Layout::default();
        l.toggle_eat(Item::Sidebar);
        l.toggle_eat(Item::Middle);
        let r = l.drop_rect(Item::Queue, Drop::Column(2), WIN);
        assert_eq!((r.y, r.height), (crate::EDIT_GAP, 800.0 - 2.0 * crate::EDIT_GAP)); // panel and bar together
    }

    #[test]
    fn keyboard_selection_follows_the_screen() {
        let l = Layout::default();
        assert_eq!(l.neighbor(Item::Sidebar, Dir::Right, WIN), Some(Item::Middle));
        assert_eq!(l.neighbor(Item::Queue, Dir::Right, WIN), None);
        assert_eq!(l.neighbor(Item::Middle, Dir::Left, WIN), Some(Item::Sidebar));
        assert_eq!(l.neighbor(Item::Middle, Dir::Down, WIN), Some(Item::Bar));
        assert_eq!(l.neighbor(Item::Bar, Dir::Up, WIN), Some(Item::Middle));
        assert_eq!(l.neighbor(Item::Bar, Dir::Down, WIN), None);
    }

    #[test]
    fn keyboard_moves_match_dragging() {
        let mut l = Layout::default();
        assert!(l.move_item(Item::Queue, Dir::Left));
        assert_eq!(l.columns, vec![Item::Sidebar, Item::Queue, Item::Middle]);
        assert!(!l.move_item(Item::Sidebar, Dir::Left)); // already first
        assert!(l.move_item(Item::Bar, Dir::Up));
        assert_eq!(l.bar, BarPos::Top);
        assert!(!l.move_item(Item::Bar, Dir::Up));
        // With the bar on top, a panel moved up takes the top and the bar drops to the bottom.
        assert!(l.move_item(Item::Middle, Dir::Up));
        assert_eq!(l.bar, BarPos::Bottom);
        // A bar under one column steps sideways to the next column.
        let mut l = Layout::default();
        l.toggle_eat(Item::Sidebar);
        l.toggle_eat(Item::Queue);
        assert!(l.move_item(Item::Bar, Dir::Right));
        assert!(l.eats(Item::Middle) && !l.eats(Item::Queue));
    }

    #[test]
    fn the_bar_can_eat_sideways_and_give_back() {
        let mut l = Layout::default();
        l.toggle_eat(Item::Sidebar);
        l.toggle_eat(Item::Queue); // bar only under the page
        assert!(l.can_bar_extend(Dir::Left) && l.can_bar_extend(Dir::Right));
        assert!(l.bar_extend(Dir::Right));
        assert!(!l.eats(Item::Queue) && l.eats(Item::Sidebar));
        assert!(!l.bar_extend(Dir::Right)); // nothing left on that side
        assert!(l.bar_extend(Dir::Left));
        assert!(l.eaters.is_empty());
        assert!(l.bar_shrink(Dir::Left));
        assert!(l.eats(Item::Sidebar));
        assert!(l.bar_shrink(Dir::Right) && !l.bar_shrink(Dir::Right)); // never shrinks to nothing
    }

    #[test]
    fn dragging_a_bar_end_snaps_to_columns() {
        let mut l = Layout::default();
        l.toggle_eat(Item::Sidebar);
        l.toggle_eat(Item::Queue);
        // Drag the right end past the queue's centre, then back to the page's middle.
        assert!(l.bar_span_to(Dir::Right, 1200.0, WIN, 8.0));
        assert!(!l.eats(Item::Queue));
        assert!(l.bar_span_to(Dir::Right, 400.0, WIN, 8.0));
        assert!(l.eats(Item::Queue));
        assert!(!l.eats(Item::Middle));
    }

    #[test]
    fn a_multi_column_bar_can_shrink_to_the_page() {
        let mut l = Layout::default();
        l.toggle_eat(Item::Sidebar); // bar now under page + queue
        let d = l.drop_for(Item::Bar, at(640.0, 760.0), WIN).unwrap();
        assert_eq!(d, Drop::BarUnder(BarPos::Bottom, Item::Middle));
        l.apply(Item::Bar, d);
        assert!(l.eats(Item::Sidebar) && l.eats(Item::Queue) && !l.eats(Item::Middle));
    }

    #[test]
    fn a_bar_between_two_columns_spans_both() {
        let mut l = Layout::default();
        l.toggle_eat(Item::Sidebar);
        l.toggle_eat(Item::Queue); // bar under the page only
        let seam = 8.0 + crate::SIDEBAR_W + 4.0; // between navigation and page
        let d = l.drop_for(Item::Bar, at(seam, 750.0), WIN).unwrap();
        assert_eq!(d, Drop::BarBetween(BarPos::Bottom, Item::Sidebar, Item::Middle));
        l.apply(Item::Bar, d);
        assert!(!l.eats(Item::Sidebar) && !l.eats(Item::Middle) && l.eats(Item::Queue));
    }

    #[test]
    fn sections_can_be_deleted_and_added_back() {
        let mut l = Layout::default();
        assert!(l.remove(Item::Middle));
        assert_eq!(l.columns, vec![Item::Sidebar, Item::Queue]);
        assert!(!l.remove(Item::Middle));
        assert!(l.remove(Item::Bar) && !l.bar_on);
        let g = l.geometry(WIN, 8.0);
        assert_eq!(g.columns[0].1.height, 800.0 - 16.0); // no bar: panels use the full height
        assert!(!l.toggle_eat(Item::Queue));
        assert!(l.add(Item::Middle) && l.add(Item::Bar));
        assert_eq!(l.columns, vec![Item::Sidebar, Item::Middle, Item::Queue]);
        // Removing everything leaves an empty, valid layout.
        for i in Item::ALL {
            l.remove(i);
        }
        assert!(l.columns.is_empty());
        let _ = l.geometry(WIN, 8.0);
    }

    #[test]
    fn a_layout_survives_a_round_trip_through_json() {
        let mut l = Layout::default();
        l.apply(Item::Bar, Drop::Bar(BarPos::Top));
        l.toggle_eat(Item::Queue);
        l.set_panel_w(Item::Sidebar, 280.0, WIN);
        l.top_inset = 52.0; // not saved
        let text = serde_json::to_string(&l).unwrap();
        assert!(!text.contains("top_inset"));
        let back: Layout = serde_json::from_str(&text).unwrap();
        assert_eq!(back, Layout { top_inset: 0.0, ..l });
    }

    #[test]
    fn a_damaged_layout_is_made_safe() {
        let bad = Layout {
            columns: vec![Item::Queue, Item::Queue, Item::Bar, Item::Sidebar],
            eaters: vec![Item::Middle, Item::Queue],
            bar_h: 9999.0,
            sidebar_w: 1.0,
            queue_w: 5000.0,
            ..Layout::default()
        };
        let ok = bad.sanitized(WIN);
        assert_eq!(ok.columns, vec![Item::Queue, Item::Sidebar]);
        assert!(!ok.eats(Item::Middle)); // not in the layout
        assert_eq!(ok.bar_h, Layout::bar_max(WIN));
        assert_eq!(ok.sidebar_w, crate::size::SIDEBAR_ICON_W);
        assert!(ok.queue_w <= ok.panel_max(Item::Queue, WIN));
    }

    #[test]
    fn the_sidebar_is_icon_only_or_at_least_as_wide_as_its_text_needs() {
        let mut l = Layout::default();
        let (icon, text) = (crate::size::SIDEBAR_ICON_W, crate::size::SIDEBAR_MIN_W);
        for w in [0.0, icon, 100.0, text - 1.0] {
            l.set_panel_w(Item::Sidebar, w, WIN);
            assert_eq!(l.sidebar_w, icon, "{w} is past the threshold");
        }
        for w in [text, 208.0, 300.0] {
            l.set_panel_w(Item::Sidebar, w, WIN);
            assert_eq!(l.sidebar_w, w, "{w} keeps its text");
        }
    }

    #[test]
    fn reset_restores_the_default_but_keeps_the_inset() {
        let mut l = Layout { top_inset: 52.0, ..Layout::default() };
        l.remove(Item::Queue);
        l.set_bar_h(200.0, WIN);
        assert!(l.reset());
        assert_eq!(l, Layout { top_inset: 52.0, ..Layout::default() });
        assert!(!l.reset());
    }

    #[test]
    fn a_partys_strip_grows_the_bar_and_is_not_the_users_height() {
        let plain = Layout::default();
        let party = Layout { bar_strip: 24.0, ..plain.clone() };
        let (a, b) = (plain.geometry(WIN, 0.0), party.geometry(WIN, 0.0));
        assert_eq!(b.bar.height, a.bar.height + 24.0);
        assert_eq!(b.bar.y + b.bar.height, a.bar.y + a.bar.height);
        assert_eq!(b.columns[1].1.height, a.columns[1].1.height - 24.0);
        // It is no change of the user's: not saved, not a step of the history, kept by RESET TO DEFAULT.
        assert!(party.same_arrangement(&plain) && party.bar_h == plain.bar_h);
        assert!(!serde_json::to_string(&party).unwrap().contains("bar_strip"));
        let mut l = party.clone();
        l.remove(Item::Queue);
        assert!(l.reset() && l == party);
    }

    #[test]
    fn the_edit_bar_inset_pushes_everything_down() {
        let mut l = Layout { top_inset: 52.0, ..Layout::default() };
        let g = l.geometry(WIN, 8.0);
        assert_eq!(g.columns[1].1.y, 8.0 + 52.0);
        assert_eq!(g.bar.y + g.bar.height, 800.0 - 8.0);
        l.apply(Item::Bar, Drop::Bar(BarPos::Top));
        assert_eq!(l.geometry(WIN, 8.0).bar.y, 60.0);
    }

    #[test]
    fn bar_position_is_independent_of_columns() {
        let mut l = Layout::default();
        l.apply(Item::Bar, Drop::Bar(BarPos::Top));
        l.apply(Item::Queue, Drop::Column(0));
        assert_eq!(l.bar, BarPos::Top);
        assert_eq!(l.columns[0], Item::Queue);
    }

    #[test]
    fn the_panel_under_the_bar_grows_to_the_width_the_bars_controls_need() {
        let mut l = Layout::default(); // sidebar, page, queue; the bar spans all three
        assert!(l.bar_shrink(Dir::Right), "sidebar + page is wide enough");
        assert!(l.bar_shrink(Dir::Right), "the sidebar alone grows instead, so the bar keeps its controls");
        assert_eq!(l.sidebar_w, crate::size::BAR_MIN_W);
        let mut l = Layout::default();
        assert!(l.bar_shrink(Dir::Left), "page + queue");
        assert!(l.bar_shrink(Dir::Left), "the queue alone is 328 px: enough");
    }

    #[test]
    fn outside_edit_mode_the_geometry_has_no_margin_and_no_extra_bar_height() {
        let l = Layout::default();
        let plain = l.geometry(WIN, 0.0);
        assert_eq!(plain.bar.height, l.bar_h);
        let with_gap = l.geometry_with(WIN, 0.0, 1.0);
        assert_eq!(with_gap.bar.height, l.bar_h);
        assert_eq!(with_gap.columns[0].1.x, 0.0);
        let (a, b) = (with_gap.columns[0].1, with_gap.columns[1].1);
        assert_eq!(b.x, a.x + a.width + 1.0);
    }

    fn with_lyrics() -> Layout {
        let mut l = Layout::default();
        l.add(Item::Lyrics);
        l.unstack(Item::Lyrics);
        l
    }

    #[test]
    fn two_side_widgets_can_share_one_panel_and_the_page_cannot_be_stacked() {
        let mut l = with_lyrics();
        assert!(!l.can_stack(Item::Middle, Item::Queue));
        assert!(!l.can_stack(Item::Queue, Item::Bar));
        assert!(l.stack(Item::Lyrics, Item::Queue, false));
        assert_eq!(l.columns, vec![Item::Sidebar, Item::Middle, Item::Queue]);
        assert!(l.has(Item::Lyrics) && l.is_stacked(Item::Lyrics) && l.is_stacked(Item::Queue));
        assert!(!l.can_stack(Item::Sidebar, Item::Queue), "a panel holds two widgets at most");
        let g = l.geometry(WIN, 8.0);
        let queue = g.columns.iter().find(|(i, _)| *i == Item::Queue).unwrap().1;
        let lyrics = g.columns.iter().find(|(i, _)| *i == Item::Lyrics).unwrap().1;
        assert_eq!(queue.width, lyrics.width);
        assert!(queue.y < lyrics.y, "the widget that was dropped below goes below");
        assert!((lyrics.y - (queue.y + queue.height) - 8.0).abs() < 0.01, "one gap between them");
        assert!((queue.height - lyrics.height).abs() < 0.01, "an even split to begin with");
    }

    #[test]
    fn the_split_swap_and_unstack_work_and_widgets_keep_their_sizes() {
        let mut l = with_lyrics();
        l.stack(Item::Lyrics, Item::Queue, true);
        assert!(l.set_split(Item::Lyrics, 0.3));
        let g = l.geometry(WIN, 0.0);
        let top = g.columns.iter().find(|(i, _)| *i == Item::Lyrics).unwrap().1;
        let bottom = g.columns.iter().find(|(i, _)| *i == Item::Queue).unwrap().1;
        assert!(top.height < bottom.height);
        assert!(l.swap_stack(Item::Queue));
        let g = l.geometry(WIN, 0.0);
        let after = g.columns.iter().find(|(i, _)| *i == Item::Lyrics).unwrap().1;
        assert!((after.height - top.height).abs() < 0.01, "swapping moves the widgets, with their sizes");
        assert!(after.y > g.columns.iter().find(|(i, _)| *i == Item::Queue).unwrap().1.y);
        l.set_split(Item::Queue, 0.0);
        assert!(l.stacks[0].split >= SPLIT_MIN);
        assert!(l.unstack(Item::Lyrics));
        assert_eq!(l.columns, vec![Item::Sidebar, Item::Middle, Item::Queue, Item::Lyrics]);
        assert!(l.stacks.is_empty());
    }

    #[test]
    fn deleting_one_of_two_stacked_widgets_leaves_the_other_in_the_panel() {
        let mut l = with_lyrics();
        l.stack(Item::Lyrics, Item::Queue, false);
        assert!(l.remove(Item::Queue));
        assert_eq!(l.columns, vec![Item::Sidebar, Item::Middle, Item::Lyrics]);
        assert!(l.stacks.is_empty() && !l.has(Item::Queue));
        let mut m = with_lyrics();
        m.stack(Item::Lyrics, Item::Queue, false);
        assert!(m.remove(Item::Lyrics));
        assert_eq!(m.columns, vec![Item::Sidebar, Item::Middle, Item::Queue]);
    }

    #[test]
    fn dropping_a_side_widget_on_the_top_or_bottom_of_another_stacks_it() {
        let l = with_lyrics();
        let g = l.geometry(WIN, crate::EDIT_GAP);
        let q = g.columns.iter().find(|(i, _)| *i == Item::Queue).unwrap().1;
        assert_eq!(l.drop_for(Item::Lyrics, at(q.center_x(), q.y + 5.0), WIN), Some(Drop::Stack(Item::Queue, true)));
        assert_eq!(l.drop_for(Item::Sidebar, at(q.center_x(), q.y + q.height - 5.0), WIN), Some(Drop::Stack(Item::Queue, false)));
        assert_eq!(l.drop_for(Item::Sidebar, at(q.center_x(), q.center_y() - 1.0), WIN), Some(Drop::Stack(Item::Queue, true)), "the upper half of the middle goes above");
        assert!(matches!(l.drop_for(Item::Sidebar, at(q.x + 4.0, q.center_y()), WIN), Some(Drop::Column(_))), "near a side it still reorders");
        let mut l2 = l.clone();
        l2.apply(Item::Sidebar, Drop::Stack(Item::Queue, true));
        assert!(l2.is_stacked(Item::Sidebar));
        assert_eq!(l2.columns, vec![Item::Middle, Item::Queue, Item::Lyrics]);
    }

    #[test]
    fn dragging_a_stacked_widget_to_a_column_takes_it_out_of_the_stack() {
        let mut l = with_lyrics();
        l.stack(Item::Lyrics, Item::Queue, false);
        l.apply(Item::Lyrics, Drop::Column(0));
        assert!(l.stacks.is_empty());
        assert_eq!(l.columns[0], Item::Lyrics);
        assert!(l.columns.contains(&Item::Queue));
    }

    #[test]
    fn stacks_are_saved_and_a_damaged_stack_is_dropped_when_loading() {
        let mut l = with_lyrics();
        l.stack(Item::Lyrics, Item::Queue, true);
        let json = serde_json::to_string(&l).unwrap();
        let back: Layout = serde_json::from_str(&json).unwrap();
        assert_eq!(back, l);
        let mut bad = l.clone();
        bad.stacks.push(Stack { host: Item::Middle, other: Item::Bar, other_on_top: false, split: 5.0 });
        bad.stacks[0].split = 9.0;
        let fixed = bad.sanitized(WIN);
        assert_eq!(fixed.stacks.len(), 1);
        assert_eq!(fixed.stacks[0].split, SPLIT_MAX);
    }

    #[test]
    fn loading_a_layout_never_changes_the_width_of_a_stacked_panel() {
        let mut l = with_lyrics();
        l.stack(Item::Lyrics, Item::Queue, false);
        l.queue_w = 400.0;
        l.lyrics_w = 340.0;
        let back = l.clone().sanitized(WIN);
        assert_eq!(back.queue_w, 400.0);
        assert_eq!(back.lyrics_w, 340.0, "the widget in the stack keeps its own saved width for when it leaves");
    }

    #[test]
    fn a_stack_is_refused_when_it_would_change_what_the_bar_spans() {
        let mut l = with_lyrics();
        l.eaters = vec![Item::Sidebar];
        assert!(!l.can_stack(Item::Queue, Item::Sidebar), "one eats the bar's row and the other does not");
        assert!(!l.stack(Item::Queue, Item::Sidebar, true));
        assert!(l.can_stack(Item::Queue, Item::Lyrics));
    }

    #[test]
    fn a_stack_takes_the_wider_minimum_width_of_its_two_widgets() {
        let mut l = with_lyrics();
        l.sidebar_w = crate::size::SIDEBAR_ICON_W;
        assert!(l.stack(Item::Queue, Item::Sidebar, false));
        assert!(l.panel_w(Item::Queue) >= crate::QUEUE_W && l.panel_w(Item::Sidebar) >= crate::QUEUE_W);
    }

    #[test]
    fn a_pinned_widget_is_not_stacked_onto_or_from_and_its_stack_cannot_be_changed() {
        let mut l = with_lyrics();
        l.pinned = vec![Item::Queue];
        assert!(!l.can_stack(Item::Lyrics, Item::Queue));
        assert!(!l.can_stack(Item::Queue, Item::Lyrics));
        let mut m = with_lyrics();
        m.stack(Item::Lyrics, Item::Queue, false);
        m.pinned = vec![Item::Queue];
        assert!(!m.swap_stack(Item::Lyrics) && !m.unstack(Item::Lyrics));
    }

    #[test]
    fn dropping_inside_the_own_stack_does_nothing_and_on_the_partner_swaps() {
        let mut l = with_lyrics();
        l.stack(Item::Lyrics, Item::Queue, false);
        let g = l.geometry(WIN, crate::EDIT_GAP);
        let q = g.columns.iter().find(|(i, _)| *i == Item::Queue).unwrap().1;
        let y = g.columns.iter().find(|(i, _)| *i == Item::Lyrics).unwrap().1;
        assert_eq!(l.drop_for(Item::Lyrics, at(y.center_x(), y.center_y()), WIN), None);
        assert_eq!(l.drop_for(Item::Lyrics, at(q.center_x(), q.center_y()), WIN), Some(Drop::SwapStack));
        l.apply(Item::Lyrics, Drop::SwapStack);
        assert!(l.stack_of(Item::Queue).unwrap().other_on_top);
    }

    #[test]
    fn the_visualizer_is_a_side_widget_that_is_not_in_the_default_layout() {
        let mut l = Layout::default();
        assert!(!l.has(Item::Visualizer) && !l.columns.contains(&Item::Visualizer));
        assert!(l.add(Item::Visualizer));
        assert_eq!(l.columns.last(), Some(&Item::Visualizer));
        assert!(l.stack(Item::Visualizer, Item::Queue, true));
        let old = r#"{"columns":["Sidebar","Middle","Queue"],"bar":"Bottom","bar_h":96.0,"eaters":[],"sidebar_w":208.0,"queue_w":328.0,"bar_on":true}"#;
        let loaded: Layout = serde_json::from_str(old).unwrap();
        assert_eq!(loaded.visualizer_w, crate::size::VISUALIZER_W);
    }

    #[test]
    fn a_stacked_panel_eats_the_bar_as_one() {
        let mut l = with_lyrics();
        l.stack(Item::Lyrics, Item::Queue, false);
        assert!(l.toggle_eat(Item::Lyrics), "either widget of the panel can ask");
        assert!(l.eats(Item::Queue) && l.eats(Item::Lyrics));
    }

    #[test]
    fn dragging_the_same_way_twice_eats_first_and_then_shrinks_from_the_other_side() {
        let mut l = Layout { eaters: vec![Item::Queue], ..Layout::default() };
        assert!(l.bar_extend(Dir::Right), "first: eat the queue's column");
        assert!(!l.bar_extend(Dir::Right), "nothing left to eat that way");
        assert!(l.bar_shrink(Dir::Left), "second: the left edge pulls in");
    }

    #[test]
    fn a_fully_spanned_bar_cannot_eat_but_can_shrink_from_either_side() {
        let l = Layout::default();
        assert!(!l.can_bar_extend(Dir::Left) && !l.can_bar_extend(Dir::Right));
        assert!(l.can_bar_shrink(Dir::Left) && l.can_bar_shrink(Dir::Right));
        let mut s = l.clone();
        assert!(s.bar_shrink(Dir::Right));
        assert!(s.can_bar_extend(Dir::Right), "what it gave back can be eaten again");
    }

    #[test]
    fn lyrics_is_a_widget_of_its_own_that_can_be_added_and_removed() {
        let mut l = Layout::default();
        assert!(!l.has(Item::Lyrics));
        assert!(l.add(Item::Lyrics));
        assert!(l.is_stacked(Item::Lyrics) && l.columns == vec![Item::Sidebar, Item::Middle, Item::Queue], "it starts below the queue");
        assert!(l.stack_of(Item::Lyrics).is_some_and(|s| s.host == Item::Queue && !s.other_on_top));
        assert!(l.fixed_width(Item::Lyrics).is_some());
        let g = l.geometry(WIN, 0.0);
        let r = g.columns.iter().find(|(i, _)| *i == Item::Lyrics).unwrap().1;
        assert_eq!(r.width, l.lyrics_w);
        assert!(l.remove(Item::Lyrics));
        assert!(!l.has(Item::Lyrics));
    }

    #[test]
    fn a_layout_saved_before_the_lyrics_widget_still_reads() {
        let old = r#"{"columns":["Sidebar","Middle","Queue"],"bar":"Bottom","bar_h":96.0,"eaters":[],"sidebar_w":208.0,"queue_w":328.0,"bar_on":true}"#;
        let l: Layout = serde_json::from_str(old).unwrap();
        assert_eq!(l.lyrics_w, crate::size::LYRICS_W);
        assert!(!l.has(Item::Lyrics));
    }

    #[test]
    fn the_chat_widget_can_be_added_stacked_and_saved() {
        let mut l = Layout::default();
        assert!(!l.has(Item::Chat));
        assert!(l.add(Item::Chat));
        assert!(!l.add(Item::Chat), "only once");
        assert_eq!(l.fixed_width(Item::Chat), Some(crate::size::CHAT_W));
        assert!(l.stack(Item::Chat, Item::Sidebar, false));
        let json = serde_json::to_string(&l).unwrap();
        let back: Layout = serde_json::from_str(&json).unwrap();
        assert!(back.has(Item::Chat));
        // A layout saved before the widget existed (no `chat_w`) still loads, with the default width.
        let old = json.replace(",\"chat_w\":328.0", "");
        assert!(!old.contains("chat_w"));
        assert_eq!(serde_json::from_str::<Layout>(&old).unwrap().fixed_width(Item::Chat), Some(crate::size::CHAT_W));
    }

    #[test]
    fn a_layout_saved_with_the_online_activity_widget_gets_the_party_widget() {
        // The Online activity widget is part of the Party widget now: a saved layout that names it still loads, once.
        let mut l = Layout::default();
        l.add(Item::Chat);
        let json = serde_json::to_string(&l).unwrap();
        let old = json.replace("\"Chat\"", "\"Activity\"");
        let back: Layout = serde_json::from_str(&old).unwrap();
        assert!(back.has(Item::Chat));
        let both = json.replace("\"Chat\"]", "\"Activity\",\"Chat\"]");
        let both = serde_json::from_str::<Layout>(&both).unwrap().sanitized(Size::new(1920.0, 1080.0));
        assert_eq!(both.columns.iter().filter(|i| **i == Item::Chat).count(), 1);
    }

    #[test]
    fn a_window_too_small_puts_widgets_away_so_the_page_keeps_its_room() {
        let wide = Size::new(1600.0, 900.0);
        let mut whole = Layout::default();
        whole.add(Item::Chat);
        let (shown, away) = whole.fitted(wide);
        assert!(away.is_empty() && shown.has(Item::Chat));
        let small = Size::new(crate::MIN_WINDOW.0, crate::MIN_WINDOW.1);
        let (shown, away) = whole.fitted(small);
        assert_eq!(away.first(), Some(&Item::Chat));
        assert!(shown.has(Item::Middle) && shown.has(Item::Sidebar) && !shown.has(Item::Chat));
        let page = shown.geometry(small, 0.0).columns.iter().find(|(i, _)| *i == Item::Middle).map(|(_, r)| r.width).unwrap();
        assert!(page >= crate::PAGE_MIN_W - 0.5, "{page}");
        // The layout it was made from is untouched, so a wider window brings everything back.
        assert!(whole.has(Item::Chat));
        // Changed while small (a widget toggled): what was put away still comes back, beside the change.
        let mut changed = shown.clone();
        changed.add(Item::Lyrics);
        let back = changed.with_back(&away);
        assert!(back.has(Item::Chat) && back.has(Item::Lyrics) && away.iter().all(|i| back.has(*i)));
    }
}
