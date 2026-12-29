# In-app updates (Kotlin desktop client)

Windows (`.msi`) and Debian/Ubuntu (`.deb`). Code: `rust/ledgera_engine/updater`, UniFFI surface in
`kotlin_ffi/src/updater_ffi.rs`, UI in `settings/Update{ViewModel,Section}.kt`.

## How an update goes

1. **Check**, once a day or by button: the app reads `beta.json` from the `update-feed` branch. The file
   carries the manifest as text and its signature. The signature is checked against the keys in
   `updater/keys/update-keys.txt` before anything is parsed; a manifest with a lower `sequence` than one
   seen before is refused.
2. **Download**, in the background unless turned off: the new installer *and the installer of the running
   version*, both checked by size and SHA-256. Broken downloads are continued. A build that is not in the
   feed has no way back, so it is only offered the release page.
3. **Install**, only by "Restart and update": every ledger is copied (SQLite backup API and an integrity
   check), `job.json` is written, a copy of `ledgera-update-helper` is started from the updates folder, and
   the app quits.
4. **The helper** waits for the app, holds the app's single-instance lock, runs `msiexec` with the current
   folder as `INSTALLDIR`, and starts the new version.
5. **Confirmation**: the new version calls `confirm_started` once the first screen has loaded. If it ends
   with an error twice, or says that it cannot open the ledger, the helper installs the previous version and
   puts the ledger copies back. The ledger the new version left is kept as `ledgera.db.from-update-<id>`.
   After a confirmed start nothing is rolled back.

An update interrupted by a power cut continues at the next logon (`RunOnce`; on Linux
`~/.config/autostart/ledgera-update.desktop`).

Everything lives in `%LOCALAPPDATA%\Ledgera\updates` (`~/.local/share/Ledgera/updates`): `state.json`, `job.json`, `files/`, `data/` (three
latest sets of copies).

## Linux

- Offered only to a copy that dpkg installed (`/var/lib/dpkg/info/<package>.list`), on amd64, with `pkexec`
  and `apt-get` present. Any other copy, the `.rpm` and the AppImage included, says that it is updated by hand.
- The helper copy in the updates folder starts **the one in the program folder** through `pkexec`
  (`--install-package <channel file> <package>`), so the desktop asks for the administrator's password once
  the app has closed. The copy itself never runs as root: any program of the user could replace it. The
  helper is refused unless only root can write to it and to every folder above it. Compose drops the
  permissions of app resources, so `packageDeb` makes the helper in the package executable again.
- As root the helper does nothing but `--install-package`: started any other way it ends at once, before it
  opens the updates folder. An app that itself runs as root is therefore not offered updates.
- The part that runs as root trusts no argument: it copies the package to a folder only root can open, checks
  the signature of the channel file (`updates/feed.json`, saved with the job) with the keys built into it,
  and goes on only if the file lists a package of that size and SHA-256. Then it runs `dpkg --configure -a`
  and `apt-get install --reinstall --allow-downgrades`. Its output is in `updates/installer.log`.
- When a version is brought back, the helper of the new version is the installed one, so the arguments of
  `--install-package` must stay the same between versions.
- A closed password dialog (pkexec's 126) means "cancelled": the running version opens again, nothing changed.
  A wrong password or no password dialog (127) is a failed installation with the same end.
- Bringing the previous version back needs the password again. A message says so first (zenity, kdialog or
  notify-send), and a dialog closed by mistake is shown once more.
- An installation counts as complete only when dpkg says `install ok installed`: a power cut in the middle
  leaves files of both versions, and the next logon installs the package again.

## Facts about the installer

Measured by `tools/updater/probe-msi.ps1`:

- The jpackage MSI removes the old version **before** it installs the new one: a failure leaves no program.
- Without `INSTALLDIR` an upgrade goes to the default folder, not to the one the user chose.
- It deletes **the whole program folder**, foreign files included, on upgrade and on uninstall. Data must
  never be inside it; the updater refuses to run if it is. The stable build must not be installed to
  `%LOCALAPPDATA%\Ledgera`, which is the data folder.

## Ledger version

`LEDGER_VERSION` (`storage/src/data_version.rs`, SQLite `user_version`) must be raised when an older build
could misread or damage the ledger. An older build then refuses to open the file.

With several profiles every ledger and `profiles.json` are copied. The open ledger is copied through
SQLite and checked; the others are not in use and are copied as they lie, so a locked or damaged one does
not hold an update up.

An encrypted ledger is copied encrypted, with its `.key` file. A ledger that is locked because its key is
missing does not take the update back: the locked screen confirms the new version (ADR 0013).

## Publishing

One-time setup by the owner:

1. `tools/updater/setup-keys.ps1` makes `working.key` and `spare.key` with their public halves in
   `Documents\Ledgera-update-keys`. The spare one is moved offline.
2. Both public keys go to `updater/keys/update-keys.txt`, the working one first.
3. GitHub environment `release` with a required reviewer (check that it is saved: without it a release goes out at once) and the secrets `LEDGERA_UPDATE_KEY` (the text of
   `working.key`) and `LEDGERA_UPDATE_KEY_PASSWORD`.
4. Immutable releases turned on in the repository settings.
5. A free VirusTotal API key as the repository secret `VIRUSTOTAL_API_KEY` (not in the environment: the scan
   runs before the approval).

Releases get the tag `ledgera-<version>`; `v3.0.0-beta.1` is a branch name.

A release: write `docs/releases/<version>.json`, run "Kotlin Installers" with that version, approve the
`release` environment. The feed is pushed last. `ledgera-release withdraw` makes a feed that stops offering
the latest version; whoever installed it keeps it.

Before the approval `.github/workflows/virustotal.yml` scans the `.msi`, the `.deb` and the programs inside
the `.msi`; the links are in the run's summary. A detection by Microsoft or by three engines stops the
release, fewer are a warning (`BLOCKING_COUNT` goes back to 2 once releases are signed: until then APEX and
Bkav flag the unsigned update helper). A program inside whose scan does not finish is a warning too: the
`.msi` holds it. A false positive is reported to the engine that made it (VirusTotal cannot remove it); once
it answers, "Re-run failed jobs" analyses the same files again. VirusTotal shares what it scans with
antivirus vendors.

```json
{
  "important": false,
  "reason": { "ru": "", "en": "", "kk": "" },
  "notes": { "ru": ["…"], "en": ["…"], "kk": ["…"] }
}
```

## Checks

- `cargo test -p ledgera_engine_updater`: the feed, downloads and every way an installation can end.
- `.github/workflows/updater-check.yml`: two real installers on Windows and two real packages on Ubuntu, one
  update confirmed by the app and one taken back together with the ledger.
