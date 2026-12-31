#!/bin/sh
set -eu

here="$(cd "$(dirname "$0")" && pwd)"
prefix="${HOME}/.local"
quiet=0

usage() {
    cat <<USAGE
Installs Vizamba.

  ./install.sh                 for you only, in ~/.local (no password needed)
  ./install.sh --system        for everyone, in /usr/local (run it with sudo)
  ./install.sh --prefix DIR    somewhere else

It adds Vizamba to your application menu. ./uninstall.sh takes it away again.
USAGE
}

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix) prefix="${2:?--prefix needs a folder}"; shift 2 ;;
        --system) prefix=/usr/local; shift ;;
        --quiet) quiet=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "Unknown option: $1" >&2; usage >&2; exit 1 ;;
    esac
done

say() { [ "$quiet" = 1 ] || echo "$@"; }

for file in vizamba vizamba.desktop vizamba.png uninstall.sh; do
    [ -f "$here/$file" ] || { echo "$file is missing next to install.sh" >&2; exit 1; }
done

bin="$prefix/bin"
apps="$prefix/share/applications"
icons="$prefix/share/icons/hicolor/256x256/apps"
own="$prefix/share/vizamba"
mkdir -p "$bin" "$apps" "$icons" "$own"

staged="$bin/.vizamba-install-$$"
cp "$here/vizamba" "$staged"
chmod 755 "$staged"
mv -f "$staged" "$bin/vizamba"

install -m 644 "$here/vizamba.png" "$icons/vizamba.png"
sed "s|^Exec=.*|Exec=\"$bin/vizamba\"|" "$here/vizamba.desktop" > "$apps/vizamba.desktop"
chmod 644 "$apps/vizamba.desktop"
install -m 755 "$here/uninstall.sh" "$own/uninstall.sh"
printf '%s\n' "$prefix" > "$own/installed"

# The program was called SoundEra: what that install left is taken away.
old="$prefix/share/soundera"
# (Its marker lies with its data, so it is gone from there if Vizamba was started before this; the menu entry still tells.)
if [ -f "$old/installed" ] || grep -qsF "Exec=\"$bin/soundera\"" "$apps/soundera.desktop"; then
    rm -f "$apps/soundera.desktop" "$icons/soundera.png" "$old/installed" "$old/uninstall.sh"
    rmdir "$old" 2>/dev/null || true
    # A copy updating itself starts again under the old name; the link also keeps your own shortcuts working.
    ln -sfn vizamba "$bin/soundera"
fi

command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$apps" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t -f "$prefix/share/icons/hicolor" >/dev/null 2>&1 || true
command -v kbuildsycoca6 >/dev/null 2>&1 && kbuildsycoca6 >/dev/null 2>&1 || true

say "Vizamba is installed in $prefix."
say "Start it from your application menu, or run: $bin/vizamba"
case ":$PATH:" in
    *":$bin:"*) ;;
    *) say "($bin is not in your PATH, so the command above needs its full path.)" ;;
esac
say "To remove it: $own/uninstall.sh"
