#!/usr/bin/env bash
# Everything that must pass before a change goes to master. --android adds the phone app (needs the Android SDK and NDK).
set -euo pipefail
cd "$(dirname "$0")/.."

# Releases and the checks on GitHub build with this version; raise it here, in .github/workflows/ and in packaging/build-image together.
pinned=1.100.1
if [ "$(rustc --version | cut -d' ' -f2)" != "$pinned" ]; then
  echo "Note: GitHub checks with Rust $pinned, this is $(rustc --version | cut -d' ' -f2)." >&2
fi

cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace

if [ "${1:-}" = --android ]; then
  # Gradle does not run on the newest Java: take 21 or 17 where the distribution keeps them, unless JAVA_HOME says.
  if [ -z "${JAVA_HOME:-}" ]; then
    for jdk in /usr/lib/jvm/java-21-openjdk /usr/lib/jvm/java-17-openjdk; do
      if [ -x "$jdk/bin/java" ]; then export JAVA_HOME="$jdk"; break; fi
    done
  fi
  # The Rust part of the app is built with the NDK, found through ANDROID_HOME.
  if [ -z "${ANDROID_HOME:-}" ]; then
    ANDROID_HOME="$(sed -n 's/^sdk\.dir=//p' android/local.properties 2>/dev/null || true)"
    export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/sdk}"
  fi
  (cd android && ./gradlew :app:testDebugUnitTest :app:lintDebug :app:assembleDebug)
fi
echo "All checks passed."
