#!/usr/bin/env bash
# Starts an installed Ledgera (or an AppImage) with empty data folders of its own and checks that it
# makes its ledger and keeps running. Needs Xvfb.
#
# Usage: try-start.sh <program>
set -euo pipefail
program=$(realpath -s "$1")
work=$(mktemp -d)
export HOME="$work/home" XDG_DATA_HOME="$work/data" XDG_CACHE_HOME="$work/cache" XDG_CONFIG_HOME="$work/config"
mkdir -p "$HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME"
# These machines have no graphics card.
export SKIKO_RENDER_API=SOFTWARE LIBGL_ALWAYS_SOFTWARE=1

# Not xvfb-run: openSUSE has none. Xvfb picks a free display and writes its number once it is ready.
mkfifo "$work/display"
Xvfb -displayfd 3 -screen 0 1600x900x24 -nolisten tcp 3>"$work/display" 2>"$work/xvfb.log" &
xvfb=$!
app=
stop() {
  [[ -z "$app" ]] || kill -- "-$app" 2>/dev/null || true
  kill "$xvfb" 2>/dev/null || true
  wait 2>/dev/null || true
  rm -rf "$work"
}
trap stop EXIT
read -r number <"$work/display" || { cat "$work/xvfb.log"; exit 1; }
export DISPLAY=":$number"
setsid "$program" >"$work/app.log" 2>&1 &
app=$!
fail() {
  echo "::error title=$(basename "$program")::$1"
  tail -n 40 "$work/app.log"
  exit 1
}

for ((second = 0; ; second++)); do
  [[ -f "$XDG_DATA_HOME/Ledgera/v3/ledgera.db" ]] && break
  kill -0 "$app" 2>/dev/null || fail "ended before it made a ledger"
  ((second < 90)) || fail "no ledger after 90 s"
  sleep 1
done
sleep 10
kill -0 "$app" 2>/dev/null || fail "stopped by itself"
echo "$(basename "$program"): ledger after $second s, still running"
