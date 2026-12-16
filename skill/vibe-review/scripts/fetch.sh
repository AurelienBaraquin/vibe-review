#!/bin/sh
# Vibe Review fetch script (POSIX sh: Git Bash, WSL, Linux, macOS).
#
# Usage: fetch.sh <source>... [k=<key> h=<sha256>]
#   <source> is tried in order until one works:
#     C:\...\<id> or /path/<id>   review folder on this machine (or WSL)
#     git:<branch>                sealed review on a branch of the repo's origin
#     https://...                 sealed review served by the Vibe Review app
#     file.vibereview             review exported from the app
#   k= and h= open sealed reviews: decryption key and SHA-256 of the file.
#
# Copies the review into ./.vibe-review/<id>/, makes sure it is git-ignored,
# and prints review.md. Needs: tar; openssl or node for sealed reviews.
set -eu

say() { echo "Vibe Review: $*" >&2; }

key=
sum=
sources=
for arg in "$@"; do
  case "$arg" in
    k=*) key=${arg#k=} ;;
    h=*) sum=${arg#h=} ;;
    "") ;;
    *) sources="$sources
$arg" ;;
  esac
done
if [ -z "$sources" ]; then
  echo "usage: fetch.sh <source>... [k=<key> h=<sha256>]" >&2
  exit 2
fi

work=$(mktemp -d 2>/dev/null || mktemp -d -t vibe-review)
trap 'rm -rf "$work"' EXIT INT TERM

# ---- helpers ---------------------------------------------------------------

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d' ' -f1
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | cut -d' ' -f1
  elif command -v openssl >/dev/null 2>&1; then
    openssl dgst -sha256 -r "$1" | cut -d' ' -f1
  elif command -v node >/dev/null 2>&1; then
    node -e 'process.stdout.write(require("crypto").createHash("sha256").update(require("fs").readFileSync(process.argv[1])).digest("hex"))' "$1"
  else
    return 1
  fi
}

# decrypt <in> <out>: openssl enc -aes-256-cbc -pbkdf2 -iter 100000 -md sha256
decrypt() {
  if command -v openssl >/dev/null 2>&1 &&
    VR_KEY=$key openssl enc -d -aes-256-cbc -pbkdf2 -iter 100000 -md sha256 \
      -pass env:VR_KEY -in "$1" -out "$2" 2>/dev/null; then
    return 0
  fi
  command -v node >/dev/null 2>&1 || return 1
  VR_KEY=$key node -e '
const c = require("crypto"), f = require("fs");
const d = f.readFileSync(process.argv[1]);
if (d.subarray(0, 8).toString() !== "Salted__") process.exit(1);
const kv = c.pbkdf2Sync(process.env.VR_KEY, d.subarray(8, 16), 100000, 48, "sha256");
const x = c.createDecipheriv("aes-256-cbc", kv.subarray(0, 32), kv.subarray(32));
f.writeFileSync(process.argv[2], Buffer.concat([x.update(d.subarray(16)), x.final()]));
' "$1" "$2" 2>/dev/null
}

download() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --retry 2 -o "$2" "$1"
  elif command -v wget >/dev/null 2>&1; then
    wget -q -O "$2" "$1"
  elif command -v node >/dev/null 2>&1; then
    node -e 'fetch(process.argv[1]).then(async r=>{if(!r.ok)process.exit(1);require("fs").writeFileSync(process.argv[2],Buffer.from(await r.arrayBuffer()))}).catch(()=>process.exit(1))' "$1" "$2"
  else
    say "no curl, wget or node to download the review."
    return 1
  fi
}

# open_sealed <file>: check, decrypt and unpack into $work/out; sets $src.
open_sealed() {
  if [ -z "$key" ] || [ -z "$sum" ]; then
    say "the k= and h= parts of the command are missing: paste the whole command."
    return 1
  fi
  got=$(sha256 "$1") || { say "no tool to check the SHA-256 (sha256sum, shasum, openssl, node)."; return 1; }
  if [ "$got" != "$sum" ]; then
    say "the downloaded review does not match the command (SHA-256 differs); refusing it."
    return 1
  fi
  if ! decrypt "$1" "$work/review.tgz"; then
    say "cannot decrypt the review: needs openssl 1.1.1+ or node."
    return 1
  fi
  rm -rf "$work/out" && mkdir -p "$work/out"
  tar -xzf "$work/review.tgz" -C "$work/out"
  top=$(tar -tzf "$work/review.tgz" | head -n 1 | cut -d/ -f1)
  if [ -n "$top" ] && [ -f "$work/out/$top/review.md" ]; then
    src="$work/out/$top"
    return 0
  fi
  say "the review archive has no review.md."
  return 1
}

