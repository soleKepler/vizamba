//! The program was renamed twice (SoundGaze, then SoundEra, now Vizamba). What it kept under an earlier name is moved
//! to the present one at the first start, so settings, the library, play counts and the cache carry over.
//! It runs before anything else makes a folder or a file under the new name.

use crate::{i18n, settings};
use std::io;
use std::path::{Path, PathBuf};

const NAME: &str = "vizamba";
/// The earlier names, the latest first.
const OLD_NAMES: [&str; 2] = ["soundera", "soundgaze"];
const DATABASE: &str = "vizamba.redb";

/// The system's folders for data, settings and cache (not ours: ours lie inside them). Windows uses one for the first two.
pub struct Bases {
    pub data: PathBuf,
    pub config: PathBuf,
    pub cache: PathBuf,
}

impl Bases {
    pub fn system() -> Bases {
        let or_temp = |d: Option<PathBuf>| d.unwrap_or_else(std::env::temp_dir);
        Bases { data: or_temp(dirs::data_dir()), config: or_temp(dirs::config_dir()), cache: or_temp(dirs::cache_dir()) }
    }
}

/// Why nothing may go on: going on would start an empty program beside the user's library.
#[derive(Debug)]
pub enum Blocked {
    /// The program under its old name still has the database open.
    StillRunning,
    Cannot(PathBuf, io::Error),
}

/// Move the folders and the database to the present name. What is already there under the present name is never
/// replaced. A cache that cannot be moved stays where it is (`cache_root` finds it).
pub fn carry_over(at: &Bases) -> Result<(), Blocked> {
    let data = at.data.join(NAME);
    if !data.join(DATABASE).exists() {
        // Looked at before anything moves: a running program would go on writing into folders moved under it.
        let folders = std::iter::once(NAME).chain(OLD_NAMES).map(|n| at.data.join(n));
        if folders.flat_map(|f| OLD_NAMES.map(|db| f.join(format!("{db}.redb")))).any(|db| db.exists() && vizamba_storage::in_use(&db)) {
            return Err(Blocked::StillRunning);
        }
        move_folder(&at.data, |old| OLD_NAMES.iter().any(|db| old.join(format!("{db}.redb")).exists()))?;
        rename_database(&data)?;
    }
    if !at.config.join(NAME).join("settings.json").exists() {
        move_folder(&at.config, |old| old.join("settings.json").exists())?;
    }
    // The songs are what matters in the cache: it moves unless songs are there under the present name already.
    if !at.cache.join(NAME).join("songs").exists() {
        if let Err(Blocked::Cannot(old, e)) = move_folder(&at.cache, |old| old.join("songs").is_dir()) {
            eprintln!("the cache stays in {}: {e}", old.display());
        }
    }
    for (old, new) in [("soundera.log", "vizamba.log"), ("soundera.log.1", "vizamba.log.1")] {
        if data.join(old).exists() && !data.join(new).exists() {
            let _ = std::fs::rename(data.join(old), data.join(new));
        }
    }
    Ok(())
}

/// Move the old folder in `base` to the present name: the one that `holds` what matters, else any. When a folder of the
/// present name is there already (a start that stopped half way), what it lacks is moved into it.
fn move_folder(base: &Path, holds: impl Fn(&Path) -> bool) -> Result<(), Blocked> {
    let olds: Vec<PathBuf> = OLD_NAMES.iter().map(|n| base.join(n)).filter(|p| p.is_dir()).collect();
    let Some(old) = olds.iter().find(|p| holds(p)).or_else(|| olds.first()) else { return Ok(()) };
    let new = base.join(NAME);
    let cannot = |e| Blocked::Cannot(old.clone(), e);
    if !new.exists() {
        return std::fs::rename(old, &new).map_err(cannot);
    }
    for entry in std::fs::read_dir(old).map_err(cannot)? {
        let entry = entry.map_err(cannot)?;
        let to = new.join(entry.file_name());
        if !to.exists() {
            std::fs::rename(entry.path(), to).map_err(cannot)?;
        }
    }
    let _ = std::fs::remove_dir(old);
    Ok(())
}

