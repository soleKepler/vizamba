#!/usr/bin/env bash
# The version of the commit that is checked out (used by the release workflow).
#
#   MAJOR.MINOR.PATCH<letter>.<build>   for example 0.3.1f.42
#
# The first three numbers start from the `version` in Cargo.toml and are moved on by the
# commit messages that came after the commit that last changed that line:
#   n: a new feature        -> MINOR + 1, PATCH = 0
#   f: / s: a fix           -> PATCH + 1
#   x!: (any letter + "!")  -> MAJOR + 1, MINOR = 0, PATCH = 0   (a breaking change)
#   d: / c: / m: / anything else -> the numbers stay (only the build number moves)
# The letter is the kind of the checked-out commit itself; the build number is the workflow
# run number and only ever goes up, so the updater can always tell which release is newer.
# Nothing is stored: the same commits always give the same version. Usage: next-version.sh RUN
set -euo pipefail
run="${1:?usage: next-version.sh RUN_NUMBER}"
core="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
IFS=. read -r major minor patch <<<"$core"
base="$(git log -1 --format=%H -G'^version = "[0-9]' -- Cargo.toml)"

kind() { # subject -> "letter bang"
  if [[ "$1" =~ ^([dfnscm])(!?): ]]; then echo "${BASH_REMATCH[1]} ${BASH_REMATCH[2]}"; else echo "m "; fi
}

while IFS= read -r subject; do
  read -r letter bang <<<"$(kind "$subject")"
  if [ -n "${bang:-}" ]; then
    major=$((major + 1)); minor=0; patch=0
  elif [ "$letter" = n ]; then
    minor=$((minor + 1)); patch=0
  elif [ "$letter" = f ] || [ "$letter" = s ]; then
    patch=$((patch + 1))
  fi
done < <(git log --first-parent --reverse --format=%s "${base}..HEAD")

read -r letter _ <<<"$(kind "$(git log -1 --format=%s HEAD)")"
echo "${major}.${minor}.${patch}${letter}.${run}"