# ---- try each source -------------------------------------------------------

src=
set -f
old_ifs=$IFS
IFS='
'
for s in $sources; do
  IFS=$old_ifs
  case "$s" in
    git:*)
      branch=${s#git:}
      if ! git rev-parse --git-dir >/dev/null 2>&1; then
        say "not in a git repository: cannot read '$branch'."
      elif git fetch -q origin "refs/heads/$branch" 2>"$work/git.err" &&
        git show "FETCH_HEAD:review.vr" >"$work/review.vr" 2>/dev/null; then
        open_sealed "$work/review.vr" && break
      else
        say "cannot fetch branch '$branch' from origin (expired, or another repo?)."
      fi
      ;;
    http://*|https://*)
      # A new link can take a few minutes to be reachable: retry for ~4 min.
      tries=0
      until download "$s" "$work/review.vr" 2>/dev/null; do
        tries=$((tries + 1))
        if [ "$tries" -ge 16 ]; then
          break
        fi
        [ "$tries" = 1 ] && say "waiting for the link to answer (new links can take a few minutes)…"
        sleep 15
      done
      if [ "$tries" -lt 16 ]; then
        open_sealed "$work/review.vr" && break
      else
        say "the link does not answer (already downloaded, closed, or older than 15 min)."
        say "In Vibe Review, open the review in the history and copy the command again."
      fi
      ;;
    *.vibereview)
      f=$s
      case "$f" in
        [A-Za-z]:\\*|[A-Za-z]:/*)
          if command -v wslpath >/dev/null 2>&1; then f=$(wslpath -u "$f")
          elif command -v cygpath >/dev/null 2>&1; then f=$(cygpath -u "$f"); fi ;;
      esac
      if [ -f "$f" ]; then
        # 121-byte header "vibereview1 <key> <sha256>\n", then the sealed bytes.
        IFS=' ' read -r magic key sum <"$f" || true
        if [ "$magic" = vibereview1 ]; then
          tail -c +122 "$f" >"$work/review.vr"
          open_sealed "$work/review.vr" && break
        else
          say "'$s' is not a Vibe Review export."
        fi
      else
        say "no file '$s'."
      fi
      ;;
    *)
      p=$s
      case "$p" in
        [A-Za-z]:\\*|[A-Za-z]:/*)
          if command -v wslpath >/dev/null 2>&1; then p=$(wslpath -u "$p")
          elif command -v cygpath >/dev/null 2>&1; then p=$(cygpath -u "$p"); fi ;;
      esac
      if [ -f "$p/review.md" ]; then
        src=$p
        break
      fi
      ;;
  esac
  IFS='
'
done
IFS=$old_ifs
set +f

if [ -z "$src" ]; then
  say "could not get the review from any source."
  say "Same machine: the folder must be readable here. Remote agent: turn on"
  say "'Agent runs elsewhere' in Vibe Review, then paste the new command."
  exit 1
fi

# ---- copy into the project -------------------------------------------------

id=$(basename "$src")
dest=".vibe-review/$id"
rm -rf "$dest"
mkdir -p ".vibe-review"
cp -R "$src" "$dest"
rm -f "$dest/audio.wav"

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
# Open points left by the agent after the previous review (SKILL.md section 4).
prev=
for d in .vibe-review/*/; do
  d=${d%/}
  [ "$d" = "$dest" ] && continue
  [ -f "$d/checklist.md" ] && prev=$d
done
if [ -n "$prev" ] && grep -q '^- \[ \]' "$prev/checklist.md"; then
  echo "Open points from the previous review ($(basename "$prev")):"
  grep '^- \[ \]' "$prev/checklist.md"
fi
echo "----------------------------------------------------------------"
cat "$dest/review.md"