/// Give the database in our data folder its present name, with the half-read library sync beside it.
fn rename_database(data: &Path) -> Result<(), Blocked> {
    let (soundera, soundgaze) = (data.join("soundera.redb"), data.join("soundgaze.redb"));
    // SoundEra left this marker once it had taken SoundGaze's database. Without it, a SoundGaze database is the real
    // one and a SoundEra database beside it is a fresh, empty one.
    let taken = data.join(".database-renamed").exists();
    let source = if soundgaze.exists() && !taken { soundgaze } else if soundera.exists() { soundera } else { soundgaze };
    if !source.exists() {
        return Ok(());
    }
    std::fs::rename(&source, data.join(DATABASE)).map_err(|e| Blocked::Cannot(source.clone(), e))?;
    let mut stage = source.into_os_string();
    stage.push(".sync");
    let _ = std::fs::rename(stage, data.join(format!("{DATABASE}.sync")));
    Ok(())
}

/// Where the cache is: under the present name, unless only an older one is there (it could not be moved).
pub fn cache_root() -> PathBuf {
    cache_root_in(&Bases::system().cache)
}

fn cache_root_in(base: &Path) -> PathBuf {
    let new = base.join(NAME);
    if new.exists() {
        return new;
    }
    OLD_NAMES.iter().map(|n| base.join(n)).find(|p| p.is_dir()).unwrap_or(new)
}

/// A saved path that pointed into the old cache, once that has moved; any other path as it is.
pub fn repointed(path: &Path) -> Option<PathBuf> {
    repointed_in(&Bases::system().cache, path)
}

fn repointed_in(base: &Path, path: &Path) -> Option<PathBuf> {
    let new = base.join(NAME);
    OLD_NAMES.iter().find_map(|name| {
        let old = base.join(name);
        let there = new.join(path.strip_prefix(&old).ok()?);
        (new.exists() && !path.exists() && (!old.exists() || there.exists())).then_some(there)
    })
}

