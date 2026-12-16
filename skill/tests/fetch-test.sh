#!/bin/sh
# End-to-end tests of skill/vibe-review/scripts/fetch.sh (run by CI).
# Usage: fetch-test.sh <seal command...>
#   The seal command takes <review dir> <out file> and prints "<key> <sha256>",
#   e.g. `cargo run -q -p vr-core --example seal --`.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
fetch="$here/../vibe-review/scripts/fetch.sh"
tmp=$(mktemp -d)
server=
cleanup() {
  status=$?
  if [ -n "$server" ]; then
    kill "$server" 2>/dev/null
    wait "$server" 2>/dev/null
  fi
  rm -rf "$tmp"
  exit "$status"
}
trap cleanup EXIT

id=2026-01-01T00-00-00_abcd
rev="$tmp/reviews/$id"
mkdir -p "$rev/captures"
printf '# Vibe Review\n\nhello [capture_01]\n' >"$rev/review.md"
echo '{}' >"$rev/meta.json"
printf 'png' >"$rev/captures/capture_01.png"
printf 'audio' >"$rev/audio.wav"

"$@" "$rev" "$tmp/review.vr" >"$tmp/keys"
read -r key sum <"$tmp/keys"

pass=0
check() { # check <name> <project dir>
  test -f "$2/.vibe-review/$id/review.md" || { echo "FAIL $1: no review.md"; exit 1; }
  test -f "$2/.vibe-review/$id/captures/capture_01.png" || { echo "FAIL $1: no capture"; exit 1; }
  test ! -e "$2/.vibe-review/$id/audio.wav" || { echo "FAIL $1: audio copied"; exit 1; }
  grep -qxF ".vibe-review/" "$2/.gitignore" || { echo "FAIL $1: not git-ignored"; exit 1; }
  echo "ok   $1"
  pass=$((pass + 1))
}
project() {
  d="$tmp/proj-$1"
  mkdir -p "$d" && git -C "$d" init -q
  echo "$d"
}

# 1. Local folder.
p=$(project local)
(cd "$p" && sh "$fetch" "$rev" >/dev/null)
check "local folder" "$p"

# 2. Git branch on origin (a local bare repo stands in for GitHub).
git init -q --bare "$tmp/origin.git"
pub="$tmp/publish"
mkdir -p "$pub" && cp "$tmp/review.vr" "$pub/"
git -C "$pub" init -q
git -C "$pub" -c user.name=t -c user.email=t@t add review.vr
git -C "$pub" -c user.name=t -c user.email=t@t commit -qm review
git -C "$pub" push -q "$tmp/origin.git" "HEAD:refs/heads/vibe-review/$id"
p=$(project git)
git -C "$p" remote add origin "$tmp/origin.git"
(cd "$p" && sh "$fetch" /not/here "git:vibe-review/$id" "k=$key" "h=$sum" >/dev/null)
check "git branch (after a missing local path)" "$p"

# 3. HTTPS-like download from a local server.
port=$((20000 + $$ % 20000))
(cd "$tmp" && exec python3 -m http.server "$port" --bind 127.0.0.1 >/dev/null 2>&1) &
server=$!
i=0
until curl -fs "http://127.0.0.1:$port/review.vr" -o /dev/null; do
  i=$((i + 1)); [ $i -gt 50 ] && { echo "FAIL: http server"; exit 1; }; sleep 0.1
done
p=$(project http)
(cd "$p" && sh "$fetch" "git:nope" "http://127.0.0.1:$port/review.vr" "k=$key" "h=$sum" >/dev/null 2>&1)
check "http download (after a missing branch)" "$p"

# 4. A changed hash is refused.
p=$(project tampered)
bad=$(printf '%s' "$sum" | tr '0123456789abcdef' '123456789abcdef0')
if (cd "$p" && sh "$fetch" "http://127.0.0.1:$port/review.vr" "k=$key" "h=$bad" >/dev/null 2>&1); then
  echo "FAIL tampered: accepted"; exit 1
fi
echo "ok   wrong hash refused"
pass=$((pass + 1))

# 5. .vibereview export: header line then the sealed bytes.
{ printf 'vibereview1 %s %s\n' "$key" "$sum"; cat "$tmp/review.vr"; } >"$tmp/review.vibereview"
p=$(project export)
(cd "$p" && sh "$fetch" "$tmp/review.vibereview" >/dev/null)
check ".vibereview file" "$p"

# 6. Piped like the self-contained command (curl ... | sh -s -- ...).
p=$(project piped)
(cd "$p" && sh -s -- "http://127.0.0.1:$port/review.vr" "k=$key" "h=$sum" <"$fetch" >/dev/null)
check "piped to sh -s" "$p"

# 7. Open points of an earlier review are shown.
p=$(project followup)
mkdir -p "$p/.vibe-review/2025-12-31T00-00-00_old"
printf '# Review old\n\n- [x] 1. done thing\n- [ ] 2. Tree position — needs clarification\n' \
  >"$p/.vibe-review/2025-12-31T00-00-00_old/checklist.md"
out=$(cd "$p" && sh "$fetch" "$rev")
echo "$out" | grep -q "Open points from the previous review" || { echo "FAIL followup: not shown"; exit 1; }
echo "$out" | grep -q "Tree position" || { echo "FAIL followup: point missing"; exit 1; }
echo "$out" | grep -q "done thing" && { echo "FAIL followup: done point shown"; exit 1; }
check "open points of the previous review" "$p"

kill "$server" 2>/dev/null || true
wait "$server" 2>/dev/null || true
server=
echo "all $pass fetch tests passed"
