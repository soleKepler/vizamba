//! "Keep above other windows" on Wayland. A Wayland program cannot ask for it (winit's window
//! level does nothing there), but KDE's window manager can be told through its scripting
//! interface on the session bus: a one-line script sets `keepAbove` on Vizamba's windows. Other
//! Wayland desktops have no such interface, so there the pin stays unavailable.

use std::process::{Command, Stdio};

/// The application id Vizamba announces (see `window_settings`).
const APP_ID: &str = "vizamba";
const SCRIPT_NAME: &str = "vizamba-keep-above";

/// Is this a Wayland session on KDE, where the scripting route exists?
pub fn available() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
        && std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|p| p.eq_ignore_ascii_case("KDE")))
}

/// What the caption of the small lyrics window is (see the `title` of the application).
const MINI_CAPTION: &str = "Vizamba lyrics";

/// Which of the program's windows a request is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    /// The main window (the user's pin).
    Main,
    /// The small lyrics window, which always stays above.
    Mini,
}

/// The script that sets or clears keep-above on this program's windows of the scope (Plasma 6
/// and 5 names). Only windows of this process are touched, never another copy of the program.
fn script(on: bool, scope: Scope, pid: u32) -> String {
    // (This process's windows: the pid names them, whatever application id each was given.)
    let test = match scope {
        Scope::Main => format!("w.caption !== \"{MINI_CAPTION}\" && (w.desktopFileName === \"{APP_ID}\" || w.resourceClass === \"{APP_ID}\")"),
        Scope::Mini => format!("w.caption === \"{MINI_CAPTION}\""),
    };
    format!(
        "var all = (workspace.windowList ? workspace.windowList() : workspace.clientList());\n\
         for (var i = 0; i < all.length; i++) {{\n\
           var w = all[i];\n\
           if (w.pid === {pid} && {test}) {{ w.keepAbove = {on}; }}\n\
         }}\n"
    )
}

/// Write the script into `dir` (made private to the user first) as a new file of its own: an existing file of
/// that name is removed, and a link in its place is never followed.
fn write_script(dir: &std::path::Path, text: &str) -> std::io::Result<std::path::PathBuf> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    let path = dir.join(format!("keep-above-{}.js", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path)?;
    file.write_all(text.as_bytes())?;
    Ok(path)
}

fn busctl(args: &[&str]) -> Option<String> {
    let out = Command::new("busctl").arg("--user").args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Ask KWin to keep the program's windows above the others (or stop). Blocks for a moment:
/// call it off the UI thread. Returns whether KWin accepted it.
pub fn set(on: bool, scope: Scope) -> bool {
    if scope == Scope::Mini {
        // The window appears a moment after it is asked for.
        std::thread::sleep(std::time::Duration::from_millis(800));
    }
    // The script lives in Vizamba's own private folder, never in the shared temporary folder: there
    // another user could put a file of their own under the name first, and KWin would run it.
    let dir = crate::moved::cache_root();
    let Ok(path) = write_script(&dir, &script(on, scope, std::process::id())) else { return false };
    let path_text = path.to_string_lossy().into_owned();
    // A script of the same name from an earlier call would make loading fail.
    let _ = busctl(&["call", "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting", "unloadScript", "s", SCRIPT_NAME]);
    let loaded = busctl(&["call", "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting", "loadScript", "ss", &path_text, SCRIPT_NAME]);
    // The answer looks like "i 3": the script's number.
    let ok = loaded.and_then(|answer| answer.strip_prefix("i ").and_then(|n| n.trim().parse::<i32>().ok())).is_some_and(|id| {
        let object = format!("/Scripting/Script{id}");
        busctl(&["call", "org.kde.KWin", &object, "org.kde.kwin.Script", "run"]).is_some()
    });
    let _ = busctl(&["call", "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting", "unloadScript", "s", SCRIPT_NAME]);
    let _ = std::fs::remove_file(&path);
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_is_written_in_the_private_folder_and_never_through_a_link() {
        let dir = std::env::temp_dir().join(format!("sg-keep-above-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = write_script(&dir, "one").unwrap();
        assert!(path.starts_with(&dir));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
            // A link planted in its place is replaced, and what it pointed to is left alone.
            let victim = dir.join("victim");
            std::fs::write(&victim, "keep").unwrap();
            std::fs::remove_file(&path).unwrap();
            std::os::unix::fs::symlink(&victim, &path).unwrap();
            write_script(&dir, "two").unwrap();
            assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_script_names_the_window_and_the_wanted_state() {
        let on = script(true, Scope::Main, 42);
        assert!(on.contains("keepAbove = true") && on.contains("\"vizamba\"") && on.contains("w.pid === 42"));
        assert!(on.contains("w.caption !== \"Vizamba lyrics\""));
        assert!(script(false, Scope::Mini, 42).contains("keepAbove = false") && script(true, Scope::Mini, 42).contains("w.caption === \"Vizamba lyrics\""));
    }
}
