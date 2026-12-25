#!/usr/bin/env bash
# Updates one real Ledgera package to the next on this computer, then lets the
# new version fail and checks that the previous one comes back with its ledger.
# The Linux twin of try-update.ps1, for a throwaway machine (CI): it uses the
# real program and data folders and lets this user install without a password.
#
# The two packages trust a key made here and a server on this computer, so they
# are never published. Run from the repository root; needs a display (xvfb-run).
set -euo pipefail
[[ -n "${CI:-}" ]] || { echo "This script replaces the installed Ledgera beta and its data: CI only." >&2; exit 1; }

old_build=901
new_build=902
work="$RUNNER_TEMP/try-update"
served="$work/served"
engine=rust/ledgera_engine
launcher=/opt/ledgera-beta/bin/LedgeraBeta
helper=/opt/ledgera-beta/lib/app/resources/ledgera-update-helper
data="${XDG_DATA_HOME:-$HOME/.local/share}/Ledgera"
ledger="$data/v3/ledgera.db"
updates="$data/updates"
lock="${XDG_CACHE_HOME:-$HOME/.cache}/ledgera/ledgera-desktop.lock"
source=http://127.0.0.1:8765/
export LIBGL_ALWAYS_SOFTWARE=1
mkdir -p "$served"

report() { echo "::notice title=$1::$2"; }
fail() {
  local job="no job"
  [[ -f "$updates/job.json" ]] && job=$(jq -c '{stage, starts, reason, installer_code}' "$updates/job.json")
  echo "::error title=$1::installed=$(installed_build) job=$job running=$(pgrep -a -f 'ledgera-update-helper|LedgeraBeta|apt-get' | tr '\n' ',') installer=$(tail -n 5 "$updates/installer.log" 2>/dev/null | tr '\n' '|') app=$(tail -n 12 "$work/app.log" 2>/dev/null | tr '\n' '|')"
  exit 1
}
trap 'fail "line $LINENO"' ERR

installed_build() { dpkg-query --show --showformat='${Status} ${Version}' ledgera-beta 2>/dev/null | sed -n 's/^install ok installed 3\.0\.//p'; }
app_runs() { pgrep -f "^$launcher" >/dev/null; }
stop_app() { pkill -9 -f "^$launcher" || true; sleep 1; }
is_installed() { [[ "$(installed_build)" == "$1" ]]; }
no_job() { [[ ! -f "$updates/job.json" ]]; }
came_back() { compgen -G "$ledger.from-update-*" >/dev/null && is_installed "$old_build"; }
has_ledger() { [[ -f "$ledger" ]]; }

# wait_until <what> <seconds> <command...>: sets `took`.
wait_until() {
  local what=$1 limit=$2 start=$SECONDS
  shift 2
  until "$@"; do
    (( SECONDS - start < limit )) || fail "$what: not within $limit s"
    sleep 0.5
  done
  took=$((SECONDS - start))
}

install_old() {
  stop_app
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -y --allow-downgrades "$served/$old_build.deb" >"$work/apt.log" 2>&1
  is_installed "$old_build"
}

# Nobody is there to enter a password. Both formats: polkit before and after 0.106.
sudo mkdir -p /etc/polkit-1/localauthority/50-local.d /etc/polkit-1/rules.d
printf '[Ledgera test]\nIdentity=unix-user:%s\nAction=org.freedesktop.policykit.exec\nResultAny=yes\nResultInactive=yes\nResultActive=yes\n' "$USER" \
  | sudo tee /etc/polkit-1/localauthority/50-local.d/ledgera-test.pkla >/dev/null
printf 'polkit.addRule(function(action, subject) { if (action.id == "org.freedesktop.policykit.exec" && subject.user == "%s") return polkit.Result.YES; });\n' "$USER" \
  | sudo tee /etc/polkit-1/rules.d/49-ledgera-test.rules >/dev/null
[[ "$(pkexec /usr/bin/id -u)" == 0 ]]
# GitHub's machines let everyone write to /opt, and then the helper refuses to start as root.
sudo chmod 755 /opt

