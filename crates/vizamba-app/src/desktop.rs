use std::path::{Path, PathBuf};

use crate::i18n;

const ICON: &[u8] = include_bytes!("../../../packaging/vizamba.png");

const FILE: &str = "applications/vizamba-appimage.desktop";
const MARKER: &str = "X-Vizamba-AppImage=true";
/// The entry, its marker and its icon's name from when the program was called SoundEra: taken away here.
const OLD_FILE: &str = "applications/soundera-appimage.desktop";
const OLD_MARKER: &str = "X-SoundEra-AppImage=true";

fn quoted(path: &Path) -> String {
    let mut out = String::from("\"");
    for c in path.display().to_string().chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            '\n' | '\r' => out.push(' '),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn entry_text(exec: &Path) -> String {
    // (The desktop shows the comment in its own language.)
    let comment = i18n::desktop_lines("Comment", "Music player for your OpenSubsonic server");
    format!(
        "[Desktop Entry]\nType=Application\nName=Vizamba\n{comment}Exec={}\nIcon=vizamba\nCategories=AudioVideo;Audio;Player;\nTerminal=false\nStartupWMClass=vizamba\n{MARKER}\n",
        quoted(exec)
    )
}

fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    if std::fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, bytes)?;
    Ok(true)
}

pub fn install(base: &Path, exec: &Path) -> std::io::Result<bool> {
    let a = write_if_changed(&base.join(FILE), entry_text(exec).as_bytes())?;
    let b = write_if_changed(&base.join("icons/hicolor/256x256/apps/vizamba.png"), ICON)?;
    let c = remove_entry(base, OLD_FILE, OLD_MARKER, "soundera");
    Ok(a || b || c)
}

pub fn remove(base: &Path) -> bool {
    let old = remove_entry(base, OLD_FILE, OLD_MARKER, "soundera");
    remove_entry(base, FILE, MARKER, "vizamba") || old
}

/// Take away an entry of ours, and its icon unless a tarball install's entry uses it too.
fn remove_entry(base: &Path, file: &str, marker: &str, name: &str) -> bool {
    let ours = std::fs::read_to_string(base.join(file)).is_ok_and(|t| t.contains(marker));
    if ours {
        let _ = std::fs::remove_file(base.join(file));
        if !base.join(format!("applications/{name}.desktop")).exists() {
            let _ = std::fs::remove_file(base.join(format!("icons/hicolor/256x256/apps/{name}.png")));
        }
    }
    ours
}

pub fn sync(enabled: bool) -> Result<bool, String> {
    let base = data_home().ok_or(i18n::tr("there is no home folder"))?;
    let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from).ok_or("this is not an AppImage")?;
    if !enabled {
        return Ok(remove(&base));
    }
    // An entry that already started this program is only brought up to date (its words, say): that is not news to tell.
    let known = std::fs::read_to_string(base.join(FILE)).is_ok_and(|t| starts(&t, &appimage));
    let changed = install(&base, &appimage).map_err(|e| i18n::trf("could not write to {}: {}", &[base.display().to_string(), e.to_string()]))?;
    if changed {
        let _ = std::process::Command::new("update-desktop-database").arg(base.join("applications")).output();
        let _ = std::process::Command::new("gtk-update-icon-cache").args(["-q", "-t", "-f"]).arg(base.join("icons/hicolor")).output();
    }
    Ok(changed && !known)
}

/// Does this entry start `exec`?
fn starts(entry: &str, exec: &Path) -> bool {
    let line = format!("Exec={}", quoted(exec));
    entry.lines().any(|l| l == line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_points_at_the_program_and_the_icon_is_written_once() {
        let base = std::env::temp_dir().join(format!("sg-desktop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let exec = PathBuf::from("/home/me/Apps/Vizamba x.AppImage");
        assert!(install(&base, &exec).unwrap());
        assert!(!install(&base, &exec).unwrap(), "nothing changed: nothing written");
        let text = std::fs::read_to_string(base.join(FILE)).unwrap();
        assert!(text.contains("Exec=\"/home/me/Apps/Vizamba x.AppImage\"") && text.contains("StartupWMClass=vizamba") && text.contains(MARKER));
        assert!(starts(&text, &exec) && !starts(&text, Path::new("/other")));
        assert!(text.contains("\nComment=Music player") && text.contains("\nComment[es]="));
        // The entry the packages install says the same in every language.
        let packaged = include_str!("../../../packaging/linux/vizamba.desktop");
        assert!(packaged.contains(&i18n::desktop_lines("Comment", "Music player for your OpenSubsonic server")), "{}", i18n::desktop_lines("Comment", "Music player for your OpenSubsonic server"));
        assert!(base.join("icons/hicolor/256x256/apps/vizamba.png").exists());
        assert!(install(&base, Path::new("/other")).unwrap(), "a moved program is written again");
        assert_eq!(quoted(Path::new("/a/100%/$x \"q\"")), "\"/a/100%%/\\$x \\\"q\\\"\"");
        assert!(remove(&base));
        assert!(!base.join(FILE).exists());
        std::fs::create_dir_all(base.join("applications")).unwrap();
        std::fs::write(base.join("applications/vizamba.desktop"), "[Desktop Entry]\n").unwrap();
        assert!(!remove(&base), "a file that is not ours is left alone");
        assert!(base.join("applications/vizamba.desktop").exists());
        // The entry SoundEra made goes when ours is written.
        std::fs::write(base.join(OLD_FILE), format!("[Desktop Entry]\n{OLD_MARKER}\n")).unwrap();
        std::fs::write(base.join("icons/hicolor/256x256/apps/soundera.png"), "png").unwrap();
        assert!(install(&base, &exec).unwrap());
        assert!(!base.join(OLD_FILE).exists() && !base.join("icons/hicolor/256x256/apps/soundera.png").exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}
