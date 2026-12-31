//! When the library is fetched from the server by itself (Settings > Library > Sync the library).

/// What a choice means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Only when the user presses SYNC LIBRARY (an empty library is still filled at the start).
    ByHand,
    /// At every start of the program.
    AtStart,
    /// At the start when the last sync is older than this many seconds, and again whenever it
    /// gets that old while the program is open.
    Every(i64),
}

pub struct Choice {
    pub name: &'static str,
    pub kind: Kind,
}

const HOUR: i64 = 3600;

/// The choices in the order the setting cycles through them. The index is what is saved.
pub const CHOICES: [Choice; 7] = [
    Choice { name: "Only when I press it", kind: Kind::ByHand },
    Choice { name: "At every start", kind: Kind::AtStart },
    Choice { name: "Every hour", kind: Kind::Every(HOUR) },
    Choice { name: "Every 2 hours", kind: Kind::Every(2 * HOUR) },
    Choice { name: "Every 6 hours", kind: Kind::Every(6 * HOUR) },
    Choice { name: "Every 12 hours", kind: Kind::Every(12 * HOUR) },
    Choice { name: "Every day", kind: Kind::Every(24 * HOUR) },
];

/// Every start (before the choice existed the library synced at the start only when it was a day old).
pub const DEFAULT: usize = 1;

/// A saved index that is out of range (a file from a newer version) means the default.
pub fn valid(index: usize) -> usize {
    if index < CHOICES.len() { index } else { DEFAULT }
}

/// Is a sync due? `at_start` is true for the look made when the program starts; `songs` is how
/// many songs the local library holds and `last_sync` when it was last filled (seconds).
pub fn due(kind: Kind, songs: u32, last_sync: Option<i64>, now: i64, at_start: bool) -> bool {
    if at_start && songs == 0 {
        return true; // nothing to show yet: fill it whatever the choice
    }
    match kind {
        Kind::ByHand => false,
        Kind::AtStart => at_start,
        Kind::Every(secs) => last_sync.is_none_or(|t| now - t >= secs),
    }
}

/// Should the library be fetched? Never without a server, however old or empty it is.
pub fn sync_wanted(has_server: bool, stale: bool) -> bool {
    has_server && stale
}

/// "20 minutes ago", "3 hours ago", "2 days ago" for a time `secs` ago.
pub fn ago(secs: i64) -> String {
    let secs = secs.max(0);
    let (n, one, many) = match secs {
        0..=59 => return crate::i18n::tr("just now").to_string(),
        60..=3599 => (secs / 60, "1 minute ago", "{} minutes ago"),
        3600..=86_399 => (secs / 3600, "1 hour ago", "{} hours ago"),
        _ => (secs / 86_400, "1 day ago", "{} days ago"),
    };
    if n == 1 {
        crate::i18n::tr(one).to_string()
    } else {
        crate::i18n::trf(many, &[n.to_string()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_server_never_syncs() {
        assert!(!sync_wanted(false, true));
        assert!(!sync_wanted(false, false));
        assert!(sync_wanted(true, true));
        assert!(!sync_wanted(true, false));
    }

    #[test]
    fn at_every_start_syncs_at_the_start_only() {
        assert!(due(Kind::AtStart, 100, Some(1_000), 1_001, true));
        assert!(!due(Kind::AtStart, 100, Some(1_000), 999_999, false));
    }

    #[test]
    fn a_timed_choice_syncs_when_the_last_sync_is_that_old_at_the_start_and_while_running() {
        let hour = Kind::Every(HOUR);
        assert!(!due(hour, 100, Some(10_000), 10_000 + HOUR - 1, true));
        assert!(due(hour, 100, Some(10_000), 10_000 + HOUR, true));
        assert!(due(hour, 100, Some(10_000), 10_000 + HOUR, false));
        assert!(due(hour, 100, None, 5, false));
    }

    #[test]
    fn by_hand_never_syncs_by_itself_except_to_fill_an_empty_library_at_the_start() {
        assert!(!due(Kind::ByHand, 100, None, 1, true));
        assert!(!due(Kind::ByHand, 100, Some(0), 10 * HOUR, false));
        assert!(due(Kind::ByHand, 0, None, 1, true));
        assert!(!due(Kind::ByHand, 0, None, 1, false), "an empty server is not asked again and again");
    }

    #[test]
    fn how_long_ago_reads_in_the_biggest_whole_unit() {
        assert_eq!(ago(5), "just now");
        assert_eq!(ago(60), "1 minute ago");
        assert_eq!(ago(20 * 60), "20 minutes ago");
        assert_eq!(ago(2 * 3600 + 5), "2 hours ago");
        assert_eq!(ago(3 * 86_400), "3 days ago");
    }

    #[test]
    fn a_bad_saved_index_means_the_default() {
        assert_eq!(valid(99), DEFAULT);
        assert_eq!(CHOICES[DEFAULT].kind, Kind::AtStart);
    }
}
