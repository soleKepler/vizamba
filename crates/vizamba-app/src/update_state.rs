use std::path::PathBuf;
use std::sync::Arc;

use vizamba_core::update::{Progress, Release, Snapshot};

use crate::i18n;

#[derive(Debug, Clone)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    /// Fetching (or, with `true`, installing) a version, and how far the fetch is.
    Downloading(Release, bool, Arc<Progress>),
    Ready(Release, PathBuf),
    External(Release),
    Failed(String),
}

/// The one button the Updates row shows for a state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// CHECK FOR UPDATES.
    Check,
    /// CHECK AGAIN.
    CheckAgain,
    /// "Checking…", disabled.
    Checking,
    /// DOWNLOAD UPDATE, primary.
    Download,
    /// "Downloading…", disabled.
    Downloading,
    /// "Installing…", disabled.
    Installing,
    /// RESTART TO UPDATE, primary.
    Restart,
    /// TRY AGAIN.
    TryAgain,
    /// This copy cannot update itself: no button.
    None,
}

impl Button {
    /// Whether a press does anything.
    pub fn enabled(self) -> bool {
        !matches!(self, Button::Checking | Button::Downloading | Button::Installing | Button::None)
    }

    /// The primary button of the row: the one answer it asks for.
    pub fn primary(self) -> bool {
        matches!(self, Button::Download | Button::Restart)
    }

    /// The buttons this one turns into while it works (and back): it holds their width, so the row never shifts.
    pub fn turns(self) -> &'static [Button] {
        match self {
            Button::Check | Button::CheckAgain | Button::Checking | Button::TryAgain => &[Button::Check, Button::CheckAgain, Button::Checking, Button::TryAgain],
            Button::Download | Button::Downloading | Button::Installing => &[Button::Download, Button::Downloading, Button::Installing],
            Button::Restart | Button::None => &[],
        }
    }

    /// Its words (the disabled ones say what is going on).
    pub fn label(self) -> String {
        match self {
            Button::Check => i18n::tr("CHECK FOR UPDATES"),
            Button::CheckAgain => i18n::tr("CHECK AGAIN"),
            Button::Checking => i18n::tr("Checking…"),
            Button::Download => i18n::tr("DOWNLOAD UPDATE"),
            Button::Downloading => i18n::tr("Downloading…"),
            Button::Installing => i18n::tr("Installing…"),
            Button::Restart => i18n::tr("RESTART TO UPDATE"),
            Button::TryAgain => i18n::tr("TRY AGAIN"),
            Button::None => "",
        }
        .to_string()
    }
}

impl UpdateState {
    pub fn button(&self) -> Button {
        match self {
            UpdateState::Idle => Button::Check,
            UpdateState::Checking => Button::Checking,
            UpdateState::UpToDate => Button::CheckAgain,
            UpdateState::Available(_) => Button::Download,
            UpdateState::Downloading(_, false, _) => Button::Downloading,
            UpdateState::Downloading(_, true, _) => Button::Installing,
            UpdateState::Ready(..) => Button::Restart,
            UpdateState::External(_) => Button::None,
            UpdateState::Failed(_) => Button::TryAgain,
        }
    }

    /// A check may start (never while one runs, a download runs or a download waits to be installed).
    pub fn can_check(&self) -> bool {
        !matches!(self, UpdateState::Checking | UpdateState::Downloading(..) | UpdateState::Ready(..))
    }

    /// A download may start: only from a version that is offered.
    pub fn can_download(&self) -> bool {
        matches!(self, UpdateState::Available(_))
    }

    /// How far a download is, while one runs.
    pub fn progress(&self) -> Option<Snapshot> {
        match self {
            UpdateState::Downloading(_, false, progress) => Some(progress.snapshot()),
            _ => None,
        }
    }
}

/// "12.3 MB of 29.0 MB · 2.4 MB/s": what has arrived, of how much, and how fast. Parts that are not known yet are left out.
pub fn meter_text(seen: Snapshot) -> String {
    let mut parts = Vec::new();
    if seen.total > 0 {
        parts.push(i18n::trf("{} of {}", &[crate::human_size(seen.done), crate::human_size(seen.total)]));
    } else if seen.done > 0 {
        parts.push(crate::human_size(seen.done));
    }
    if seen.rate >= 1.0 {
        parts.push(format!("{}/s", crate::human_size(seen.rate as u64)));
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release() -> Release {
        Release { version: "1.2.3".into(), notes: String::new(), file_name: "a.AppImage".into(), file_url: "https://x.invalid/a".into(), signature_url: "https://x.invalid/a.minisig".into() }
    }

    #[test]
    fn checking_is_disabled_and_says_so() {
        let state = UpdateState::Checking;
        assert_eq!(state.button(), Button::Checking);
        assert!(!state.button().enabled());
        assert!(!state.can_check(), "a second check cannot start");
        assert!(UpdateState::Idle.button().enabled() && UpdateState::Idle.can_check());
    }

    #[test]
    fn an_offered_version_turns_the_button_into_download_update() {
        let state = UpdateState::Available(release());
        assert_eq!(state.button(), Button::Download);
        assert!(state.button().enabled() && state.button().primary());
        assert!(state.can_download());
    }

    #[test]
    fn while_downloading_the_button_is_disabled_and_nothing_can_start_again() {
        let state = UpdateState::Downloading(release(), false, Arc::new(Progress::new()));
        assert_eq!(state.button(), Button::Downloading);
        assert!(!state.button().enabled());
        assert!(!state.can_download() && !state.can_check());
        assert!(state.progress().is_some());
        let installing = UpdateState::Downloading(release(), true, Arc::new(Progress::new()));
        assert_eq!(installing.button(), Button::Installing);
        assert!(!installing.button().enabled() && installing.progress().is_none());
    }

    #[test]
    fn when_done_it_offers_the_restart_and_a_failure_offers_another_try() {
        let ready = UpdateState::Ready(release(), PathBuf::from("a"));
        assert_eq!(ready.button(), Button::Restart);
        assert!(ready.button().primary() && !ready.can_check() && !ready.can_download());
        let failed = UpdateState::Failed("no network".into());
        assert_eq!(failed.button(), Button::TryAgain);
        assert!(failed.button().enabled() && failed.can_check() && !failed.can_download());
        assert_eq!(UpdateState::External(release()).button(), Button::None);
        assert!(!Button::None.enabled());
        assert!(UpdateState::UpToDate.can_check());
    }

    #[test]
    fn only_one_button_in_a_row_is_primary() {
        for button in [Button::Check, Button::CheckAgain, Button::Checking, Button::Downloading, Button::Installing, Button::TryAgain, Button::None] {
            assert!(!button.primary(), "{button:?}");
        }
    }

    #[test]
    fn the_meter_names_what_is_known() {
        assert_eq!(meter_text(Snapshot::default()), "");
        let text = meter_text(Snapshot { done: 12 * 1024 * 1024, total: 29 * 1024 * 1024, rate: 2.4 * 1024.0 * 1024.0 });
        assert!(text.contains("12.0 MB") && text.contains("29.0 MB") && text.ends_with("2.4 MB/s"), "{text}");
        assert_eq!(meter_text(Snapshot { done: 2048, total: 0, rate: 0.0 }), "2.0 KB");
    }
}
