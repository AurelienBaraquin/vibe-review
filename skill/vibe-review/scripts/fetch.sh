#!/bin/sh
# Vibe Review fetch script.
# Usage: fetch.sh <source>
#   <source> = path to a review folder (Windows or POSIX form).
# Copies the review into ./.vibe-review/<id>/, makes sure it is git-ignored,
# and prints review.md.
set -eu

if [ $# -lt 1 ] || [ -z "$1" ]; then
  echo "usage: fetch.sh <review folder>" >&2
  exit 2
fi
src=$1

# Windows path (C:\... or C:/...) seen from WSL or Git Bash → POSIX path.
case "$src" in
  [A-Za-z]:\\*|[A-Za-z]:/*)
    if command -v wslpath >/dev/null 2>&1; then
      src=$(wslpath -u "$src")
    elif command -v cygpath >/dev/null 2>&1; then
      src=$(cygpath -u "$src")
    fi
    ;;
esac

if [ ! -f "$src/review.md" ]; then
  echo "Vibe Review: no review.md in '$src'." >&2
  echo "Is the agent running on the same machine (or WSL) as the Vibe Review app?" >&2
  exit 1
fi

id=$(basename "$src")
dest=".vibe-review/$id"
rm -rf "$dest"
mkdir -p ".vibe-review"
cp -R "$src" "$dest"

# Keep reviews out of git.
if root=$(git rev-parse --show-toplevel 2>/dev/null); then
  ignore="$root/.gitignore"
  if ! grep -qxF ".vibe-review/" "$ignore" 2>/dev/null; then
    [ -s "$ignore" ] && [ -n "$(tail -c1 "$ignore")" ] && echo >>"$ignore"
    echo ".vibe-review/" >>"$ignore"
  fi
fi

echo "Vibe Review copied to $dest"
echo "Images: $dest/captures/"
[ -d "$dest/replays" ] && echo "Replays: $dest/replays/"
echo "----------------------------------------------------------------"
cat "$dest/review.md"
