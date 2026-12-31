/// The groups of a menu, top to bottom. An item's place is decided by its group alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// Text fields: Cut, Copy, Paste, Select all.
    Edit,
    /// Play, Play from here, Play next, Add to queue.
    Play,
    /// Add to playlist, Favourite, Download, Rating.
    Library,
    /// Go to the album, Go to the artist, Song info.
    GoTo,
    /// Avoid this song, artist or album.
    Avoid,
    /// Edit Mode menus: Focus, Pin position, Swap places, Unstack, Reset.
    Layout,
    /// Remove and Delete: always last.
    Destructive,
}

/// What choosing an item does.
#[derive(Clone, Debug)]
pub enum Action<M> {
    /// Send this message (the menu closes first).
    Do(M),
    /// The rating row: five stars for this song (`current` is 0 when it has none).
    Rate { song_id: String, current: u8 },
}

#[derive(Clone, Debug)]
pub struct Item<M> {
    pub group: Group,
    /// A Phosphor glyph; the rating row has none.
    pub icon: char,
    pub label: String,
    /// The thing is on (a favourite, kept offline, avoided, pinned): its icon takes the accent.
    pub on: bool,
    /// Only a server can do this: not offered for a song of this device.
    pub server_only: bool,
    /// Only a server that can do this offers it: a Jellyfin server cannot rate, start a radio or make share links.
    pub needs: Option<vizamba_core::subsonic::Feature>,
    pub action: Action<M>,
}

impl<M> Item<M> {
    pub fn new(group: Group, icon: char, label: impl Into<String>, action: M) -> Self {
        Item { group, icon, label: label.into(), on: false, server_only: false, needs: None, action: Action::Do(action) }
    }

    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    pub fn rating(song_id: String, current: u8) -> Self {
        Item { group: Group::Library, icon: ' ', label: crate::i18n::tr("Rating").to_string(), on: false, server_only: true, needs: Some(vizamba_core::subsonic::Feature::Rating), action: Action::Rate { song_id, current } }
    }

    pub fn server_only(mut self) -> Self {
        self.server_only = true;
        self
    }

    pub fn needs(mut self, feature: vizamba_core::subsonic::Feature) -> Self {
        self.needs = Some(feature);
        self
    }
}

/// The menu of a song, album or artist: one of this device's (`local`) is not offered what only a server can do.
pub fn for_song<M>(mut items: Vec<Item<M>>, local: bool) -> Vec<Item<M>> {
    items.retain(|i| !(local && i.server_only));
    items
}

/// The items in menu order: grouped, groups in their fixed order, items keeping the order they
/// were given in inside their group.
pub fn arrange<M>(mut items: Vec<Item<M>>) -> Vec<Vec<Item<M>>> {
    items.sort_by_key(|i| i.group); // stable
    let mut out: Vec<Vec<Item<M>>> = Vec::new();
    for item in items {
        match out.last_mut() {
            Some(last) if last[0].group == item.group => last.push(item),
            _ => out.push(vec![item]),
        }
    }
    out
}

pub fn origin(x: f32, y: f32, w: f32, h: f32, win_w: f32, win_h: f32, margin: f32) -> (f32, f32) {
    let flip = |p: f32, extent: f32, limit: f32| {
        if p + extent + margin <= limit {
            p
        } else if p - extent >= margin {
            p - extent
        } else {
            (limit - extent - margin).max(0.0)
        }
    };
    (flip(x, w, win_w), flip(y, h, win_h))
}

/// The rating after pressing star `n` on a song rated `current`: pressing the rating it already
/// has takes it away (0), so a mis-click is undone with the same click.
pub fn rating_after_press(current: u8, n: u8) -> u8 {
    if n == current || !(1..=5).contains(&n) { 0 } else { n }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(group: Group, label: &str) -> Item<u8> {
        Item::new(group, 'x', label, 0)
    }

    fn labels(groups: &[Vec<Item<u8>>]) -> Vec<Vec<&str>> {
        groups.iter().map(|g| g.iter().map(|i| i.label.as_str()).collect()).collect()
    }

    #[test]
    fn groups_come_in_their_fixed_order_whatever_order_the_items_were_given_in() {
        let items = vec![
            item(Group::Destructive, "Remove"),
            item(Group::GoTo, "Go to the album"),
            item(Group::Play, "Play"),
            item(Group::Avoid, "Avoid"),
            item(Group::Library, "Add to playlist"),
            item(Group::Layout, "Pin"),
        ];
        assert_eq!(
            labels(&arrange(items)),
            vec![vec!["Play"], vec!["Add to playlist"], vec!["Go to the album"], vec!["Avoid"], vec!["Pin"], vec!["Remove"]]
        );
    }

    #[test]
    fn items_keep_their_given_order_inside_a_group_and_empty_groups_leave_no_divider() {
        let items = vec![item(Group::GoTo, "b"), item(Group::Play, "a"), item(Group::GoTo, "c"), item(Group::Destructive, "z")];
        let groups = arrange(items);
        assert_eq!(labels(&groups), vec![vec!["a"], vec!["b", "c"], vec!["z"]]);
        assert!(arrange::<u8>(Vec::new()).is_empty());
    }

    #[test]
    fn a_menu_opens_with_its_corner_on_the_pointer_and_flips_when_it_does_not_fit() {
        let at = |x, y| origin(x, y, 280.0, 400.0, 1000.0, 800.0, 8.0);
        assert_eq!(at(100.0, 100.0), (100.0, 100.0));
        assert_eq!(at(900.0, 100.0), (620.0, 100.0), "to the left of the pointer");
        assert_eq!(at(100.0, 700.0), (100.0, 300.0), "above the pointer");
        assert_eq!(at(900.0, 700.0), (620.0, 300.0));
        // Neither above nor below: kept inside the window.
        assert_eq!(origin(100.0, 300.0, 280.0, 700.0, 1000.0, 800.0, 8.0), (100.0, 92.0));
    }

    #[test]
    fn pressing_the_current_star_clears_the_rating() {
        assert_eq!(rating_after_press(0, 4), 4);
        assert_eq!(rating_after_press(3, 5), 5);
        assert_eq!(rating_after_press(4, 4), 0);
        assert_eq!(rating_after_press(2, 9), 0);
    }

    #[test]
    fn a_local_songs_menu_has_no_server_actions() {
        let items = || vec![item(Group::Play, "Play"), item(Group::Play, "Play on…").server_only(), item(Group::Library, "Add to playlist"), Item::<u8>::rating("local:s:x".into(), 0)];
        assert_eq!(labels(&arrange(for_song(items(), true))), vec![vec!["Play"], vec!["Add to playlist"]]);
        assert_eq!(arrange(for_song(items(), false)).concat().len(), 4, "a server song keeps them all");
    }

    #[test]
    fn the_rating_row_sits_in_the_library_group() {
        let r = Item::<u8>::rating("s1".into(), 3);
        assert_eq!(r.group, Group::Library);
        assert!(matches!(r.action, Action::Rate { current: 3, .. }));
    }
}
