#!/bin/sh
# Installs the /vibe-review skill (POSIX sh: Linux, macOS, WSL, Git Bash).
#
#   curl -fsSL https://raw.githubusercontent.com/AurelienBaraquin/vibe-review/main/skill/install.sh | sh
#   curl -fsSL .../skill/install.sh | sh -s -- --repo     # into the current repo
#
# Global (default): ~/.claude/skills (Claude Code, also read by Cursor) and
#   ~/.codex/skills when Codex is installed.
# --repo: .claude/skills and .agents/skills (Codex) of the current repository,
#   to commit so cloud sessions have the skill.
set -eu

RAW="https://raw.githubusercontent.com/AurelienBaraquin/vibe-review/main/skill/vibe-review"
FILES="SKILL.md scripts/fetch.sh"

mode=global
case "${1:-}" in
  --repo) mode=repo ;;
  --global | "") ;;
  *) echo "usage: install.sh [--global | --repo]" >&2; exit 2 ;;
esac

# From a checkout (sh skill/install.sh) or downloaded.
src=
case "$0" in
  */install.sh) [ -f "$(dirname "$0")/vibe-review/SKILL.md" ] && src="$(cd "$(dirname "$0")" && pwd)/vibe-review" ;;
esac

get() { # get <file> <dest>
  mkdir -p "$(dirname "$2")"
  if [ -n "$src" ]; then
    cp "$src/$1" "$2"
  elif command -v curl >/dev/null 2>&1; then
    curl -fsSL "$RAW/$1" -o "$2"
  else
    wget -q -O "$2" "$RAW/$1"
  fi
}

install_to() {
  for f in $FILES; do
    get "$f" "$1/vibe-review/$f"
  done
  echo "Installed: $1/vibe-review"
}

if [ "$mode" = repo ]; then
  root=$(git rev-parse --show-toplevel 2>/dev/null) || { echo "Not in a git repository." >&2; exit 1; }
  install_to "$root/.claude/skills"
  install_to "$root/.agents/skills"
  echo "Commit them so cloud sessions get the skill:"
  echo "  git add .claude/skills/vibe-review .agents/skills/vibe-review"
else
  install_to "$HOME/.claude/skills"
  [ -d "$HOME/.codex" ] && install_to "$HOME/.codex/skills"
fi
echo "Use it: paste the /vibe-review command copied by the Vibe Review app."
