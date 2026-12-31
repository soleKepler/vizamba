#!/bin/sh
set -eu

prefix=""
while [ $# -gt 0 ]; do
    case "$1" in
        --prefix) prefix="${2:?--prefix needs a folder}"; shift 2 ;;
        -h|--help) echo "Removes Vizamba. Your library, settings and cache are left alone."; exit 0 ;;
        *) echo "Unknown option: $1" >&2; exit 1 ;;
    esac
done

if [ -z "$prefix" ]; then
    here="$(cd "$(dirname "$0")" && pwd)"
    if [ -f "$here/installed" ]; then
        prefix="$(cat "$here/installed")"
    else
        prefix="${HOME}/.local"
    fi
fi

rm -f "$prefix/bin/vizamba" \
      "$prefix/share/applications/vizamba.desktop" \
      "$prefix/share/icons/hicolor/256x256/apps/vizamba.png" \
      "$prefix/share/vizamba/installed"
rm -f "$prefix/share/vizamba/uninstall.sh"
# The link under the old name, left by an update from SoundEra.
if [ "$(readlink "$prefix/bin/soundera" 2>/dev/null)" = vizamba ]; then rm -f "$prefix/bin/soundera"; fi
rmdir "$prefix/share/vizamba" 2>/dev/null || true

command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$prefix/share/applications" >/dev/null 2>&1 || true

echo "Vizamba is removed from $prefix."
echo "Your library, settings and cache are still in ~/.local/share/vizamba and ~/.config/vizamba; delete them too if you want a clean slate."
