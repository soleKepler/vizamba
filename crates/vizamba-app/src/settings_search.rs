use iced::widget::{column, row};
use vizamba_storage::textmatch;

use super::*;

/// The search field's name for the keyboard.
pub(super) const FIELD: &str = "search-settings";

/// The most results listed.
const MOST: usize = 30;

/// One thing found, and the settings page that has it.
#[derive(Debug, Clone)]
pub(super) struct Hit {
    pub title: String,
    pub category: SettingsCategory,
    pub sub: Option<prefs_view::Sub>,
    /// A shortcut's row, which the page scrolls to.
    pub action: Option<Action>,
}

/// Best first: a match in the name before one only in the line under it.
fn rank(query: &textmatch::Query, title: &str, detail: &str) -> Option<(u8, textmatch::Score)> {
    if let Some(score) = textmatch::score(&textmatch::fold(title), query) {
        return Some((1, score));
    }
    textmatch::score(&textmatch::fold(&format!("{title} {detail}")), query).map(|score| (0, score))
}

impl App {
    /// A settings row says what it is called, while the search is listening.
    pub(super) fn note_setting(&self, title: &str, detail: &str) {
        if let Some(noted) = self.settings_noted.borrow_mut().as_mut() {
            noted.push((title.to_string(), detail.to_string()));
        }
    }

    /// The names of the rows a page draws.
    fn noted_on<'a>(&'a self, page: impl FnOnce(&'a Self) -> Element<'a, Message>) -> Vec<(String, String)> {
        *self.settings_noted.borrow_mut() = Some(Vec::new());
        drop(page(self));
        self.settings_noted.borrow_mut().take().unwrap_or_default()
    }

    pub(super) fn search_settings(&self, typed: &str) -> Vec<Hit> {
        let query = textmatch::Query::new(typed);
        if query.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<((u8, textmatch::Score), Hit)> = Vec::new();
        let mut offer = |title: &str, detail: &str, category: SettingsCategory, sub: Option<prefs_view::Sub>| {
            if let Some(rank) = rank(&query, title, detail) {
                if !found.iter().any(|(_, h)| h.category == category && h.sub == sub && h.title == title) {
                    let action = (category == SettingsCategory::Shortcuts).then(|| Self::shortcut_groups().iter().flat_map(|g| g.actions).find(|a| i18n::tr(a.label()) == title).copied()).flatten();
                    found.push((rank, Hit { title: title.to_string(), category, sub, action }));
                }
            }
        };
        for category in SettingsCategory::ALL {
            if !category.shown() {
                continue;
            }
            offer(category.name(), "", category, None);
            for sub in category.subs() {
                offer(sub.name(), sub.line(), category, Some(*sub));
                for (title, detail) in self.noted_on(|app| app.sub_page(*sub)) {
                    offer(&title, &detail, category, Some(*sub));
                }
            }
            if category.subs().is_empty() && category != SettingsCategory::Changelog {
                for (title, detail) in self.noted_on(|app| app.category_page(category)) {
                    offer(&title, &detail, category, None);
                }
            }
        }
        found.sort_by_key(|(rank, _)| std::cmp::Reverse(*rank));
        found.into_iter().map(|(_, hit)| hit).take(MOST).collect()
    }

    pub(super) fn clear_settings_search(&mut self) {
        self.settings_search.clear();
        self.settings_search_open = false;
        self.settings_found.clear();
    }

    pub(super) fn settings_search_field(&self, width: Length) -> Element<'_, Message> {
        let hint = i18n::tr("Search settings");
        let hint = if let Length::Fixed(w) = width { search_hint(hint, w) } else { hint };
        let field = search_field(hint, &self.settings_search, self.accent, Message::SettingsSearch).id(iced::widget::Id::new(FIELD)).width(Length::Fill);
        let clear: Element<'_, Message> = if self.settings_search.is_empty() && !self.settings_search_open {
            Space::new().into()
        } else {
            container(tip(
                icon_box(if self.settings_search.is_empty() { ph::X } else { ph::BACKSPACE }, icon_size::XS, size::FIELD_H - 2.0 * stroke::HAIRLINE).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press(Message::SettingsSearchClear),
                if self.settings_search.is_empty() { i18n::tr("Close search") } else { i18n::tr("Clear search") },
            ))
            .width(Length::Fill)
            .height(Length::Fixed(size::FIELD_H))
            .padding(stroke::HAIRLINE)
            .align_x(Alignment::End)
            .align_y(iced::alignment::Vertical::Center)
            .into()
        };
        container(stack![field, clear]).width(width).into()
    }

    /// The magnifier on top of an icon-only category list.
    pub(super) fn settings_search_icon(&self) -> Element<'_, Message> {
        let on = self.settings_search_open || !self.settings_search.is_empty();
        tip_at(
            button(container(icon(ph::MAGNIFYING_GLASS, icon_size::M)).width(Length::Fill).align_x(Alignment::Center))
                .width(Length::Fill)
                .padding([space::S, space::XS])
                .style(nav_button(self.accent, on))
                .on_press(if on { Message::SettingsSearchClear } else { Message::SettingsSearchOpen }),
            i18n::tr("Search settings"),
            iced::widget::tooltip::Position::Right,
        )
    }

    /// What was found, each with the page it is on; a click goes there.
    pub(super) fn settings_results(&self) -> Element<'_, Message> {
        if self.settings_found.is_empty() && !self.settings_search.trim().is_empty() {
            let line = i18n::trf("No setting matches “{}”.", &[self.settings_search.trim().to_string()]);
            let clear = self.empty_way(&i18n::upper(i18n::tr("Clear search")), Message::SettingsSearchClear);
            return self.empty_compact(ph::MAGNIFYING_GLASS, i18n::tr("No matches"), &line, clear);
        }
        // Under the category each belongs to, the category with the best match first.
        let mut categories: Vec<SettingsCategory> = Vec::new();
        for hit in &self.settings_found {
            if !categories.contains(&hit.category) {
                categories.push(hit.category);
            }
        }
        let mut list = column![].spacing(space::L);
        for category in categories {
            let mut rows = Vec::new();
            for (at, hit) in self.settings_found.iter().enumerate().filter(|(_, h)| h.category == category) {
                let glyph = hit.sub.map_or_else(|| hit.category.icon(), prefs_view::Sub::icon);
                let mut words = column![text(hit.title.clone()).size(ty::BODY)].spacing(space::XXS).width(Length::Fill);
                if let Some(sub) = hit.sub.filter(|s| s.name() != hit.title) {
                    words = words.push(text(sub.name()).size(ty::CAPTION).color(pal().text_secondary));
                }
                let inside = row![icon(glyph, icon_size::M).color(pal().text_secondary), words, icon(ph::caret_end(), icon_size::S).color(pal().text_muted)].spacing(space::M).align_y(Alignment::Center);
                rows.push(button(inside).width(Length::Fill).padding(BOX_ROW).style(row_button(self.accent, false)).on_press(Message::SettingsFound(at)).into());
            }
            list = list.push(boxed_group(Some(category.name()), rows));
        }
        list.into()
    }
}