/// `carry_over` for this computer. When it cannot, the user is told why and the program ends.
pub fn at_start() {
    let at = Bases::system();
    // An update or an installer may start us while the old program is still closing.
    let mut outcome = carry_over(&at);
    for _ in 0..10 {
        if !matches!(outcome, Err(Blocked::StillRunning)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        outcome = carry_over(&at);
    }
    let Err(why) = outcome else { return };
    // The settings have not moved, so the language is read where they still are.
    let saved = std::iter::once(NAME).chain(OLD_NAMES).map(|n| at.config.join(n).join("settings.json")).find(|p| p.exists()).and_then(|p| settings::peek(&p).language);
    i18n::set(saved.as_deref().and_then(i18n::Language::from_code).unwrap_or_else(i18n::Language::from_system));
    let text = match why {
        Blocked::StillRunning => {
            eprintln!("SoundEra is still running");
            i18n::tr("SoundEra is still running. Quit it, then start Vizamba again.").to_string()
        }
        Blocked::Cannot(folder, e) => {
            eprintln!("cannot take over {}: {e}", folder.display());
            i18n::trf("Vizamba could not take over what SoundEra kept in {}. Nothing is lost. Close whatever uses that folder, then start Vizamba again.", &[folder.display().to_string()])
        }
    };
    let _ = rfd::MessageDialog::new().set_title(i18n::tr("Vizamba")).set_description(text).set_level(rfd::MessageLevel::Warning).show();
    std::process::exit(1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizamba_storage::model::{CacheEntry, CacheKind, QueueEntry, QueueSnapshot};
    use vizamba_storage::Storage;

    /// Three made-up system folders in a temporary place, removed afterwards.
    struct Made(PathBuf, Bases);

    impl Drop for Made {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn made(name: &str) -> Made {
        let root = std::env::temp_dir().join(format!("vizamba-moved-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let at = Bases { data: root.join("data"), config: root.join("config"), cache: root.join("cache") };
        for base in [&at.data, &at.config, &at.cache] {
            std::fs::create_dir_all(base).unwrap();
        }
        Made(root, at)
    }

    fn put(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap_or_else(|_| format!("missing: {}", path.display()))
    }

    /// A database with one queued song, which also has its entry in the cache index.
    fn database_with_a_song(db: &Path, song: &Path) {
        let storage = Storage::open(db).unwrap();
        let entry = QueueEntry { id: 1, path: song.to_string_lossy().into_owned(), meta: None };
        storage.queue().save(&QueueSnapshot { entries: vec![entry], current: Some(1), position_ms: 4200, next_id: 2, ..Default::default() }).unwrap();
        storage.cache().reconcile(CacheKind::Song, &[CacheEntry { key: "song:a".into(), path: song.to_string_lossy().into_owned(), size: 3, last_access_ms: 1, kind: CacheKind::Song }]).unwrap();
    }

    #[test]
    fn what_soundera_kept_is_there_under_the_new_name() {
        let m = made("all");
        let at = &m.1;
        let old_song = at.cache.join("soundera/songs/a.mp3");
        put(&old_song, "abc");
        put(&at.config.join("soundera/settings.json"), "{}");
        put(&at.data.join("soundera/soundera.log"), "a line");
        put(&at.data.join("soundera/artists/x.json"), "bio");
        database_with_a_song(&at.data.join("soundera/soundera.redb"), &old_song);
        put(&at.data.join("soundera/soundera.redb.sync"), "half a sync");

        carry_over(at).unwrap();

        for base in [&at.data, &at.config, &at.cache] {
            assert!(!base.join("soundera").exists(), "{}", base.display());
        }
        assert_eq!(read(&at.config.join("vizamba/settings.json")), "{}");
        assert_eq!(read(&at.data.join("vizamba/vizamba.log")), "a line");
        assert_eq!(read(&at.data.join("vizamba/artists/x.json")), "bio");
        assert_eq!(read(&at.data.join("vizamba/vizamba.redb.sync")), "half a sync");
        let new_song = at.cache.join("vizamba/songs/a.mp3");
        assert_eq!(read(&new_song), "abc");

        let storage = Storage::open(&at.data.join("vizamba/vizamba.redb")).unwrap();
        let queue = storage.queue().load().unwrap().expect("the queue came along");
        assert_eq!(queue.position_ms, 4200);
        // Its saved path still names the old cache; the program points it to the new one.
        assert_eq!(repointed_in(&at.cache, Path::new(&queue.entries[0].path)), Some(new_song.clone()));
        // The cache index is put right by the check at every start: no file is taken for stale.
        let found = CacheEntry { key: "song:a".into(), path: new_song.to_string_lossy().into_owned(), size: 3, last_access_ms: 2, kind: CacheKind::Song };
        let stale = storage.cache().reconcile(CacheKind::Song, &[found]).unwrap();
        assert!(stale.is_empty(), "{stale:?}");
        assert_eq!(storage.cache().get("song:a").unwrap().unwrap().path, new_song.to_string_lossy());
        drop(storage);

        // A second start changes nothing, and an old copy run again since does not disturb it.
        put(&at.config.join("soundera/settings.json"), "of the old copy");
        put(&at.data.join("soundera/soundera.redb"), "of the old copy");
        carry_over(at).unwrap();
        assert_eq!(read(&at.config.join("vizamba/settings.json")), "{}");
        assert_eq!(read(&at.data.join("soundera/soundera.redb")), "of the old copy");
    }

    #[test]
    fn one_folder_for_data_and_settings_as_on_windows() {
        let mut m = made("windows");
        m.1.config = m.1.data.clone();
        let at = &m.1;
        put(&at.data.join("soundera/settings.json"), "{}");
        put(&at.data.join("soundera/soundera.redb"), "library");
        carry_over(at).unwrap();
        assert_eq!(read(&at.data.join("vizamba/settings.json")), "{}");
        assert_eq!(read(&at.data.join("vizamba/vizamba.redb")), "library");
        assert!(!at.data.join("soundera").exists());
    }

    #[test]
    fn a_folder_left_half_made_is_filled_not_taken_for_the_library() {
        let m = made("half");
        let at = &m.1;
        put(&at.data.join("vizamba/vizamba.log"), "a crash");
        put(&at.data.join("soundera/soundera.redb"), "library");
        put(&at.data.join("soundera/soundera.log"), "older");
        carry_over(at).unwrap();
        assert_eq!(read(&at.data.join("vizamba/vizamba.redb")), "library");
        assert_eq!(read(&at.data.join("vizamba/vizamba.log")), "a crash");
    }

    #[test]
    fn a_copy_that_never_was_soundera_carries_over_from_soundgaze() {
        let m = made("gaze");
        let at = &m.1;
        put(&at.data.join("soundgaze/soundgaze.redb"), "library");
        put(&at.config.join("soundgaze/settings.json"), "{}");
        put(&at.cache.join("soundgaze/covers/c"), "art");
        carry_over(at).unwrap();
        assert_eq!(read(&at.data.join("vizamba/vizamba.redb")), "library");
        assert_eq!(read(&at.config.join("vizamba/settings.json")), "{}");
        assert_eq!(read(&at.cache.join("vizamba/covers/c")), "art");
    }

    #[test]
    fn a_fresh_database_does_not_hide_an_untaken_soundgaze_one() {
        let m = made("fresh");
        let at = &m.1;
        put(&at.data.join("soundera/soundera.redb"), "empty");
        put(&at.data.join("soundera/soundgaze.redb"), "library");
        carry_over(at).unwrap();
        assert_eq!(read(&at.data.join("vizamba/vizamba.redb")), "library");
        // With the marker, the SoundGaze file is only a leftover.
        let m = made("taken");
        let at = &m.1;
        put(&at.data.join("soundera/soundera.redb"), "library");
        put(&at.data.join("soundera/soundgaze.redb"), "leftover");
        put(&at.data.join("soundera/.database-renamed"), "");
        carry_over(at).unwrap();
        assert_eq!(read(&at.data.join("vizamba/vizamba.redb")), "library");
    }

    #[test]
    fn nothing_moves_while_the_old_program_runs() {
        let m = made("running");
        let at = &m.1;
        put(&at.config.join("soundera/settings.json"), "{}");
        let held = Storage::open(&at.data.join("soundera/soundera.redb")).unwrap();
        assert!(matches!(carry_over(at), Err(Blocked::StillRunning)));
        assert!(at.data.join("soundera/soundera.redb").exists() && at.config.join("soundera/settings.json").exists());
        assert!(!at.data.join("vizamba").exists() && !at.config.join("vizamba").exists());
        drop(held);
        carry_over(at).unwrap();
        assert!(at.data.join("vizamba/vizamba.redb").exists());
    }

    #[test]
    fn a_new_install_makes_nothing() {
        let m = made("new");
        let at = &m.1;
        carry_over(at).unwrap();
        assert!(!at.data.join("vizamba").exists() && !at.cache.join("vizamba").exists());
    }

    #[test]
    fn songs_still_move_into_a_cache_folder_that_is_already_there() {
        let m = made("merge");
        let at = &m.1;
        let old = at.cache.join("soundera/songs/a.mp3");
        put(&old, "abc");
        put(&at.cache.join("soundera/covers/c"), "old art");
        put(&at.cache.join("vizamba/covers/c"), "new art");
        carry_over(at).unwrap();
        assert_eq!(read(&at.cache.join("vizamba/songs/a.mp3")), "abc");
        assert_eq!(read(&at.cache.join("vizamba/covers/c")), "new art");
        assert_eq!(repointed_in(&at.cache, &old), Some(at.cache.join("vizamba/songs/a.mp3")));
    }

    #[test]
    fn a_cache_that_stayed_is_used_where_it_is() {
        let m = made("stayed");
        let at = &m.1;
        assert_eq!(cache_root_in(&at.cache), at.cache.join("vizamba"));
        let old = at.cache.join("soundera/songs/a.mp3");
        put(&old, "abc");
        assert_eq!(cache_root_in(&at.cache), at.cache.join("soundera"));
        assert_eq!(repointed_in(&at.cache, &old), None);
        assert_eq!(repointed_in(&at.cache, Path::new("/music/a.mp3")), None);
    }
}
