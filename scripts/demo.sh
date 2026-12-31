#!/usr/bin/env bash
# Vizamba against a made-up demo library, with throw-away settings, library and cache: your own are not touched,
# and it runs beside an installed Vizamba. Connect to the printed address with any user name and password.
# One thing is not isolated: the system keyring keeps the demo password, under that local address.
#
#   scripts/demo.sh [port]          a fresh start each time (the first-start setup shows)
#   KEEP=1 scripts/demo.sh [port]   keeps the demo's settings between runs, in target/demo
set -euo pipefail
cd "$(dirname "$0")/.."
port="${1:-4533}"

if [ -n "${KEEP:-}" ]; then
  home="$PWD/target/demo"; mkdir -p "$home"
else
  home="$(mktemp -d)"
fi

cargo build --locked -p vizamba-app --bin vizamba-app --example demo_server
./target/debug/examples/demo_server "$port" &
server=$!
trap 'kill "$server" 2>/dev/null || true; [ -n "${KEEP:-}" ] || rm -rf "$home"' EXIT
sleep 1
kill -0 "$server" || { echo "The demo server did not start (is port $port taken?)." >&2; exit 1; }

echo "Demo server: http://127.0.0.1:$port   (any user name and password)"
XDG_CONFIG_HOME="$home/config" XDG_DATA_HOME="$home/data" XDG_CACHE_HOME="$home/cache" ./target/debug/vizamba-app
