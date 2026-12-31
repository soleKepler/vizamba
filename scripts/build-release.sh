#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
here="$(pwd)"
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=${HOME}=home --remap-path-prefix=${HOME}/.cargo=cargo --remap-path-prefix=${HOME}/.rustup=rustup --remap-path-prefix=${here}=src"
# The C libraries built along the way (Opus) note their files' paths too; rustc's flags do not reach them.
export CFLAGS="${CFLAGS:-} -ffile-prefix-map=${HOME}=home -ffile-prefix-map=${here}=src"
# Cargo does not build Opus again for a changed CFLAGS, so a copy left by a plain `cargo build` would keep the paths.
cargo clean --release --quiet -p opusic-sys
cargo build --release --locked -p vizamba-app "$@"
bin="${CARGO_TARGET_DIR:-target}/release/vizamba-app"
if strings -n 6 "$bin" | grep -F -e "${HOME}" >/dev/null; then
    echo "The binary still contains the home folder path:" >&2
    strings -n 6 "$bin" | grep -F -e "${HOME}" | head -5 >&2
    exit 1
fi
echo "ok: $bin ($(du -h "$bin" | cut -f1))"
