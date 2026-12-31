#!/usr/bin/env bash
set -euo pipefail
version="$1"; binary="$2"; out="$3"; runtime="${4:-}"
here="$(cd "$(dirname "$0")" && pwd)"
dir="$(mktemp -d)/Vizamba.AppDir"
mkdir -p "$dir/usr/bin" "$out"
install -m 755 "$binary" "$dir/usr/bin/vizamba"
install -m 644 "$here/vizamba.desktop" "$dir/vizamba.desktop"
install -m 644 "$here/../vizamba.png" "$dir/vizamba.png"
cat > "$dir/AppRun" <<'RUN'
#!/bin/sh
here="$(dirname "$(readlink -f "$0")")"
exec "$here/usr/bin/vizamba" "$@"
RUN
chmod 755 "$dir/AppRun"
runtime_args=(); [ -n "$runtime" ] && runtime_args=(--runtime-file "$runtime")
ARCH=x86_64 appimagetool --no-appstream "${runtime_args[@]}" "$dir" "$out/Vizamba-${version}-x86_64.AppImage"