# The key and the packages that trust it.
export LEDGERA_UPDATE_KEY_PASSWORD='only for this run'
cargo build -q --release --manifest-path "$engine/Cargo.toml" -p ledgera_engine_updater --features release-tool --bin ledgera-release
"$engine/target/release/ledgera-release" keygen "$work/secret.key" "$work/public.key"
LEDGERA_UPDATE_KEY=$(cat "$work/secret.key")
LEDGERA_UPDATE_TEST_KEY=$(cat "$work/public.key")
export LEDGERA_UPDATE_KEY LEDGERA_UPDATE_TEST_KEY LEDGERA_UPDATE_TEST_SOURCE=$source
# Again: the trusted key is compiled in, and the tool checks its own feed with it.
cargo build -q --release --manifest-path "$engine/Cargo.toml" -p ledgera_engine_updater --features release-tool --bin ledgera-release
cp "$engine/target/release/ledgera-release" "$work/"
echo '{"notes":{"ru":["Проверка"],"en":["Test"],"kk":["Тексеру"]}}' >"$work/notes.json"
for build in "$old_build" "$new_build"; do
  ./gradlew :ledgera-ui:packageDeb "-Pledgera.packageVersion=3.0.$build" "-Pledgera.version=3.0.0-test.$build" --no-daemon
  cp kotlin/ledgera-ui/build/compose/binaries/main/deb/*3.0."$build"*.deb "$served/$build.deb"
  current=()
  [[ -f "$served/beta.json" ]] && current=(--feed "$served/beta.json")
  # The feed, as the release job writes it.
  "$work/ledgera-release" publish --channel beta --version "3.0.0-test.$build" --build "$build" \
    --page "${source}page" --files-url "${source%/}" --published "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
    --notes "$work/notes.json" --file "linux-x64-deb=$served/$build.deb" "${current[@]}" --out "$served/beta.json"
done
cargo build -q --release --manifest-path "$engine/Cargo.toml" -p ledgera_engine_updater --example try_update
driver="$engine/target/release/examples/try_update"
python3 -m http.server 8765 --bind 127.0.0.1 --directory "$served" >/dev/null 2>&1 &
server=$!
trap 'stop_app; kill "$server" || true' EXIT

# The old version makes a ledger of its own.
install_old
setsid "$launcher" >"$work/app.log" 2>&1 &
wait_until "first start" 90 has_ledger
sleep 10
app_runs || fail "the app stopped by itself"
stop_app
report "old version" "build=$(installed_build) ledger after $took s"

# As root it installs nothing that the signed channel file does not list.
cp "$served/$new_build.deb" "$work/changed.deb"
echo changed >>"$work/changed.deb"
if pkexec "$helper" --install-package "$served/beta.json" "$work/changed.deb" 2>"$work/refused.log"; then
  fail "a changed package was accepted"
fi
grep -q "could not be installed: invalid data" "$work/refused.log" || fail "refused for another reason: $(tail -n 3 "$work/refused.log" | tr '\n' '|')"
is_installed "$old_build"
report "changed package" "refused"

# Everything else the helper does belongs to the user, never to root.
mkdir "$work/as-root"
if pkexec "$helper" "$work/as-root" 2>"$work/refused.log"; then
  fail "the helper carried out an update as root"
fi
grep -q "only --install-package may run as root" "$work/refused.log" || fail "refused for another reason: $(tail -n 3 "$work/refused.log" | tr '\n' '|')"
[[ -z "$(ls -A "$work/as-root")" ]] || fail "the helper wrote to the updates folder as root"
report "update as root" "refused"

# A good update: installed, started, confirmed by the app itself.
"$driver" "$updates" "$launcher" "$ledger" "$lock"
wait_until "update installed" 180 is_installed "$new_build"
installed=$took
wait_until "update confirmed by the app" 120 no_job
app_runs || fail "the app stopped by itself"
[[ ! -e "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/ledgera-update.desktop" ]]
report "update" "installed after $installed s, confirmed after $took s, build=$(installed_build)"

# A bad one: the new version cannot open the ledger.
install_old
"$driver" "$updates" "$launcher" "$ledger" "$lock" spoil
wait_until "previous version brought back" 300 came_back
back=$took
wait_until "old version reports the return" 120 no_job
version=$(python3 -c 'import sqlite3,sys; print(sqlite3.connect(sys.argv[1]).execute("pragma user_version").fetchone()[0])' "$ledger")
skipped=$(jq .skipped "$updates/state.json")
[[ "$version" == 1 && "$skipped" == "$new_build" ]] || fail "ledger version $version, skipped $skipped"
report "rollback" "back after $back s, reported after $took s, build=$(installed_build), ledger restored"
