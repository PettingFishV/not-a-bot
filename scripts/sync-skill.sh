#!/bin/sh
# integrations/skill/not-a-bot is the only source of the skill; the Claude Code
# plugin ships a copy because a plugin cannot reach outside its own folder.
#   scripts/sync-skill.sh          rewrite the copy
#   scripts/sync-skill.sh --check  exit 1 when the copy differs (CI)
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
src="$root/integrations/skill/not-a-bot"
dst="$root/integrations/claude-code/plugin/skills/not-a-bot"
[ -f "$src/SKILL.md" ] || { echo "no skill at $src" >&2; exit 2; }
case "${1:-}" in
  --check)
    if diff -r "$src" "$dst"; then echo "ok: plugin skill matches its source"; exit 0; fi
    echo "plugin skill is stale: run scripts/sync-skill.sh and commit" >&2
    exit 1 ;;
  "")
    rm -rf "$dst"
    mkdir -p "$dst"
    cp -R "$src/." "$dst/"
    echo "synced $dst" ;;
  *) echo "usage: $0 [--check]" >&2; exit 2 ;;
esac
