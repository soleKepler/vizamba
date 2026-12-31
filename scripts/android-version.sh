#!/usr/bin/env bash
# The version of the Android app (its own line, apart from the desktop's): MAJOR.MINOR.PATCH, for example 1.0.7.
#
# MAJOR.MINOR is the line in android/VERSION (changed by hand for a new feature or a big change). PATCH counts the
# commits that touched the Android app or its Rust bridge since the commit that last changed that file, so it only ever
# goes up between two changes of the file and the same commits always give the same version. Nothing is stored.
#
#   android-version.sh          prints 1.0.7
#   android-version.sh code     prints the number Android compares (versionCode): it always goes up with the version
set -euo pipefail
core="$(tr -d '[:space:]' < android/VERSION)"
IFS=. read -r major minor <<<"$core"
base="$(git log -1 --format=%H -- android/VERSION)"
patch="$(git rev-list --count "${base}..HEAD" -- android crates/soundera-android crates/vizamba-android 2>/dev/null || echo 0)"
if [ "${1:-}" = code ]; then
  # Above every code an earlier build used (the first builds used small numbers), and room for 1000 patches and 100 minors.
  echo $((1000000 + major * 100000 + minor * 1000 + patch))
else
  echo "${major}.${minor}.${patch}"
fi
