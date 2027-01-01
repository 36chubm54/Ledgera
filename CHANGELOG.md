# Changelog

All notable changes to this project will be documented in this file.

The format is based on Keep a Changelog.
This project adheres to Semantic Versioning.

---

## [Unreleased]

### Security

- Sync server: device-to-device messages waiting for an account are limited (100, 1 MB in all), and so are its ledgers (100); both could fill the server's disk past the quota. The quota itself holds when several requests come at once. A device revoked while it waits for changes gets nothing more. With `LEDGERA_RELAY_TRUST_FORWARDED_FOR` the server takes the last address of `X-Forwarded-For`, so a forged one no longer passes the sign-in limits, and an IPv6 /64 counts as one address.
- Local-network sync: one computer can hold at most 8 of the 32 connections, and a connection has a time limit however slowly it sends. Invented devices no longer fill the list of nearby ones (64 at most; paired devices always get in).
- `rusqlite` is updated to 0.41 (SQLite with fixes for damaged database files), `zip` to 9.10 and `rust_xlsxwriter` to 0.107.
- GitHub Actions used by the Kotlin, Rust, updater and relay workflows are pinned to commits.
- Currency rates: each provider gets only its own API key. One key used to serve the whole chain, so when the primary provider failed its key went to the fallback one. A custom provider restored from a backup is off until you test it again on this device: the backup may come from someone else and name any address. `CurrencyRefreshRequest` has a separate `fallback_api_key`.
- Kotlin Desktop unpacks the Rust library into the user's own data folder (`native`), not the shared temporary folder, and uses a file already there only when it is the same library byte for byte. On a shared Linux computer another user could have put their own library in its place.
- XLSX import checks the size of the table and of the unpacked file before taking memory: a file of a few kilobytes could use up all of it. Only `.xlsx` workbooks are read. `calamine` is updated to 0.41 and `quick-xml` to 0.42, which fix known crashes on damaged files. `serde_json` is updated to 1.0.157, which fixes known vulnerabilities.
- Kotlin Desktop: the optional shortcut trace (`ledgera.trace.hotkeys`) no longer writes what is typed (digits of amounts, letters of descriptions) to its file, only shortcuts and keys that type nothing. It is written off the UI thread.
- Sync server: wrong sign-in codes count only against the sign-in they were typed for. Anyone who knew the email could lock its owner out for an hour, or replace a mailed code with a new one. Signing in by email now needs this build of both the server and the app; devices already signed in stay signed in.
- Cloud sync: the service markers in the feed ("the group has a new key", "send your ledger again") are signed with the group key, and unsigned ones are ignored. The sync server, or a revoked device still signed in to the account, could ask every device to pair again or to upload everything over and over. Markers of earlier builds are ignored too: update every device.
- "Sign in with Google" always opens Google's own page. The address came from the sync server, which could have named a look-alike.
- Cloud sync checks the server address by the host a request really goes to. `http://localhost:1@other.host` passed as "this computer", so the device token would have gone to another server without encryption. Addresses with a user name, a query or a fragment are refused; `http://[::1]` now works.
- Kotlin Desktop updates on Linux: after the administrator's password, only the helper in the program folder runs as root, not its copy in the user's data folder, which another program of the user could have replaced. It checks the signature of the channel file itself and installs only a package listed there.
- Kotlin Desktop updates on Linux: as root the update helper only installs a signed package. Started any other way with root rights it stops at once, and an app that runs as root no longer offers to update itself.
- Sync: a lost or given-away device can be revoked ("Revoke" next to a paired device). The device is forgotten and this one moves to a new group key that the revoked device never gets; the other devices see "The other device changed the sync key: join its group again with a pairing code" and keep their ledgers when they do. New UniFFI call `sync_revoke_device`.
- Sync runs over TLS only: the plain-HTTP fallback for builds before TLS is gone, so an unsigned `/v1/info` can no longer keep an exchange or a pairing out of TLS. Plain HTTP on port 53319 gets the public info and `426` for the rest. Request signatures now cover `X-Ledgera-Device`, so a request cannot be passed off as another device's. Both devices need this build to sync.
- Sync no longer reserves memory for a response or request body by its `Content-Length` before the bytes arrive.

- Sync: "Revoke" now does the same from the paired devices and from the account: the device is signed out of the cloud and the group moves to a new key, also while offline (the sign-out is repeated until it succeeds). It then says that the old recovery key no longer works. "Forget" is gone: a forgotten device still had the key, kept getting the changes and came back into the list. UniFFI: `sync_forget_peer` and `relay_revoke_device` are removed, `sync_revoke_device` returns no key when the device is in no group.

### Added

- Kotlin Desktop: the wallets of the operations page have their total balance over them, as on a phone. It is not shown for a single wallet, and says when a wallet is left out for want of a rate. In Analytics the same kind of sum is now called money in wallets at the end of the period, because it depends on the period.
- Dashboard: a goal can count only the wallets and assets marked for it, in any currency (at the current rate). The form shows what they come to and says when a wallet is already marked for another goal; the card names them under the amount. A goal with nothing marked counts all the money in its currency, as before. Goals can be edited ("Edit", or the shortcut for editing on the dashboard). Update every device together: an earlier version stops exchanging and asks for an update once a goal has marked money. See ADR 0017.
- When another device deletes many operations here, for example after a restore on it, Ledgera first makes a copy of the ledger. The newest three are kept in Settings, Data, next to the entries from before a replacement.
- Android: the first build of a client (`kotlin/ledgera-android`), version 0.1.0. It opens a ledger of its own on the phone with the shared UI and the Rust engine. Sync, the cloud, encryption, currency rates and phone layouts are not there yet.
- Android 0.1.1: on a phone the sections stand in a bar at the bottom of the screen, with the less frequent ones under "More". Wide windows keep the side menu.
- Android 0.1.2: phones have a type scale and spacing of their own. Operations scrolls as one list with the filters folded away, Debts stands in one column, and the buttons of a screen take one line. The desktop looks as before.
- Android 0.1.3: forms and the first-launch wizard take the whole screen of a phone, with the buttons above the keyboard, so the wizard no longer resizes its window between steps. Files are imported, exported and backed up through the file windows of the system. What the desktop shows under the mouse opens by a tap, with a hint where it can be tapped. Reports, the monthly report and the distribution table fit a phone without scrolling sideways. A bar over the screen names the section and holds the settings, which leave the "More" list. A new goal and a new asset start in the base currency instead of KZT, on the desktop as well.
- Android 0.1.4: on a tablet the first-launch wizard takes the whole screen as well, with the list of steps beside the form when the screen is wide. Turning a tablet no longer starts the wizard over. On a phone on its side the field being typed in stays visible above the keyboard. The icons of the status bar follow the theme of the app.
- Android 0.1.5: turning a phone keeps an open form and what was typed in it, and on a phone on its side forms take the whole screen. The language and the region are taken from the system once, so a later change of its language no longer alters amounts and dates. Labels, dates and buttons fit at large font sizes, and dates open the digits of the keyboard. Settings say that sync is not there yet. On the desktop as well: a new transfer is no longer called a currency transfer, and an auto-fixed month of the distribution is no longer called corrected (Russian, Kazakh).
- Android 0.1.6: the ledger can be encrypted, and a locked one opens with the recovery key. Keys of the ledger and of the rate providers are kept with the Android Keystore. Exchange rates are refreshed on the phone, over HTTPS checked against the certificates of the system. How long a closed month stays open in the distribution is remembered.
- Android 0.1.7: sync with other devices on the Wi-Fi and through the cloud, in Settings and in the first-launch wizard. The exchange runs while the app is open and starts at once on return to it.
- Android 0.1.8: a "+" button on a phone adds operations, transfers, goals, assets, templates, debts, loans and budgets; with two choices it opens them and turns into a cross. The other actions of a page and the settings are in the menu of the bar over the screen.
- Android 0.1.10: the screen of a phone has a panel at the top, and "More" opens its sections as a row of tabs that also turn by a swipe. The settings are a screen of their own without the bottom bar: a list of pages that says what is set on each, and Back returns from a page to the list.
- Android 0.1.11: more than three wallets stand over the journal as one total balance, which opens into the list. A wallet without a rate says so and is left out of the total.
- Android 0.1.12: released builds can be signed with a permanent key, which is made and kept outside the repository (`kotlin/ledgera-android/signing`). Trial builds are called "Ledgera debug" and install next to them.
- Android 0.1.13: about once an hour the app wakes up in the background to sync, also when it is closed. Notifications, off until turned on in Settings, General, tell about auto-payments that are waiting and about sync when it needs an answer.
- Android 0.1.14: profiles, as on the desktop: another ledger with its own base currency, wallets and sync group, empty, with the wallets of the open one, from a backup or from a sync group. With several of them the bar over the screen shows the letter of the open one, which opens the others. A profile is deleted only after its copy was read back from the chosen place. The region is chosen from the bottom of the screen, above the keyboard.
- Android 0.1.15: a wallet in another currency shows its own balance first and the base currency under it, and keeps showing its own one when there is no rate.
- Android 0.1.16: the tabs of "More" follow the finger, together with the mark on their names, and go back when the swipe is short. A section opens as it was left: the place in its list, the open filters.
- Android: on a phone the "+" button leaves the rows while the list moves down and returns on the way up and at the end.
- Android: Debts on a phone is one list of the whole height; a tapped debt opens its actions and payments under itself. The actions of an asset, a goal and a distribution item show only when one is selected.
- Android: with a keyboard, `Ctrl+1` to `Ctrl+9` open the tabs and `Ctrl+[`, `Ctrl+]` go back and forward, besides the strokes with `Alt`: an app window in Windows never gets `Alt+Right`.
- Android: the Forward button of a mouse or a keyboard goes forward to the next tab, as Back goes back. The name of a section in the bottom bar is no longer cut in Kazakh.
- Android 0.1.17: on the first start the app asks whether it may show notifications and says what about, then the system asks for its permission. They used to stay off without a word. After an update it asks once as well.
- Wallets are chosen from a list with search in every form and filter, Reports included, instead of rows of buttons: from the bottom of the screen on a phone, under the field on the desktop.
- Settings: "About" with the version, the source code and the updates, which stood under "General".
- Screens and tabs change with a short sideways motion, in the direction they lie; Back moves the other way. It is off when the system asks for less motion.
- A figure that opens its operations scrolls the page to the journal on a phone and in a narrow window, unless the whole journal is in view.
- Sync: devices pair with one tap. The Synchronization page and that step of the first-launch wizard look for devices by themselves; a tap on one asks on its screen, and both show the same short number to compare. The ledger goes to the device that has none; with entries on both the person chooses to take, to give or to merge. The code and the address still work. New UniFFI calls `sync_ask_*`, `sync_asked`, `sync_answer_asked`, `sync_take_given` and `sync_look_around`.
- Android 0.1.9: pairing with one tap, as on the desktop.
- Sync: the button that was tapped to pair stays blocked and shows how much of the ledger has arrived or left ("Loading: 45%"), in the first-launch wizard and in Settings, on the phone and on the desktop. While the other device has not answered it says so instead. The wizard does not go on before the ledger is there. When the connection breaks, "Retry" begins the load again, and the wizard warns before it goes on without the ledger.
- Kotlin Desktop for more Linux systems: an `.rpm` (Fedora, openSUSE) and an AppImage that runs without installation. They are updated by hand: in-app updates still work with the `.deb` and the Windows `.msi` only.
- Kotlin Desktop Dashboard: an asset can be deleted ("Delete" next to "Deactivate", or the `Delete` key). It leaves the list, net worth and goals on every synced device; its snapshots stay, so the capital chart keeps the months before the chosen date. "Erase it from the history too" removes the snapshots as well, for an asset made by mistake. The window names the goals that will lose progress. Devices with an earlier build go on showing a deleted asset. New column `assets.deleted_on`, UniFFI `dashboard_delete_asset`, `dashboard_erase_asset`.
- Kotlin Desktop opens a ledger encrypted with SQLCipher. Its key is in the system password store; when it is not there, the "The ledger is locked" screen takes the recovery key, restores a backup or starts a new ledger, and the locked one is kept beside it. See `docs/adr/0013-encrypted-ledger.md`. New Rust crate `vault`, UniFFI `ledger_lock_state`, `ledger_unlock`, `ledger_unlock_as_person`, `ledger_recover`, `ledger_replace_locked`. Building on Windows now needs Perl and NASM.
- Kotlin Desktop can encrypt the ledger: Settings, Data, "Protect the ledger", also offered on the last page of the first-launch wizard. On this computer it keeps opening by itself; anywhere else it needs the recovery key, which is shown once and confirmed. The same card checks the recovery key, makes a new one and turns encryption off, and after 30 days it asks whether the key is still at hand until you check it or turn the reminder off. One recovery key serves both the ledger and the cloud account. Without a system password store (Linux without `secret-tool`) the button is off and says why. Version 3.0.0-beta.1 cannot open an encrypted ledger: turn encryption off before going back to it.
- Kotlin Desktop: a copy of the ledger can be protected with a password (`.ledgera`); for an encrypted ledger that is the default, and its recovery key opens the copy too. A plain JSON copy is still there to choose. Automatic copies of an encrypted ledger are protected as well, earlier ones in `backups` are encrypted in place, and the plain ones kept by the updater are deleted. Restore, the wizard and the locked screen take both kinds. UniFFI: `LedgerNewKeys`, `ledger_new_recovery_key`, `ledger_decrypt`, `ledger_protect_backups`, `export_backup`, `preview_backup`, `import_backup`.
- Kotlin Desktop: a button with an eye shows the password or recovery key being typed. The recovery key is now hidden by default too; when shown, it is split into groups of four. The text is hidden again when it is sent or another window comes to the front.
- Kotlin Desktop: profiles, several ledgers in one installation, each with its own base currency, wallets, sync group and encryption key. "New profile" in Settings, General makes an empty one and opens it; from then on the open profile is named under "Ledgera", with a menu to switch without a restart, and in the tray. Settings can rename a profile and change its colour. A profile that does not open gives the previous one back, and at the start the others are offered. The existing ledger is the first profile: it stays where it is and keeps its settings and sync group. One recovery key opens all encrypted profiles, and a new one reaches all of them. An update copies every profile. See `docs/adr/0014-profiles.md`. New Rust crate `profiles`, UniFFI `profile_*`, `ledger_followers`, `ledger_follow`, `LedgerNewKeys.of_person`.
- Kotlin Desktop: a new profile can start with the wallets of the open one: their balances now, each in its own currency, with rates in the new base currency and the tags. The balances can be corrected before the profile is made, a rate the open profile does not have is asked for, and the open profile does not change. A new profile can also be made from a backup, next to the open ledger.
- Kotlin Desktop: a profile can be put in the archive. It leaves the profile menu, can still be opened from Settings, General, and is only for viewing there: nothing in it can be changed, it does not sync, refresh rates or ask about payments, and it comes back with one button. "Put the open profile in the archive" is also offered when a new profile takes over its wallets. A profile can be deleted after a copy of it is saved to a file you choose, with its keys and settings; the first profile, the open one and the last one outside the archive cannot. UniFFI: `LedgeraEngine.open_for_viewing`, `profile_delete`.
- Sync: the ledger of a new profile has a number that goes with the group key at pairing, so two ledgers never mix. A device with another profile open answers that it has another one open. Earlier builds cannot join a group of a new profile and are asked to update; groups of the first profile keep working with them.
- Cloud sync works with every profile. The account is one for all, and each profile decides whether it takes part: "Sync this profile through the cloud" in the New profile window, "Turn off the cloud for it" and "Erase from the cloud" in the Account card. One recovery key opens all profiles of the account: on a new computer it shows them, and you choose which ones to bring. Revoking a device closes every profile to it, the closed ones at their next opening. Two ledgers from before profiles in one account can be told apart ("That device keeps another ledger"). The sync server has `GET /v1/account/key-backups` and `PUT` / `DELETE /v1/account/ledger`; update it for the list behind the recovery key and for erasing one profile. UniFFI: `relay_saved_ledgers`, `relay_save_recovery_key`, `relay_erase_ledger`, `relay_unused`, `relay_sign_out_device`, `sync_follow_revokes`, `sync_know_others`; `relay_restore` takes one of the saved ledgers.
- Kotlin Desktop: a new profile can take the ledger of a sync group, by the code of another device on the local network or in the cloud account. A group whose ledger is on this computer already is refused before the code is spent, and its profile is offered instead. UniFFI `profile_draft_join`.
- Kotlin Desktop `.deb`: a card for software centres (AppStream) with screenshots, a description and the version's notes in English, Russian and Kazakh. The app is now called "Ledgera Beta" in the menu; its menu entry and icons belong to the package, so GNOME Software can open and remove the app, and the dock shows a running window under its own icon. An icon pinned to the dock before has to be pinned again.
- Kotlin Desktop (Windows installer) can update itself. The new Updates card in Settings shows the version and build, checks once a day, downloads in the background (can be turned off) and installs only when you choose "Restart and update"; "Skip this version" hides one version, an important one reminds once a day instead. "Update available" appears under the logo, and once per version as a tray notification. Every update is signed: the app trusts only the keys built into it, never an unsigned or older feed. Before an update every ledger is copied; if the new version does not start or cannot open the ledger, the previous version and the ledger come back by themselves. See `docs/updater.md`. New Rust crate `updater`, UniFFI `UpdateService`, `ledger_supported`, `update_report_failed_start`.
- Kotlin Desktop releases are scanned by VirusTotal before they are approved: a detection by Microsoft or by three engines stops the release, fewer are a warning. See `docs/updater.md`.
- The Windows update helper carries its name, maker and version.
- Kotlin Desktop installed from the Linux `.deb` updates itself the same way. After "Restart and update" the desktop asks for the administrator password; closing that dialog leaves everything as it was. Taking a failed version back asks for the password again and says why.
- The ledger file carries a version number (SQLite `user_version`): a build refuses to open a ledger written by a newer, incompatible one instead of risking damage.
- Kotlin Desktop Settings is split into pages: General, Appearance, Wallets, Currencies, Synchronization and Data, with the page list on the left (chips above the page in a narrow window). The open page and its scroll position are kept until the app exits; Alt+Left still moves between tabs only. The Synchronization page is marked when sync has an error or replaced edits wait. Wallets, rates and custom providers no longer scroll inside their cards. In a narrow window, rows with several buttons wrap instead of squeezing their text, and the Settings dialogs scroll. A custom provider in primary mode offers Fallback and Manual instead of Fallback twice.
- Kotlin Desktop can stay in the system tray. The first time the window is closed it asks whether to hide to the tray or quit; Settings has "Hide to tray when closed" (per device, off by default). The icon is there only while that is on: a click opens the window, the menu offers Open, Add expense, Add income, Sync now and Exit, and the tooltip shows waiting auto-payments and a sync error. The menu follows the light or dark theme of Windows and of the Linux desktop. A form left open keeps its input, and Exit asks before losing it. While hidden, a notification reminds you about waiting auto-payments (once a day, from 9:00) and about sync requests that need an answer. Starting Ledgera again brings the running window back. Where the desktop has no tray, the close button quits as before.
- Kotlin Desktop asks before it books auto-payments. Every planned date since the update waits in a list until you book it or skip it for good; the amount, date and wallet can be changed for that payment without touching the template, waiting days of a daily payment share one line, and a payment that looks already entered (same wallet and amount within three days) links to the record and starts unchecked. The list shows the balance each payment leaves and holds back what the wallet cannot cover. It opens by itself at most once a day, at the start, after midnight or after sleep; the Mandatory tab shows how many payments wait and opens the list at any time. Decisions sync: one payment per planned date on all devices, booked beats skipped, and deleting the record does not bring the date back. New Rust `mandatory_decisions` table and UniFFI calls `pending_mandatory_payments`, `preview_mandatory_payments`, `confirm_mandatory_payments`, `skip_mandatory_payments`, `mark_mandatory_reminded` replace `apply_mandatory_auto_payments`. Builds before this one still book auto-payments without asking, so update every device.
- Kotlin Desktop remembers the tabs you visit: `Alt+Left` / `Alt+Right`, the side buttons of the mouse and two arrows above the tab list go back and forward. The history lasts until the app exits, opening a tab after going back drops the forward path, and nothing moves while a dialog is open.
- Added the sync relay server `ledgera-relay` (`rust/ledgera_engine/relay`, Docker image): a blind store-and-forward server for devices of one ledger that are not on the same network. Email sign-in by a 6-digit code (allow-list, rate limits, per-account quota and device limit), a feed of changes already sealed with the group key kept until every device has them (at most 90 days), long polling and device-to-device messages. See `docs/sync-relay.md`.
- Added cloud sync to the Rust engine (`ledgera_engine_sync::relay`) and to Kotlin through `LedgeraEngine.relay_*`: sign-in by mailed code, a background exchange with the relay next to local-network sync (local edits go up 2 s after they are made, news arrives by long polling, nothing echoes back), pairing a new device of the account through the relay with a 10-character code, the account's devices and revoking them, sign-out and account deletion. The Kotlin screens come next.
- Kotlin Desktop: an "Account" card in Settings and a working account page in the first-launch wizard. Sign in by a 6-digit code mailed to you (the server address field shows while the build has no server of its own; Gradle property `ledgera.relayServer` sets one), and cloud sync runs on top of sync between devices. The account's first device starts the group; a later one enters the code another device shows under "Add a device" (merge or replace when it has entries of its own). The card lists the account's devices with "Revoke" for each, cloud space used, "Exchange now", "Sign out" (data stays on the device) and "Delete account". The device token lives in the OS secure storage (`Ledgera.Cloud.DeviceToken`); a device revoked elsewhere signs out by itself. "Use without an account" stays the default.
- Cloud sync follows a new group key after a revoke: a device that was left out says so and offers the pairing code field, and changes sealed with an old key are skipped instead of stopping the cloud feed.
- Relay: the change feed, its cursors and key backups are kept per ledger (an opaque `ledger` id, `""` by default), ready for several profiles on one account; an older relay database moves into the default ledger when it opens.
- Cloud sync: a recovery key. "Create a recovery key" in the "Account" card (and on the account page of the first-launch wizard) makes a key of 24 letters and digits, shown once with "Copy" and "Save to file"; the server keeps only the group key wrapped with it (Argon2id), the app keeps nothing. A new device of the account with no other device at hand enters it instead of a pairing code ("Restore with the key", merge or replace as with a code); the other devices send it the ledger when they next go online. A new group key drops the copy of the old one. New UniFFI calls `relay_create_recovery_key`, `relay_delete_recovery_key`, `relay_recovery_state`, `relay_restore`.
- Sign in with Google: the relay offers it when `LEDGERA_RELAY_GOOGLE_CLIENT_ID` and `_CLIENT_SECRET` (an OAuth client of type Desktop app) are set (`GET /v1/auth/methods`, `POST /v1/auth/google`). The app opens Google's page in the system browser with PKCE and a loopback redirect to `127.0.0.1`; the relay trades the code at Google, so the client secret stays on the server, and signs the device in to the account of the verified email (the same account as by a mailed code; the allow-list applies). Kotlin Desktop: "Continue with Google" on the account page of the first-launch wizard and in the "Account" card, with "Open the page again" and "Cancel" while it waits for the browser (up to 5 minutes).
- Cloud sign-in: an email address that is not valid now says so ("This email address is not valid") instead of asking to enter one, the app checks it by the server's rule, and the server's own refusal of an address is shown in the same words.
- Cloud pairing: the code under "Add a device" in either card ("Account" or "Sync") now pairs through the cloud; when no device of the account shows a code, the new device hears it in a few seconds instead of waiting a minute for "No device answered"; a pull that was under way during the join no longer skips the group's changes as unreadable; the wizard stops waiting for the ledger once the background pull brought it.
- Sync: a new device's own defaults (the system wallet it had before joining) no longer show up as "Your edits were replaced" once the group's version arrives.
- Sync merges edits of different fields of one operation made on two devices without seeing each other (the amount on one, the category on the other): both survive on every device instead of the later one replacing the record. Edits of the same field still go to the later one.
- Kotlin Desktop: an operation, transfer or debt edit dialog that stays open while another device changes the entry says so at the top, with "Show the new version"; when another device deletes it, the dialog closes with a message instead of silently.
- Kotlin Desktop first launch is now a wizard with Back and Next and a step bar: language, regional format and theme; the account page (sign-in for cloud sync, or "Use without an account"); base currency, system wallet and starting balance, or "Restore from backup"; sync with other devices (the same card as in Settings); a summary. Nothing is saved until "Start using Ledgera", so any page can be revisited; when the ledger received data from another device or a backup, the setup page drops out and the received currency and wallets are kept.
- Kotlin Desktop Debts: a debt or loan card can be edited ("Edit" next to the payment actions): contact name, opening date and total amount. Payments stay as they are and the remaining amount moves by the same difference; the opening operation row follows the card (date, amount, and its note when it was the contact name) in the same transaction, and a new date renumbers cards and rows by date. An open card must keep more than it has been paid, the date cannot be later than the first payment, a closed card keeps its amount, and lowering a debt or raising a loan checks the wallet's funds. New Rust `storage::debt_update` and UniFFI `LedgeraEngine.update_debt`.
- Kotlin Desktop Operations: after saving an operation or a transfer in a dialog (create or edit), the journal brings its row into view and flashes it softly in the theme's primary color. The journal scrolls only when the row is off screen, smoothly, with a jump first when it is more than 30 rows away, and leaves the row in the middle; in the narrow layout the page scrolls to the journal first. Scrolling by hand stops the automatic scroll. A row hidden by the active filter is not shown: the filter stays and the message says "Operation added, but hidden by the current filter" ("Saved, …" after an edit or a transfer).
- Kotlin Desktop has its own icon (window, taskbar, Windows and Linux installers) instead of the Tkinter build's feather, and a startup splash: the JVM shows the Ledgera splash image the moment the app starts, and the window then shows the icon and name with a progress bar once the ledger takes longer than 0.7 s to open. The window starts at its maximized bounds in the theme's background colour, so it no longer flashes white. `kotlin/ledgera-ui/packaging/icons/README.md` says how the ICO, PNG and splash files are made from the icon export.
- Sync: replaced edits can be handled all at once with "Keep all as is" and "Restore all mine" (UniFFI `sync_dismiss_all_conflicts`, `sync_restore_all_conflicts`, `sync_conflict_count`); the card lists the newest 100 with the total.
- Sync: joining a group from a ledger that already has entries asks whether to merge them into the group or replace them with the group's data; replacing saves a JSON backup next to the ledger first and sends no deletions to other devices (UniFFI `sync_join_replacing`, `sync_ledger_has_entries`). The sync card shows received changes that are not applied yet and names a device clock a day ahead as the cause; after a minute without hearing any device it names the firewall ports to allow (UDP 53318, TCP 53319). The Debts tab marks a debt paid off on two devices while apart as "Overpaid by".
- Automatic sync can be turned off: "Sync automatically" in the sync card (on by default, remembered per device) with "Syncing…" / "Synced N min ago" under it; manual "Exchange" keeps working. Announcements now carry the sender's journal head, so a heard peer is exchanged with only when it has news (or after 90 s of silence, at once), and a peer that keeps failing is retried after 5 s, 30 s, 2 min, then 5 min. Changes from another device no longer clear the message on screen or reload with a half-typed filter or period; open dialogs and drafts stay as they were. New UniFFI call `sync_set_auto`; `SyncStartRequest.auto_sync` and status fields `auto_sync`, `syncing`, `last_sync_s`.
- Sync between devices now says which way changes went. "Sync now" became "Exchange with all devices", and every paired device has its own "Exchange" button, a "Waiting to be sent: N" count, and its last exchange as "↓ received · ↑ sent" with a breakdown by section; both devices record the same exchange. A guest that only connects from its side (a VM behind NAT) shows "Exchanges from its side" instead of an error, visits the host at its remembered address every 30 s by itself, and every device sends its edits to the reachable peers 2 s after the last one. Edits of this device that a later change from another device replaced (or deleted) are listed with "Your version" / "Now" and can be put back with "Restore mine" (a new edit that wins everywhere) or dismissed with "Keep as is". Counters no longer include versions a device already had. New UniFFI calls: `sync_with_peer`, `sync_restore_conflict`, `sync_dismiss_conflict`.
- Local-network sync now runs over HTTPS (TLS 1.3, rustls) with pinned self-signed certificates, like LocalSend. Each device makes its certificate on first start and keeps it in the ledger's sync state; pairing binds both devices' fingerprints into the proof of the code and pins them, and the Kotlin sync card shows a short fingerprint (`7F3A-91C2`) next to the pairing code and on the joining device to compare by eye. A changed certificate is accepted only when the device confirms it with the group's signature (`GET /v1/cert`). TLS and plain HTTP share port 53319, so builds before TLS and forwarded VM ports keep working; a pinned device is never talked to in plain HTTP again. See `docs/sync-p2p.md`.
- Added first-launch setup to Kotlin Desktop: a new ledger now asks for its base currency (quick picks KZT / USD / EUR / RUB, the region's currency suggested first, any three-letter code accepted) together with the system wallet's name and starting balance, saved in one engine transaction (`LedgeraEngine.complete_initial_setup`). The engine marks a ledger it creates, so quitting during setup asks again on the next launch; a ledger that already holds data (backup restore, sync) never asks. The startup currency refresh waits until the base currency is chosen. Replaces the initial-balance-only dialog, which left every new ledger in KZT.
- Added the `Kotlin Installers` GitHub Actions workflow: on pushes to `v3.0.0-beta.1` it builds test installers of the Kotlin Desktop client with a bundled JRE and the Rust engine (Windows `.msi` and `.exe`, Linux `.deb`) and uploads them as build artifacts, so a second machine needs no JDK, Gradle or Git. The installers are named `LedgeraBeta` / `ledgera-beta`, install per user next to the Tkinter build, and upgrade in place (version `3.0.<run number>`).
- Kotlin Desktop now opens `<user data dir>/Ledgera/v3/ledgera.db` (`%LOCALAPPDATA%` on Windows, `$XDG_DATA_HOME` or `~/.local/share` on Linux) when started without `--db-path`, as it is from an installer shortcut.
- Added the "Sync between devices" card to Kotlin Desktop Settings: turn local-network sync on or off, show a one-time pairing code or join a nearby device (or one typed by address) with its code, sync now, see paired devices with their online state and last sync, forget a device, review recently overwritten versions and leave the group. The group key is stored in the OS secure storage (Windows Credential Manager, libsecret, macOS Keychain), sync resumes at launch when it was on, and changes received in the background reload the other screens. The Rust sync status now reports `changes_received`.
- Added 30-day balance sparklines to the wallet list on the Kotlin Desktop Operations tab: one point per day in the base currency at current rates, ending exactly at the balance shown next to it, colored by trend (income color when the balance grew, expense color when it fell, a plain muted line when flat) with more saturated trend colors on dark themes and a soft gradient glow under the line and a hover tooltip for the change over the period; backed by the new `LedgeraEngine.wallet_balance_series` UniFFI call. A wallet whose current rate is missing shows no sparkline.
- Added selectable color themes for Kotlin Desktop (Settings → Appearance): Ledgera (default), Ocean, Graphite, Lavender and Amber, each with its own light and dark palette defined in the `theme/LedgeraThemes.kt` registry. Theme cards preview the light and dark palettes side by side and apply on click; the mode (System / Light / Dark) is chosen separately. The former "Dark (OLED)" mode became a "Pure black background" option that works with the dark palette of any theme; a saved `oled` mode migrates to Dark + pure black. Appearance is a per-device setting and is not synced.
- Added peer-to-peer local-network sync (protocol v1) to the Rust engine: opt-in sync metadata (migration 003: UUIDv7, HLC `updated_at`, trigger-driven change log and deletion journal by uuid), a per-row last-writer-wins journal with relaying through third devices, deterministic ids for natural keys and auto-payments, multicast discovery, one-time-code pairing (Argon2id) and end-to-end encrypted, signed exchange; exposed to Kotlin through `LedgeraEngine.sync_*` and the `LocalSyncEngine` adapter. See `docs/sync-p2p.md`.
- Added the global `Ctrl+Shift+L` shortcut in the Kotlin Desktop UI that cycles the interface language (Русский → English → Қазақша) and persists the choice like the Settings language selector; it works in text and date fields and is blocked while a dialog is open.
- Added a Rust-owned landscape A4 PDF statement with an Overview, dedicated Operations and Transfers sections, fixed/current mode labeling, Unicode-safe money formatting, repeated headers, and selectable report metadata.
- Added the first beta.1 Kotlin Desktop shell with navigation entries for the 9 roadmap sections: Operations, Reports, Analytics, Dashboard, Budget, Debts, Distribution, Mandatory, and Settings.
- Added shared Kotlin shell state for section selection and Rust engine status/error reporting while preserving the existing Operations workflow.
- Added Kotlin shell ViewModel coverage for section order, navigation state, engine status mapping, and engine failure mapping.
- Added beta.1 Kotlin Operations standalone record CRUD for income/expense records, including edit/delete UI, wallet/date/type filters, tag replacement, category/tag lookups, and Rust-side rejection for transfer/debt-linked rows.
- Added beta.1 Kotlin Operations base-currency transfer create/edit/delete support through Rust/Kotlin UniFFI, including linked source/target record maintenance and preserved or removed commission marker records.
- Added beta.1 Kotlin Operations safe bulk deletion through Rust/Kotlin UniFFI, including delete-all and selective delete for Operations-owned standalone records, generated mandatory rows, transfers, and debt-linked cashflow rows.
- Added beta.1 Kotlin Operations CSV/XLSX import/export through Rust/Kotlin UniFFI, including previewed replace-import for Operations-owned standalone records, generated mandatory rows, transfers, and debt-linked records, Python-style XLSX `Data` sheet styling, and aggregate transfer rows.
- Added a persistent Operations tag color palette with 32 fixed colors plus `no color`; create/edit dialogs reuse saved tag colors and support manual reassignment through Rust/Kotlin UniFFI.
- Added beta.1 Kotlin Debts read/write slices through Rust/Kotlin UniFFI for listing debts/loans, viewing selected debt payment history, creating base-currency debts/loans with linked cashflow rows, registering payments, registering write-offs, closing debts/loans, deleting debt cards, and deleting payments.
- Added beta.1 Kotlin Mandatory template CRUD, add-to-records, auto-pay application, and CSV/XLSX import/export through Rust/Kotlin UniFFI.
- Added a beta.1 Kotlin Settings wallet slice for listing wallets and creating active base-currency wallets through Rust/Kotlin UniFFI.
- Added a beta.1 Kotlin Settings Audit card that runs the read-only Rust AuditEngine v2 report through Rust/Kotlin UniFFI and shows findings without repair actions.
- Added the beta.1 Kotlin Reports read-only generation slice through Rust/Kotlin UniFFI, including period, wallet, category, tag, fixed/current, monthly, category, tag, and debt summaries.
- Added the beta.1 Kotlin Budget screen through Rust/Kotlin UniFFI with category/tag budgets, mandatory-expense inclusion, overlap-safe periods, spend tracking, pace statuses, and forecasts.
- Added beta.1 full JSON backup/restore through Rust/Kotlin UniFFI; budgets are included in atomic full-database snapshots with legacy category-scope compatibility and preview-before-restore confirmation in Settings.
- Added SHA-256 checksum generation and verification for new full backups, strict Budget money-field validation, canonical tag-budget scopes, and cross-tab refresh after restore.
- Added Rust-backed Reports CSV/XLSX/PDF export with atomic file replacement; the Transactions statement now uses a consistent five-column contract including Tags, XLSX exports include the Report, By Category, By Tag, Yearly Report, and Debts sheets, and Reports import remains intentionally out of scope.
- Kotlin Desktop: the journal in Operations can be filtered by category and tag. A strip shows the conditions in effect, each removable on its own, how many operations are listed and what they add up to; a transfer counts as one operation and is neither income nor an expense. The filter dates may lie in the future. UniFFI: `RecordFilterDto.category`, `.tag`, `OperationsSnapshotDto.totals`, `.filter_categories`.
- Kotlin Desktop: figures in Analytics and Budget open the operations they add up: a category or tag of the breakdown, a sector of the expense chart and each category under "More...", income, expenses and cashflow of a month, a column of the daily and monthly charts, and what a budget has spent. The journal opens with a filter that gives exactly that sum. Tab reaches every such figure and Enter opens it. Back returns to where you were and gives the journal its previous filter. New conditions: "Without transfers", also as a button of the filter, and "Without mandatory payments". See `docs/adr/0015-places-and-record-filter.md`. UniFFI: `RecordFilterDto.tag_any_case`, `.without_transfers`, `.without_transfer_category`, `.without_mandatory`, and a filter next to each figure of the analytics and budget snapshots.
- Kotlin Desktop: links between operations, debts and mandatory templates. "Debt-linked" under an operation opens its debt, and "Show operation" in the debt's history opens the payment in the journal; a write-off has no operation and no link. "From a template" under a mandatory payment opens the template, and "Show payments" on a template lists its payments with their total. The link is known only for payments confirmed from the list of auto-payments or added with "Add to records"; earlier payments are linked once, on opening, when only one template can have made them, so some may be missing there, and the list says so. Tab reaches the links, Enter opens them, Back returns. UniFFI: `RecordFilterDto.template_decision_id`, `OperationsSnapshotDto.filter_template_name`, `RecordDto.key`, `.debt_key`, `.template_key`, `DebtDto.key`, `DebtPaymentDto.record_key`, `MandatoryTemplateDto.key`, `.payments_filter`.
- Kotlin Desktop: Back and Forward return to the same place in the list of Operations, Debts, Budget and Mandatory. The operation whose link you followed flashes softly, and in the other three tabs the marked row is marked again, also after other operations were deleted and in a ledger that never synced. A row that is gone is not replaced by its neighbour. Going back to the whole journal shows it at once, without reading the ledger again. UniFFI: `current_row_key`, `KeyedRowDto`.
- Kotlin Desktop: a new debt, loan, asset, goal or mandatory template is brought into view and flashes once, as a new operation does in the journal. An asset hidden by the category picked in the chart is not shown: the category stays and the message says so.
- GitHub Actions: `Android Build` builds the APKs of the Android client for phones and emulators and uploads them as build artifacts. For a new version it then waits for the approval of the owner and signs them.
- Sync: "Cancel" while the ledger of another device is being loaded. The entries, the group and the paired devices are then what they were, also after "Replace".

### Changed

- Kotlin UI: what opens under something opens and closes softly everywhere, as debts and payments already did: the filters of the journal and the conditions under them, groups and subitems of the distribution, the details of an asset and the buttons of a goal, the last exchange of a paired device, the password of a copy, your own sync server, bringing other profiles, and the advanced fields of a rate provider. The movement sets off more gently, so a tall panel no longer covers most of the way in one frame. On a phone the date of a goal stays in its place when its buttons open.
- Android: on a tablet a form keeps to the room over the keyboard, so its last fields and buttons can be reached while typing.
- Every theme: the rows of a list stand out from their card, on the pure black background too, and every text is readable on a selected row. The green of income and the orange of warnings are a little darker in the light themes, in the PDF report as well.
- Sync: the first load into an empty ledger is faster. Pages of changes are compressed before they are encrypted (14 MB became 1.2 MB on a made-up ledger of 14,000 operations), and the entries just taken are no longer sent back when a third device made them. Both devices need this build for the compression; older ones still sync.
- Cloud sync: the first load of a ledger is faster, and the button shows its percent and can be cancelled, as on the local network. Entries are compressed before they are encrypted and written in one go (on a made-up ledger of 14,000 operations and a slowed-down line 28 MB became 2 MB, 13 s became 5 s). If the connection breaks, nothing is half written and the load goes on by itself. Both devices need this build for that; earlier builds exchange as before, and the sync server does not change.
- Android: the suggestions of a category, a description and tags open between the field and the keyboard or over the field, and no longer cover the keyboard.
- Buttons with a border are easier to see: the border has the color of that of a text field.
- Light themes: pages are a little darker, so cards and the rows of the journal stand out from them.
- Payments: a click on a template opens "Edit", "Add to records" and "Delete" under it, and another one hides them. The form of a template keeps only "Cancel" and "Save".
- Android: a template in Payments and a debt in Debts open and close smoothly, and the list follows the one that opens. The payments of a debt come together with it, not a moment later. The loading line no longer flashes for what is read at once.
- Dashboard: "Asset structure" looks the same with any number of categories: a ring beside the capital chart in a wide window, a bar of shares under the chart on a phone and in a narrow window. It was a bar for one category and a ring from the second on. The share of each category stands beside its name.
- The "Mandatory" tab is called "Payments" on every platform, as it already was on Android; the list on it is headed "Mandatory payments". The data and the word in the reports stay.
- First-launch wizard and the new-profile form choose the currency of the country the device is in, and the wizard its regional format: by the SIM card or the network on Android, by the country set in Windows or the format of money in Linux, then by the time zone. No permission and no location are asked for. It used to follow the language of the system, so "Russian (Russia)" gave roubles in Kazakhstan. KZT stays where the country is not known. Installations in use keep their regional format.
- Sync: the first load of a ledger into an empty device is about four times faster (5,000 made-up operations between two devices on one computer: 1.3 s instead of 5.9 s). It is written whole or not at all: a connection that breaks in the middle no longer leaves half a ledger, the next exchange starts it over. Older builds still connect both ways.
- Forms: a field that is still empty is asked for in a quiet color; red is left for mistakes. An empty distribution structure is no longer reported as a mistake.
- Reports: the tag choice (OR, AND) and the rates (fixed, current) stand in groups of their own.
- Reports: the three export buttons are one with a choice of the format; it remembers the last one and works once the report is generated.
- Charts: the bars of the cash flow are wider, Analytics shows capital by month as the dashboard does, and assets of a single category are a bar instead of a ring.
- Currency rates are requested by the engine itself instead of the `curl` program, with the same limits: HTTPS only, checked redirects, a pinned public address for custom providers, keys only for the original host.
- Texts about encryption say "device" instead of "computer", and the window for a provider key names the system password store instead of Windows Credential Manager, which is not where the key goes on Linux.
- Kotlin Desktop: the refusal of an expense, transfer, payment or debt that a wallet cannot cover names the wallet. All of them are checked by one rule, so a loan or debt on a disabled wallet is refused only when the money really is short, and deleting an operation of a disabled wallet warns that it goes below zero.
- Kotlin Desktop explains more refusals of the engine in Russian and Kazakh: forms, import of operations and templates, reports, rates, restoring a backup. A backup that cannot be read has one reason ("The file is damaged or is not a Ledgera backup"), and one from a newer version says so. Internal ids are no longer in these texts. A test finds every refusal in the engine's sources and fails when one has neither a translation nor a mark that nobody can meet it.
- Kotlin Desktop: an unknown failure has a "Details" button with the technical text, to copy and send. The same button is next to a damaged backup, an unreadable file and rates that could not be loaded. The text is not written to a log.
- Dashboard: a deactivated asset leaves the capital chart only from the month of its deactivation, today or an earlier date chosen in the new window; it used to vanish from the past months too. Activated again, it counts in every month as before. Assets deactivated by earlier builds have no date and stay out of the chart. New column `assets.deactivated_on`; UniFFI `dashboard_activate_asset` and `dashboard_deactivate_asset` replace `dashboard_set_asset_active`.
- Dashboard: deleting a goal asks first, also with the `Delete` key. One row is selected at a time, an asset or a goal, and `Delete` acts on it.
- Kotlin Desktop: while an update is being prepared the window takes no input and says "Preparing the update…"; forms left open are still there if the installation does not begin. An ordinary exit waits up to 5 seconds for a save or an import that is under way.
- The open ledger is one module without Compose (`OpenLedger`, ADR 0012): its screens' models, the order of starting, the pause before an update and the closing are under test. UniFFI: `release_file` lets go of the ledger file.
- Sync errors carry a code from one list for the local network and the cloud instead of a `[sync:…]` or `[relay:…]` mark at the end of a text. Devices send each other the code next to the text (`code` in error answers; earlier builds ignore it and are still understood). UniFFI: sync and relay calls throw `SyncFailure` with a `SyncErrorCode`, and the errors in the sync status, the relay status and a peer's result are codes.
- Sync: leaving the group also signs this device out of the cloud account; its data stays and nothing changes for the others. A device whose account already has other devices no longer starts a second group silently: it asks for a pairing code or the recovery key, and "Start a new group" is a separate choice with a warning. A device that joins its own group again after a key change is no longer asked to merge or replace. New UniFFI calls `sync_start_group`, `sync_leave_group`.
- Kotlin Desktop icon redrawn without the thin dark outline around its corners (window, taskbar, installers, splash). The Windows installer icon now stores the 256 px frame first, so Explorer's preview and the file's Properties show the full-size icon instead of a blurred small one.
- Kotlin Desktop starts with only the Operations screen loading. Dashboard, Analytics, Budget and Distribution load when opened, or on their own a second after Operations has its data; sync and the hourly rate refresh (whose success reloads every screen) start then too, so the first screen no longer competes with them for the engine and the CPU.
- Kotlin Desktop Operations no longer rebuilds the journal on every recomposition (a row click included): legs of a transfer are grouped once instead of rescanning every record per transfer, and the localization template index is built in the background with the catalogs instead of running regexes per template on the UI thread. The UI stall right after the first page appears drops from ~390 ms to ~285 ms on a 2,500-operation ledger.
- Kotlin Desktop Operations builds the journal rows in the view model, on a background thread, together with each load; the screen only reads them, and selecting or ticking a row checks its selection instead of rebuilding the list.
- Kotlin Desktop reads the Operations snapshot as soon as the ledger is open, on a background thread, while the window composes its first frame; before, the load started only after that frame, so the journal appeared ~0.3 s later than it had to. The screen's first appearance no longer loads the ledger a second time.
- Kotlin Desktop preloads the ~1,000 Compose and screen classes the first screen needs on a low-priority background thread from the moment it starts (`StartupClassPreloader`, list in `startup-classes.txt`, refreshed with `tools/capture-startup-classes.ps1`). The UI thread no longer reads them from the jars while composing, and the Operations journal appears about a second sooner after the ledger opens.
- Installed Kotlin Desktop builds start from an archive of parsed classes (JVM class-data sharing) instead of reading them from the jars. On Windows the first start after an install or update records the app's archive in a background process (one core, about 20 seconds); from then on the Operations journal appears about 1.3 s sooner. The archives take about 50 MB, and those of earlier builds are deleted. Linux packages get only the JDK's archive.
- Sync no longer sends a device its own changes back: they go as placeholders that only move its cursor (a pull from the start still gets everything).
- Polished the Kotlin Desktop interface: every text style uses tabular figures so amounts line up digit by digit, titles and the logo use weight 500 instead of 600/700, spacing literals off the 4 px grid were moved onto it (the navigation rail, status banner, dialogs, report rows and wallet badges included), and one easing curve with two durations (`LedgeraMotion`) drives chart, navigation and toast animations. The dashboard's capital chart gets more height, a ruled grid and a thinner line with points only on the current and hovered month; net worth is the page's key figure, closed by a ledger double rule, which also marks the final balance in the Reports summary, now laid out as aligned ledger rows, like the Analytics summary. The default Ledgera light theme background moved from `#F6F1E8` to the less saturated `#F7F4EE`. Donut charts use flat segment ends, chart categories without a stored color get a saturated palette derived from the theme (it starts at the accent hue, spreads by the golden angle and keeps a lightness band that suits the light or dark mode), Monthly report rows are no longer tinted green or red (only the cashflow figure is colored), goal actions appear on the selected goal only, short hints and empty states no longer end with a period, the unused pending-section placeholder with its developer text was removed, and catalog keys no longer referenced by the UI or the engine were dropped from all three catalogs.
- Applied the wallet sparkline trend-color rule to all Kotlin Desktop income/expense amounts and charts: on dark surfaces the shared income/expense colors are saturated by 1.6 and expense is capped to the income color's lightness, so operations, reports, analytics bars, the distribution table and the appearance preview stay vivid while remaining independent of the selected theme.
- Reworked the design of the PDF report statement: the period appears once under a plain title, the rate mode chip reads "Rates: operation date / export date", the final balance card is neutral with only the change badge colored, income and expense cards show operation counts, the capital chart takes about 40% of the page with grouped axis labels, grid lines and a soft area fill, "By month" and "Tags" fit on the first page, mandatory expenses are red with an outlined badge, monthly net and category totals are colored by sign, empty sections are hidden, and every page has a footer with the generation time and page number. The statement is drawn in theme colors passed by the caller (`report_export_pdf_themed`, optional `theme` argument of `LedgeraEngine.export_report_pdf`); without them it uses the light Ledgera palette. Kotlin Desktop passes the light palette of the active color theme, also when the app is in dark mode, so the paper stays white.
- CSV and XLSX report exports now show the statement title period and the created/closed dates on the XLSX "Debts" sheet in the region's date format (for example `01.01.2026`), as the PDF does, instead of ISO `YYYY-MM-DD`. The summary card on the Kotlin Desktop Reports screen shows the statement period the same way.
- Amounts now cross the Kotlin↔Rust UniFFI boundary as `MoneyDto { minor, currency }` instead of formatted strings or `f64`, in every read DTO (reports, analytics, records, transfers, wallets and balances, debts and payments, mandatory templates and quotes, budgets, distribution, dashboard). Kotlin models carry a `Money(minor: Long, currency)` value with one display formatter (`regionAmount()`) and arithmetic that refuses to mix currencies; the duplicate `*_minor` and `balanceCurrency` fields are removed. Write requests still take decimal text (ADR 0008), and storage is unchanged. The mandatory template list now labels the base amount with the base currency instead of the template's own currency.
- The Rust storage crate now computes money in integer minor units end to end: reports, analytics, wallet balances and the balance series, the dashboard, budget results and the stored record, transfer, template and wallet amounts are `i64`. Amounts at the current rate are summed exactly (minor amount × rate in billionths of a minor unit) and rounded once per total, half away from zero, as the Python contract sums and then rounds; before, analytics rounded every row in SQL, so current-rate analytics totals can move by a few kopecks and now agree with reports. The last sparkline point equals the shown balance by integer arithmetic. The PyO3 module still returns money floats.
- The Kotlin↔Rust UniFFI interface is now declared once, in Rust, with UniFFI proc-macros (`#[derive(uniffi::Record)]`, `#[uniffi::export]`); `ledgera_engine.udl` is removed and Gradle generates the Kotlin bindings from the built library. The generated Kotlin API is unchanged. `RustEngineAdapter` maps each engine record to its Kotlin model in one place (debts and analytics rows were mapped twice).
- Operations and Settings load their screen in one engine call (`operations_snapshot`, `settings_snapshot`) instead of 8 and 10+ separate calls, like the Dashboard already did. Parts that may fail on their own (sparklines, suggestions, tag colors, provider lists) still fail on their own; credential status stays in the UI's secure storage.
- The engine now owns the rules that decide what is stored (ADR 0009). A new mandatory template in a foreign currency gets its rate and base amount from the engine, on its date and including fetched rates, instead of a Kotlin `Double` calculation over manual rates only; the dialog previews the amount through `quote_mandatory_template`. The custom currency provider form asks the engine (`check_currency_provider_definition`) and lists every problem instead of silently disabling Save. Existing templates are not recalculated.
- Rust storage: every write now goes through one write unit (`storage/src/write_unit.rs`). It owns the IMMEDIATE transaction, the commit-time renumbering of `records`/`transfers`/`debts`/mandatory template ids with sync capture paused, and read-cache invalidation, replacing about 115 hand-written open/renumber/clear sequences. Asset, goal and currency-provider writes now also take the write lock up front and clear the read cache; a test keeps new transactions and cache clears out of other modules.
- Split Rust `storage/src/lib.rs` (13.7k lines) into modules by subject: `wallets`, `records`, `transfers`, `operations`, `mandatory`, `currency`, `tags`, `tabular_io`, `renumber` and `dates`. The public storage API is unchanged (re-exported from the crate root). Unit tests moved next to the module they cover, with shared fixtures in `test_support.rs`.
- Kotlin Distribution now waits 3 days after a calendar month ends before fixing it automatically, so late income and expenses for that month can still be entered (May is fixed from June 4). The reserve is a user setting in Settings → Distribution reserve, limited to 0–7 days; already fixed months are not reopened.
- Sped up Rust SQLite storage: the schema now indexes `records(transfer_id)` (transfer deletes, cascades and renumbering no longer scan every record), record reads load tags only for the rows they return instead of the whole `record_tags` table, id renumbering touches only rows whose id actually moves and reuses prepared statements, and record list/lookup reads reuse the cached read connection.
- Changed Kotlin amount input to one region-independent standard (ADR 0008): a comma is always the decimal separator, only spaces and apostrophes group digits, and mixed separators such as `1,234.5` are rejected instead of guessed per region.
- Tags now keep `Ё/ё` and the Kazakh letters `Ә Ғ Қ Ң Ө Ұ Ү Һ І` in Rust storage, Kotlin, and Python alike (ADR 0008).
- The Kotlin Desktop engine now opens off the UI thread with a loading state and a localized error screen instead of blocking the first frame or crashing the window.
- Unified the Kotlin Desktop visual style: the theme now defines spacing, typography, shapes and semantic income/expense/warning colors, and every section uses shared `PageScaffold`, `SectionCard`, `EmptyState` and `ConfirmDeleteDialog` components. Pages drop the large duplicated title in favor of a toolbar with the main actions (floating `+` buttons became `Add …` toolbar buttons, rare actions moved to a `More...` menu), and destructive confirmations are consistently red.
- Completed the package-local decomposition wave across `app`, `gui`, `services`, `infrastructure`, and `utils` so internal code now imports direct package paths instead of flat compatibility facades.
- Removed legacy `app/*` compatibility shims and `gui/tabs/*_tab.py` wrappers in favor of direct package entrypoints and `core/` + `support/` ownership.
- Reorganized analytics, planning, import, shell, settings, report, operations, backup, export, spreadsheet, finance, and records helpers into clearer package clusters with narrower ownership boundaries.
- Renamed the Kotlin Desktop runtime framing from alpha.4 to beta.1 and split the Kotlin adapter contract into runtime and operations capability groups so ViewModels depend only on the surfaces they use.
- Extended the Kotlin UniFFI Operations contract with standalone record get/update/delete methods plus tag and category lookup surfaces.
- Extended the Kotlin UniFFI Operations contract with persistent tag-color lookup, palette, and atomic create/update color assignments; Operations import/export row headers remain unchanged.
- Extended the Kotlin UniFFI Operations contract with transfer create/get/update/delete, safe bulk delete, and CSV/XLSX records migration support for standalone, generated mandatory, transfer, and debt-linked rows; transfer list parity, `.xls`/JSON import/export, current-rate import, and commission editing remain pending beta.1 slices.
- Extended the Kotlin adapter contract with a Debts capability group for debt/loan list, selected history, create, payment, write-off, close, delete debt, and delete payment flows; debt-card editing and import/export remain pending beta.1 slices.
- Extended the Kotlin adapter contract with a Mandatory capability group for template list/create/update/delete/delete-all, generated record creation, auto-pay application, and previewed CSV/XLSX replace-import/export; `.xls`, JSON backup/export, current-rate import, and wallet creation from import remain pending beta.1 slices.
- Extended the Kotlin adapter contract with a Settings capability group for wallet list/create/delete and read-only audit flows; wallet edit and broader Settings surfaces remain pending beta.1 slices.
- Extracted reusable Rust storage CSV helpers alongside the Excel utility so later tabs can share bounded tabular import/export infrastructure instead of duplicating Operations-specific CSV I/O.
- Kotlin Desktop: "Expense" in the Operations filter lists mandatory payments too, as Analytics counts them (Tkinter lists them apart). "Delete all" is not offered while a filter is on, and its shortcut says to reset the filter first: it used to delete the whole ledger, not the rows shown.

- Tags may share a color. The color window shows the whole palette, and any color of it can be chosen. A new tag still takes the first free color by itself, and the app no longer changes repeated colors on its own. Update every device: an earlier version replaces a repeated color of one of the tags, and the replacement syncs back. Only colors are affected.

### Removed

- Removed the alpha TCP sync daemon from the Rust engine (`ledgera_engine_sync` crate root) and its Python exports `sync_start_daemon`, `sync_stop_daemon`, `sync_status`, `sync_discover_peers` and `sync_push_once` from `ledgera_core`. It accepted unauthenticated JSON over TCP and the Tkinter app never started it; without the exports the Python bridge reports sync as unavailable and the status bar shows "Sync: off". P2P sync for the Kotlin client is unchanged.

### Fixed

- Operations: "Delete all" saves a copy of the ledger first, and deletes nothing when it cannot. The copy is under Settings, Data. Only the other devices made one before.
- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Sync between devices no longer fails to start, with "Sync failed" until the next launch, when the ledger is being written at the same moment. It happened as the app opened, mostly on a slow device.
- Sync: a transfer changed on two devices, the sum on one and the day on the other, keeps both changes. When both changed the same thing, the later edit wins for the transfer, its operations and the commission together. Before, the transfer and its operations could show different sums.
- Sync: when two devices change different things in one operation, both get both changes, whichever asks first. One of them could keep only its own change. Operations that stayed different are made the same after the update.
- Sync: after a clock that ran more than a day ahead is put right, the edits of that device reach the others again. They used to wait there until the wrong date came.
- Connecting in one tap: when a device that leaves its group does not get into the new one (the load was cancelled or failed, or the ledger never came), the cloud goes on as before. It used to stay off.
- Operations: with the journal at its top, an operation from another device is seen at once. It used to stand above the visible rows until the list was scrolled.
- Reports on a phone and payment templates show the name of the main wallet in the language of the app.
- Sync: an operation whose tag or debt was deleted on this device no longer stays "not applied yet" forever. It comes without the tag or the debt, and both devices show the same.
- Sync: "Restore mine" on one line of a transfer brings the whole transfer back, with both its operations and the commission. Before, the transfer and its operations could show different sums.
- Sync: after "Merge" a goal that counted the main wallet goes on counting the wallet with its money, not the main wallet of the other ledger.
- Dashboard: editing a goal whose marked wallets or assets were deleted no longer makes it count all the money in its currency. The form says that they are gone.
- Sync: when taking a ledger from another device fails half way, the entries of this device come back. Before, the ledger could stay empty.
- Sync through the cloud: the copy made before another device deletes many operations has all of them. The first ones could be missing. Both devices need this version.
- Currencies: of a rate entered by hand and a fetched one, the one with the newer date counts; on the same date the one entered by hand. One old rate entered by hand used to replace every later fetched rate of its currency, in new operations, payments and balances. Amounts already stored do not change.
- Debts: deleting a payment of an overpaid debt says that its operation stays in the journal and in the wallet balance unless it is deleted too.
- "No currency rate for USD on …" shows the date in the format of the region.
- Ledgera could crash as it starts, most often on the first start: two threads called the engine for the first time at the same moment, and one passed it a wrong address. The first call now happens alone.
- Sync: a second mass deletion by another device within ten minutes of the first makes a copy of the ledger too when anything was added or changed in between. Those entries were in no copy.
- Sync: after the other device cancels its first load, this one no longer says that it is not in the group any more.
- Sync: a device that takes changes sent by the other one shows "Syncing…" and how many are left, and "Waiting to be sent" goes down during a long exchange.
- Sync: a device whose Ledgera is too old for the ledger of a group (goals with chosen wallets or assets) is refused before the load, with a request to update. It used to stop half way and say that the connection broke. Builds before this one do not say what they read, so all of them are asked to update when they join such a group.
- Sync: a long exchange shows how many changes are left, and its device no longer reads "Offline" meanwhile.
- Sync: after the other device cancels its first load, this one no longer keeps saying "Connected to" it.
- Android: the keyboard closes when a group is joined by address and code. It stayed open over the Sync page.
- Sync: a deletion of many operations by another device took several times longer than loading them.
- Sync: after the ledger file was put back by hand from an older copy, entries this device had made later did not come back from the other devices.
- A device that cancelled its first load stayed among the paired devices of the one that gave the ledger, sometimes with a message that it had changed the sync key.
- "Entries before replacement": copies made within one minute show the seconds, so they can be told apart.
- The form of an operation names the categories of the program ("Комиссия", "Обязательные") in the language of the app, as the journal does. It showed "Commission".
- "Add transfer" with a single wallet says that two active wallets are needed. It stood disabled without a word, and the shortcut opened a form that could not be saved.
- Android: "Protect the ledger" speaks of the device and its apps. It told of disks, an SSD and "your account", which is about a computer.
- The name of a wallet beside the journal goes on to a second line instead of being cut ("Основной кошел…") when a large amount leaves it little room.
- Budgets: a budget for the category "Mandatory" counts mandatory payments by itself. Without "Include mandatory" it always stayed at zero, without a word (Tkinter does so too). The form says whether such payments count.
- Forms: a category, a note or a tag typed in full is no longer suggested once more; the suggestion covered the next field and took its tap.
- A profile in the archive shows an operation or a transfer as text with "Close", not as a form with "Cancel" that looks as if it could be filled in.
- "Join a group" in the sync settings did not open again after a cancelled load, or after another join, until the app was restarted.
- Sync: a device behind NAT on the same computer (an emulator, a virtual machine) could be remembered at the computer's own address. Such an address is now forgotten, without an error on the screen, and the device exchanges from its side.
- Dashboard: a goal with enough money counts as completed and is marked "Reached"; it counted only after "Complete" was pressed (Tkinter counts it so).
- Android: the entries that "Replace with the group's data" replaced can be reached. Settings, "Data", lists the copies made before it with their date, to restore or to save to a file, and the message names that page instead of a path into the app's own folder. The desktop has the list too and keeps the path.
- Android: when the system ended the app in the background, an open form was gone with what was typed in it. The section, the page of the settings and the form are there again, checked against the entry as it is now. Passwords and keys are never kept.
- Android: a new operation being typed, a scroll and an open list of filters come back after the system ends the app. What was kept of a section was looked for under a key that is another one in every process.
- The commission of a transfer no longer shows the service mark `[transfer:1]` as its note in the journal, its form and Reports. The stored note and the exported files are as before.
- Sync: entries of a device could stay unseen by another one after a cancelled replacement of the ledger, when the device joined the same group again with a merge, and after the ledger file was put back by hand from an older copy. The others remembered a place in the journal that the ledger had gone back behind; its numbers now only grow.
- Sync: an entry could stay missing on a device for good, with both saying "Synchronized", when another device of the group answered at a remembered address. An exchange now checks which device answers before it asks for changes, and a device no longer exchanges with itself. After this update every device reads the entries of the others once more from the start, so what was lost comes back; update all devices.
- Debts: deleting the extra payment of a debt paid off on two devices ("Overpaid by") no longer opens the debt again. The payments that stay still cover it, from the Debts tab and from Operations.
- Payments: "Add to records" counts a template in another currency at the rate of the payment's date, as auto-payments do, not at the rate saved when the template was made. Without a rate for that date it says so and adds nothing.
- Editing an operation: "Save" did nothing after a color was chosen for a new tag. In an operation that already had a tag the color window offered the taken colors as free ones, and the engine refused them; on Android the reason was hidden under the form. The window now knows the colors of all tags, and the form shows why it was not saved.
- Tags: an operation can have three tags, and a fourth one used to disappear after "Save" without a word. The form now says so and does not save until one is removed.
- Tags: with two new tags in one operation, the first one no longer takes the color chosen for the second.
- Android: the window with a new recovery key, "Join a group" and "Auto-payments are waiting" keep their buttons above the on-screen keyboard. On a phone the date of an auto-payment has a line of its own; next to the amount only its year was visible.
- Sync: "Cancel" stops the load of a ledger also when the other device is heard on the network at that moment, for one while it shows a pairing code. The load went on in the background and replaced the entries of this device. The message about a cancelled load no longer stays over the next one.
- Tag color: the window opens on the colors that can be chosen. New tags take colors in palette order and a taken one cannot be pressed, so with 15 tags or more every color in sight did nothing, without a word. Taken colors now come last. The color button also works after the comma that follows a tag, and without a tag it no longer looks as if it could be pressed.
- "Source code" in About no longer closes the app on a device without a browser.
- A platform that leaves out a file, clipboard or settings action of the shared screens no longer compiles; such an action used to do nothing without a word.
- Android: "Copy" and "Save to file" of a recovery key work; they did nothing. When either fails, the window of the key says so.
- Restoring a backup warns that the other devices get it too when they are met only through the cloud. The warning counted only devices paired on the local network.
- A backup of a ledger with two budgets for the same category and overlapping dates restores again. Such budgets come from two synced devices that each made one before they met, and the copy was refused as damaged.
- Kotlin clients: a budget takes a category of the program by the name the journal shows ("Обязательные"): typed so, it used to count nothing. Budgets show such categories translated too.
- Sync: the Synchronization page looks for devices again by itself when the search could not start, during an import for one, and the error goes once it works. "Retry" after a broken first load no longer says that the connection broke while the ledger is on its way.
- Analytics: the amounts of the chosen day or month stand under the cashflow chart. They stood over it, where the tallest bars ran into them. On a phone and a tablet the hint gives its place to them.
- Journal, payments, budgets, settings lines and the circles of colors and icons darken in their own shape under a finger or a mouse, not as a rectangle over the rounded corners.
- Android: under an open debt on a phone the whole payment opens its operation, not only the words "Show operation".
- Android: the "+" button of a phone appears and leaves with its whole shadow, without a rectangle around it.
- Kotlin clients: an empty ledger no longer shows tall empty cards, and "Assets" says what to add. "Debt / Loan" and the period of a template are chosen with the same chips as "Income / Expense". A new operation and a new transfer start in the amount, and the cursor of a filled field stands after its text. Settings show a wallet in another currency with its own balance first. The room under the wallet buttons, around "Set" and between the themes is even.
- Android: the section of the mandatory payments has one name on phones and tablets, "Refresh assets" is in the menu of the Dashboard, and long titles take two lines with large text instead of being cut.
- On a phone on its side the "+" button no longer covers "Filters" over the journal: they stand next to the heading there. The names of the sections in the side menu are centred when they take two lines, and a long one is drawn smaller instead of breaking inside a word.
- Kotlin clients: sums no longer break in the middle of a number. Where one does not fit it is drawn smaller or goes under its words: the wallets, the journal, the asset structure, the monthly report and the summary. The asset ring stays inside its card.
- Kotlin clients: capital and cash-flow charts open at the latest months in a wide window too, and the monthly report there shows all its months instead of nine and a scroll bar.
- Kotlin clients, accessibility: a switch or a box to tick is one line that can be tapped anywhere and is read out with its words; the tag colour button and the boxes in lists have names; card titles are headings.
- Kotlin clients: a form that has not been filled in yet says what is missing in grey, not in red (asset date, wallet name, rate, distribution item), and a new budget cannot be created while something is missing.
- Kotlin clients: edit forms show amounts the way the region writes them ("180 000,00" instead of "180000.00"); a percent keeps all its digits.
- Kotlin clients: the default category "Mandatory" and the sources of rates are named in the person's language, and technical wording is gone from the report filters and the form of an own rate source. The source of a rate typed by hand is optional.
- Kotlin clients: "Net worth" in Analytics never counted assets and is now called "Money in wallets"; the capital chart there says the same.
- Kotlin clients: "Delete" is red everywhere, and the chosen icon of a wallet has an outline like the chosen colour.
- Android: with the largest text of the system the report filters, the capital chart, the journal and the form for joining a group stay readable. The forms for joining a group, a rate key and a budget scroll above the keyboard instead of squeezing the field being typed in.
- Android: a phone on its side keeps the layout of a phone instead of that of a tablet.
- Android: rows of assets and distribution items are tall enough for a finger, and the buttons of a budget are under the budget itself; a second tap lets go of it.
- Analytics: with no expenses the "Expenses by category" card is as wide as the others, on a phone and in a narrow window.
- Android: a message rises from the bottom over everything else, no longer out of a corner, and leaves the bar under it to the finger.
- Android: the bar over the screen, the tabs of "More" and the pages of the settings keep the same edges, corners and distances as the cards under them.
- Android: the buttons of the mandatory template no longer break their words. In Dashboard long asset names and the buttons of a goal keep their words whole with large text.
- "Checking engine" no longer appears over a ledger that is still loading.
- Reports: PDF now names the same number of exported rows as XLSX and CSV. It also counted the lines of its summaries.
- Phone: the header of the payments section has the same name as its tab.
- Currency rates: when the chosen provider did not answer, the message no longer asks for the key of the spare one. Every provider shows its own answer instead of that of the last refresh, the default provider stays on after a failure, and the supported currencies include those the providers gave rates for.
- Screen readers name the colors and icons of a wallet and the colors of a tag. An empty journal without a filter no longer blames the filter.
- Analytics: the cash-flow bars name the day and the month under them; with some regions the months read "/2026". On a phone the year fits whole and half a month is seen at once.
- Cloud sync starts by itself when the app was opened without a network. It used to stay off until the next launch. Local-network sync no longer fails to start without one.
- Restoring a backup on a synced device no longer replaces the main wallet of the group: the other devices, and those that joined later, got a new row for it, and the audit reported "System wallet id=1 is missing". The balances and operations were right. The audit now looks for the main wallet by its flag, not by its number, so ledgers already changed this way pass, and a device can join their groups without its own main wallet getting in the way.
- Kotlin Desktop: a damaged backup, an unreadable file or a copy that could not be saved is named again in Settings and in the first-run wizard. The app only said "The request failed"; the reason was in the details.
- Import of operations from CSV and XLSX no longer drops the links of mandatory payments with their templates, also when several templates look alike, the journal has changed since the export or a payment was edited in the file. Links that earlier imports dropped come back at the next start where it is clear which template a payment came from.
- Import of an operations file of the Tkinter build no longer adds a second copy of each debt operation without its debt: such a file does not name the debt, so a row that repeats a debt operation of the ledger takes its place and its links.
- Reports and Analytics: deleting an emptied wallet that has history no longer takes its opening balance out of the totals. Its operations stayed counted, so a wallet opened with 1000 and spent to zero lowered the final balance and the net worth by 1000.
- Reports: a report on a category or a tag starts from zero, as in the Tkinter build. It showed the balance of all operations before the period, and the final balance added the category to it.
- Reports: the capital chart in the PDF of one wallet counts its transfers and ends at the final balance.
- Operations: without a rate for one currency every wallet lost its current balance, and a wallet in that currency showed a wrong sum (its opening balance in dollars plus its operations in tenge). Such a wallet now says which rate is missing, in Settings too, and the others show their balances and sparklines as usual.
- Reports and Analytics no longer refuse when a currency has no rate on this device, which an opening balance in it was enough for. They count the rest and name the currency; a figure without a rate is a dash and a partly counted one is marked "incomplete". The exchange difference counts only amounts that have a rate. Exported CSV, XLSX and PDF reports carry the same note under the title.
- Dashboard: a goal in a currency other than the base one counts a wallet in that currency right. It added the wallet's opening balance in dollars to its operations in tenge.
- Reports, their CSV, XLSX and PDF files and Analytics show the types of operations and the categories the app itself gives ("Debt", "Debt payment", "Commission") in the language of the app.
- Reports: the operations in an XLSX file at current rates are at current rates, like its totals and the CSV file. They were at the operations' rates.
- Rates: one refresh without a network no longer keeps an ordinary ledger on the built-in rates (500 tenge for a dollar) or on old ones shown as today's. Every later refresh took them again without asking the bank. When no provider answers, nothing is saved and Settings says so.
- Distribution: a fixed month shows only what was fixed, under the right items. Items added later got a share on top of it, and after sync the amounts could stand under other items.
- Settings: when no provider gave rates, the page no longer says "Currency refresh completed: 0 rates" next to the error.
- Kotlin Desktop: messages of the Dashboard ("Dashboard updated", "Another device deleted this entry") appear over the page like on the other screens. They stood at its top, out of sight on a page scrolled down.
- Kotlin Desktop: an operation of a deactivated wallet shows the wallet's name and icon in the journal, not "wallet #2".
- Kotlin Desktop: the check of the distribution structure ("Sum of top-level item percentages…") is translated.
- Kotlin Desktop: an open edit form no longer undoes in silence what another device changed. Saving a mandatory template, a wallet, a budget limit or a distribution item put back the values the form had opened with; an operation, a transfer and a debt did so after a warning. Now every edit form takes the new value of a field you have not touched, and asks only when the same field was changed on both devices. An amount with its currency and rate counts as one field.
- Kotlin Desktop: the payment and delete windows of a debt, "Add to records" and the delete window of a template stay on their entry when its local number changes. If another device deletes the entry, every such window closes with a message.
- Import of operations (CSV and XLSX) takes back every file this ledger exported. Operations of a deleted wallet were left out, and importing the file removed them from the journal. A file with debts was refused once an earlier-dated operation had moved the record numbers, or when a debt payment had been deleted and its operation kept. Rows of debts are now matched by type, date and amount.
- Kotlin Desktop: Enter in the dialog of a distribution item saves the percent that is typed. It closed the dialog with the old one.
- Kotlin Desktop: common refusals say what is wrong instead of "Unable to complete the request": a payment above the remaining debt, a missing rate, a taken wallet name, an overlapping budget, an export over a file open in another program, and each refused row of an imported file. The message at the bottom of the window is no longer in English.
- Kotlin Desktop: a budget with an empty date asks for that date instead of its format.
- Kotlin Desktop: the title of a card stays above its buttons when they take several lines in a narrow window.
- Kotlin Desktop: with several devices in the account, the Account card says that signing in alone does not share the ledger. It listed the other device as if they were exchanging.
- Kotlin Desktop: builds of this branch call themselves 3.0.0-beta.2, not beta.1.
- A backup restored in the place of a locked ledger is there after a crash half way: the next start finishes the replacement. It used to open an empty ledger. When the disk refuses both the replacement and the way back, the locked ledger keeps its key file and journal beside it.
- Kotlin Desktop: one recovery key for the encrypted ledger and the cloud, also when something breaks. "Create a recovery key" in a profile beside an encrypted one no longer gives the cloud a second key: it asks for the one you have. When the server does not answer while the key is being replaced, the app says that both keys must be kept and finds out by itself which one the cloud took. When the key in the cloud was changed on another computer, the Synchronization and Data pages say so. One window, "One recovery key for everything", finds out what the key you enter opens and moves the other side to it. "Check the recovery key" checks the copy in the cloud too. UniFFI: `relay_recovery_key_ids`. See `docs/adr/0014-profiles.md`.
- Kotlin Desktop on Linux: "Protect the ledger" is off when `secret-tool` is installed but no keyring answers. It said so only after the recovery key was written down.
- Kotlin Desktop: turning protection on or off and making a new key wait up to 30 seconds for a save that has begun, and leave the ledger as it is if that is not enough. They waited 5, after which a save of several steps could be cut off.
- Kotlin Desktop: a wrong recovery key or password says that one mistyped character is enough. The password of a copy is measured as the engine does it: four emoji passed the form, and then the copy was not saved.
- Encryption: a ledger that an update left beside the restored one after it was taken back (`ledgera.db.from-update-…`) is encrypted together with the ledger, with a key file of its own. It stayed readable for good.
- Encryption: copies kept by the updater that could not be deleted when the ledger was encrypted are tried again at each opening, like the automatic copies. One that is in use no longer keeps the others, and those of an update still being installed stay until it is over.
- Kotlin Desktop: a missing or damaged key file of an encrypted ledger is noticed. The protection card promised that the recovery key opens the ledger, though it could not any more. Now the card and a notice at every start say so and offer a new key; if another profile is encrypted, the file is restored by itself and the recovery key stays the same.
- Kotlin Desktop: a recovery key made while signed out of the account is remembered as unknown to the cloud. After signing in the Account card asks for the key of the ledger if the cloud has a copy; the copy used to stay behind the old key without a word.
- Kotlin Desktop: a profile in the archive no longer asks to check the recovery key on a card it does not show. The question comes when the profile returns.
- Kotlin Desktop: the fields of a form are as wide as the form in the asset, goal, distribution item, mandatory template, mandatory payment, currency rate and API key windows; some ended halfway. The asset categories go to a second line instead of being cut off, and "Refresh assets" is no taller than its rows.
- Kotlin Desktop: a click beside a form with something typed in it no longer closes it. What was typed was lost without a question, on every tab. Cancel and `Escape` close it as before, and an untouched form still closes by such a click.
- Kotlin Desktop: values typed in "Refresh assets" stay when a sync changes an asset meanwhile. They were all reset.
- Kotlin Desktop: "Refresh assets" saves only the assets a value or a note was typed for. It saved all of them as of today, so on every synced device the old value replaced one just entered on another device. "Edit asset" no longer puts back values that a sync changed while the form was open.
- An asset or a wallet that a sync brings in a currency without a rate on this device no longer stops the Dashboard or Operations: they kept showing the old data, so a new asset seemed not to arrive. It is listed, and the Dashboard says which rate is missing and that the totals are without it. UniFFI: `DashboardDto.missing_rates`.
- Kotlin Desktop: "Add to records" and "Delete" in the form of a mandatory template open over it, so unsaved changes of the template are still there after Cancel. They were lost.
- Kotlin Desktop: the messages after an action ("Debt created", "Wallet deleted") and the question before deleting a mandatory template no longer show internal numbers.
- Kotlin Desktop: a device that is in a sync group already can enter the code of another device of the cloud account: "Join a group" next to "Add a device" in the Account card. The code field was shown only to a device without a group, so after a local pairing, or in a new profile, there was nowhere to type it.
- Dashboard opens when there is no rate for the currency of a deleted or deactivated asset; the past months of the capital chart are then without that asset. It used to show only an error, since such an asset still counts in the months before it was deleted or deactivated.
- Sync: a device updated after an asset was deleted or deactivated on another one learns the date. The earlier build took the edit without it, and after the update the asset stayed in the list and in net worth on that device for good.
- Kotlin Desktop updates: the copy made before an update takes the `-journal` file of a closed profile along. After a crash in the middle of a write the ledger could not be brought back whole without it.
- Kotlin Desktop: switching the profile in Settings asks about unsaved input, as the menu under the app name does.
- Kotlin Desktop: turning on encryption in a second profile says what it does not protect from, as in the first one.
- A new ledger started from the "The ledger is locked" screen no longer keeps the group key of the locked one. Turning sync on again put it back into the old group without asking, and the two ledgers mixed. A crash between the two steps is made good at the next opening.
- "Make a new key" says so when the cloud took the new recovery key but the ledger did not, and keeps saying it after a restart until both have the same one. It used to say that the old key still works, though it no longer opened the cloud copies.
- A readable copy of an encrypted ledger that a crash left beside it (`.converting`, `.restored`) is deleted at the next start, in every profile. Automatic copies that could not be protected when the ledger was encrypted are tried again at each opening.
- Kotlin Desktop: the amount of a mandatory template in a foreign currency can be edited. Only the amount in the base currency could be, which auto-payments do not use. The base amount follows at the template's own rate and can still be set by hand. UniFFI: `UpdateMandatoryTemplateRequest.amount_original`, `MandatoryTemplateQuoteRequest.rate`.
- Kotlin Desktop: long lines in the delete confirmations wrap instead of being cut with an ellipsis, so the amount of a transfer between wallets with long names is visible. When the text does not fit a low window, it scrolls.
- Kotlin Desktop Operations: ticks of "Selective delete" and the selected row stay on their operation when an operation with an earlier date is added or a debt is paid. The ids move then, and "Delete" could remove the neighbouring operation. The confirmation now names what will be deleted: date, category and amount.
- Kotlin Desktop Operations: while a date of the filter is being retyped, the period the list is still narrowed to stays in the strip of conditions, and the other conditions apply at once.
- Editing a transfer checks every wallet it touches. A smaller amount or another receiving wallet is refused when the first receiver has already spent the money and may not go below zero, and an edit that takes nothing (a note, a smaller amount) passes from a source already below zero. Deleting a debt payment together with its operation warns about a wallet that will go below zero.
- A wallet that may not go below zero no longer does so through its operations: a new expense, an income turned into an expense, a larger expense, a smaller income, or an operation moved to another wallet is refused when the money is not there. Edits that take nothing out still pass, also for a wallet already below zero. The reason is now shown ("Not enough money in the wallet, and it may not go below zero"), for transfers and debts too. Deleting an income or a transfer stays possible, but the confirmation names the wallet that will go below zero and its balance. "Allow negative balance" can now be changed for an existing wallet too (Settings, Edit wallet), not only when it is created.
- Cloud sync: when a device with an older Ledgera asks to join a profile that needs a newer one, the notice about it stays on the device that showed the code. The next exchange could hide it at once.
- Cloud sync: switching to another profile and closing the app no longer wait up to five seconds for a request to the server to end.
- Kotlin Desktop: after joining a group in the first-launch wizard, it no longer asks for a base currency and a balance when the group has no entries yet and counts in the default currency. Another currency chosen there stopped the exchange. A device revoked while Ledgera was closed asks to sign in again instead of showing an account that no longer answers.
- Kotlin Desktop: the outer half of the ring in "Expenses by category" now reacts to the pointer too.
- Currency rates: a currency worth less than half a millionth of the base one (the rial in a ledger kept in dollars) made every balance unavailable and the operations impossible to load. It keeps its exact rate now.
- Cloud sync: when another device was revoked while this one was sending, its next change could go up before the notice of the new key. The other devices then said "changes from a device with an old group key were skipped" about it, also after pairing again. The notice now always goes first.
- Restoring a backup that holds only the main wallet and its starting balance no longer brings the first-launch wizard back, which could have replaced the restored currency and balance.
- Cloud sync: when two devices asked each other for the whole ledger in the same second, one took the other's request for its own and did not answer, so a device restored with the recovery key could stay without the older entries.
- The Python storage layer and the JSON to SQLite migration work with the current schema again, where `description` is called `note`. A ledger created by 2.x keeps its `description` columns and is read and written as it is.
- Cloud sync: a device that was left out of the group and paired again no longer says for a while that the other device has an old key.
- Cloud sync: a page of changes larger than 10 MB no longer stops the feed. The server ends a page near 4 MB, and the app reads larger ones from an older server.
- A full backup of a ledger with a custom rate provider can be restored again: it was refused with "missing required column 'updated_at'". Backups already made this way restore too.
- Kotlin Desktop updates: nothing is written to the ledger after its copy is made. Sync that was still waiting for a slow keyring, the hourly rate refresh and the open window could write after it, and that change was lost if the new version did not work and the previous one was brought back. The app now also waits up to 30 seconds for a save or an import that is under way, and calls the update off with a message if it takes longer.
- Sync: five problems that showed only "Sync failed" now have their own words: the other device left the group, the other device is just turning sync off, devices cannot be found automatically on this network, the cloud server could not send the email with the code, its certificate could not be verified. When the other device runs the older build, the message asks to update Ledgera there instead of here.
- Kotlin Desktop: the tray notification about a changed sync key no longer comes again when another sync error shows in between.
- Kotlin Desktop on Linux: the tray icon is no longer cut off, and its rounded corners show the panel instead of a light square. It is drawn at the size the panel gives it (16 px in GNOME) and again when that size changes or the panel restarts its tray, as GNOME does after the lock screen; the icon also comes back when that restart had dropped it.
- Sync: stopping sync, "Revoke" and leaving the group now end an exchange that is under way. With more changes than fit in one page (500 received, 200 sent), the exchange used to run to its end: a revoked device got the rest and came back into the list of devices, a device that left the group went on receiving, and entries were still written after sync had stopped. Now the page being written is finished and nothing follows it; the next exchange goes on from the same place.
- Cloud sync over a slow connection could leave a device without older entries, with no error: when a new device joined (or another one asked for the whole ledger) while an edit was still on its way to the server, and when a device joined its own group again and the others' entries came before its new key. After the update each device sends its whole ledger to the cloud once, so entries lost this way arrive.
- Sync: joining a group by an address that leads back to the same device (a forwarded port of a virtual machine) says so instead of "The other device is not showing a pairing code". The sync card shows the port this device listens on, and warns when the usual one (53319) was taken: the app then silently used another port, and an address without a port did not reach it.
- Sync: a device that joined its group again on the local network was still asked for a pairing code by the cloud, even after a restart. A device that left a group and started another one deleted the recovery key of the first. An edit made within two seconds before joining a group could be sent with the old key and never reach the others.
- Kotlin Desktop: Dashboard, Budget, Analytics and Distribution show a saved operation, debt or payment without F5. The engine now says that the ledger changed (new UniFFI call `ledger_revision`): the open tab reloads at once without a loading state, the others when they are opened, and a tab whose data did not change opens without reading the ledger. Dialogs, drafts, filters and selection stay. A built report is not replaced: "The ledger has changed since this report" with "Refresh" appears above it. See ADR 0010.
- Auto-payments: only a planned date that still waits can be booked or skipped. An empty, wrong or future date used to be booked and its decision synced to the other devices.
- Auto-payments in another currency are booked at the rate of the payment's date, like debts, not at the rate saved when the template was made. Without a rate for that date the payment keeps waiting and says so. Booked records do not change.
- Budgets: the pace is judged by the share as shown, rounded to one decimal, and a budget with a limit of 0 is no longer always "overspent". Both as in v2.6.
- Kotlin Desktop shows the times of sync, replaced edits and cloud devices on the computer's clock and in the region's date format. They were in UTC, so 15:15 in Almaty read 10:15.
- Kotlin Desktop writes the preview of a transfer between currencies and the used cloud space with the region's separators ("12,5" instead of "12.5").
- Kotlin Desktop: when two users of one computer run Ledgera, a second launch brings up the window of the user who launched it, not the other one's. The fixed port 47321 is gone; the running app picks a free one and keeps it in a file next to its lock.
- Cloud sync works behind an antivirus that checks HTTPS traffic and with an own server under a private certificate authority: certificates are checked by the operating system, as for updates. A refused certificate is named as such instead of "no connection".
- Restoring with the recovery key no longer fails half-way when the connection breaks: the device keeps the group key and asks the other devices for the ledger once it is online.
- Cloud sync: a ledger that is busy for a moment is no longer taken for one that was never synced, which sent or fetched everything again.
- Cloud sync writes nothing to the ledger once it has stopped, so a copy made before an update cannot miss changes that the relay already counts as delivered.
- Kotlin Desktop on Linux and macOS: a keyring that does not answer no longer holds sync back for ever. The app waits a minute, long enough to type the keyring password, and goes on without the key.
- Leaving a sync group holds when secure storage does not delete the group key: the device no longer comes back to the group at once or after a restart, and deletes the key as soon as it can.
- Cloud sync: a device that was away longer than the relay keeps changes (90 days) no longer misses them silently. The relay tells it so (`missed` in `GET /v1/changes`), and the devices of the group send their ledgers again.
- Cloud sync: a device that signed out and in again also gets the changes made in between, which it used to miss silently.
- A test run of Kotlin Desktop with `ledgera.profile` opens a ledger of its own (`test-profiles/<name>/v3/ledgera.db` in the Ledgera data folder) instead of the real one. Its tray settings and exchange-rate keys are separate too, it runs next to the real app, and a name that cannot be used stops the start instead of being ignored. `--db-path` still wins.
- Deleting one operation closes the gap in the numbers of the journal at once, as deleting several does. The gap stayed until the next new or edited operation.
- A waiting auto-payment no longer disappears because of another template with the same wallet, category, note and period: a record now stands for one template and one planned date, matched by amount first. A payment booked for one planned day with the date of another planned day does not hide that other day either.
- "Restore from backup" (first-launch wizard and Settings) reads the JSON backup of the Tkinter build, plain or a read-only snapshot, whose checksum is verified. It was refused as an unsupported format, although a move from v2.6 starts with it. Records, notes, tags, transfers, templates, debts, assets, goals, budgets and the distribution history all come over. The file does not name its base currency: it is taken from the system wallet, and a file that contradicts it is refused rather than read in the wrong currency. Rate providers set up in this app stay, and so do its rates when the base currency is the same.
- Restoring a Tkinter backup no longer stops at "rate of KZT is not 1, so the base currency of this backup is unclear" when the amount of a mandatory template was changed in that build. It kept the old original amount next to the new one and a rate such as 1.5, also for the base currency, and copied them into every payment. Such rows now come over with the amount Tkinter showed and counted, at a rate of 1, as long as the other operations confirm the base currency; otherwise the file is still refused.
- CSV/XLSX import of operations and mandatory templates reads such rows of a Tkinter file the same way. They came in with the old original amount and a rate such as 1.5 in the base currency. When the rates show that the file is of a ledger with another base currency, rows in this ledger's base currency with another rate are refused with a message, as transfers already were.
- CSV/XLSX files of operations and mandatory templates name the note column `description`, as the Tkinter build does. It was `note`, so notes were lost without a message in both directions. Files with `note` from earlier v3 builds are still read.
- Transfers between currencies survive a CSV/XLSX export and import, with their commission. The import skipped them, and since it replaces the operations, they were gone. New columns `target_amount`, `target_currency`, `target_rate`, `target_amount_base` and `conversion_rate` at the end of the file carry the receiving side; they are empty for other rows, and the Tkinter build ignores them. Transfers in a foreign currency from Tkinter files are imported too.
- Kotlin Desktop on Linux keeps its sync pairing after a restart or an update: the `.deb` now depends on `libsecret-tools`, without which the group key lived only until the app closed. A keyring that cannot be reached is no longer taken for "nothing stored", is asked again before an exchange or a new pairing code, and a device whose key is gone says how to join its group again instead of "This device is not paired yet".
- Reports and Analytics convert the opening balance of a wallet in another currency to the base currency at its current rate, as the Dashboard and the Tkinter build do. The balance of such a wallet was added as it stood, so 100 USD counted as 100 KZT in the opening and final balance, the capital chart and the net worth. When a wallet with an opening balance has no rate for its currency, the report says so instead of showing a wrong total.
- Debts and loans in another currency are booked at the rate of the operation date: the opening record, payments and closing kept rate 1, so a debt of 50 USD entered income as 50 KZT. A date without a rate is refused with a message. Editing the total keeps the rate the opening record was made at. The funds check of debts now compares amounts in the wallet's own currency, like other operations; it used to add dollars to tenge. Records booked before this build keep their rate of 1: past amounts are not recalculated.
- Cloud sync: "Changes from a device with an old group key were skipped" no longer vanishes with the next exchange, often before the app could show it (and made a test flaky on Windows). It stays until that device sends readable changes again, that is until it pairs again.
- Rates of the National Bank of Kazakhstan load again. The engine looked for the price in the wrong tag of the bank's feed, so every refresh silently fell back to another source. A price quoted for 10, 100, 1000 or 10000 units of a currency is now divided by that number (the Tkinter build does not do this).
- Kotlin Desktop on Windows no longer opens a terminal window for a moment after the start and at every hourly refresh of exchange rates (`curl` now runs without a console), and the splash image no longer comes back for about 10 seconds after the first start of a new build while its class archive is recorded: the recording runs on the bundled `javaw.exe`, not the app's launcher.
- Kotlin Desktop installed builds show the country names of the region list in Russian and Kazakh again. The bundled runtime lacked the JDK's locale data, so they were in English whatever the interface language; running from source was not affected.
- Kotlin Desktop Distribution: the "Selected month" line and the "Fix row" button stay at the bottom of the distribution table card instead of moving up under a short table.
- Sync: the "Waiting to be sent" count no longer drops to 0 when a peer was served its last page but failed to apply it; the peer now acknowledges what it applied (`POST /v1/ack`). A row edited twice before an exchange is no longer journaled as its own base.
- Sync: preparing an exchange no longer scans every table of a large ledger (idle ingest on 30,000 records: 40 ms → 5 ms), and applying a page recomputes debts and tag usage only when it touched them.

- Sync no longer lists another device's ordinary edits of entries it had received from this one as "your edits replaced by later changes": each change carries the version its author started from, and only edits made without seeing this device's version are listed.
- Sync discovery now works when the default network interface is a VirtualBox, Hyper-V or VPN adapter: it joins and announces on every IPv4 interface.
- Sync announcements of paired devices are signed with the group key and stamped; forged or replayed ones can no longer redirect exchanges or make a real device wait out a backoff. The sync server drops connections past 32 at once.
- A ledger file copied to another computer syncs as a new device instead of under the original's id (installation id from the app settings, `SyncStartRequest.install_id`).
- A device that stops answering is reported as unreachable instead of "update Ledgera on both devices"; sync errors carry stable codes (`[sync:<code>]`) and no longer depend on English or system wording.
- The sync service no longer opens a new database connection every 0.5 s and on every announcement or status poll.
- Tag chips on the Kotlin Desktop Operations and Reports tabs now pick black or white text by the tag's own color (whichever contrasts more, at least WCAG AA on every palette color) instead of the theme's on-primary color, which made the text nearly invisible on dark themes and on light tag colors.
- Two devices that started a sync exchange with each other at the same time (an edit on both, an announcement and its reply) no longer stall for 15 s and fail with "No secure connection": the sync lock now covers only work on the ledger, not requests to the peer, and one exchange runs per peer at a time.
- Devices with different base currencies no longer mix amounts. Pairing checks the group's base currency before the code is tried: an empty ledger takes the group's, a ledger with entries in another currency is refused with "Devices use different base currencies". Exchanged pages carry the base currency too, so ledgers that diverge later stop syncing instead of applying each other's amounts.
- Restoring a full backup on a synced ledger now warns that the data on the paired devices is replaced too, including entries made there after the backup.

- Fixed Kotlin Desktop screens loading about twice as slowly once local-network sync is on. The sync triggers grow the SQLite schema roughly fivefold, and SQLite parses the whole schema on every new connection, while storage opened a fresh connection for nearly every engine call. The Kotlin engine now reuses finished connections (an idle pool per database, returned only outside a transaction and with `foreign_keys` as opened; the Python bridge keeps one connection per call). The current-rate lookup also reads only the newest snapshot of each currency instead of the whole refresh history, which grows by one row per currency on every rate refresh.
- Fixed Kotlin Desktop layouts in a small window: card headers (Debts "History" with Pay / Write off / Close / Delete debt, Dashboard "Assets") move their buttons under the title and wrap them instead of squeezing the title and buttons into one letter per line; debt, payment, budget and mandatory-template rows put the amount on its own line when the name would not fit; report wallet and filter chips wrap instead of being cut off. Page toolbars and the Operations wallet chips wrap onto a second line instead of hiding buttons past the edge; the Dashboard overview tiles and goal rows, the Analytics summary and category breakdown adapt to the width, and the Analytics monthly table scrolls sideways instead of breaking headers mid-word. The window now has a minimum size of 640×480.
- Fixed the "FocusRequester is not initialized" warning that Kotlin Desktop printed to the console when a dialog opened. Since Compose 1.8, focusing a requester before its field is attached prints this warning instead of throwing; dialogs now wait until the field they focus is placed. The debt payment dialog now focuses its amount field (its requester was never attached), and the region menu in Settings focuses its search field from inside the menu.
- Fixed one-way local-network sync: a device that joined another (the guest) now pushes its own changes to the host right after pulling (`GET`/`POST /v1/push`, same per-peer cursor as pulls), so its edits arrive even when the host cannot connect back to it, as with a virtual machine behind NAT or a firewall. Background exchanges on announcements push too; peers of an older build still get `/v1/notify`.
- "Join a group" in the Kotlin sync settings now also accepts the address of an already paired device with the code left empty: the address (with a port, for example a VirtualBox VM behind NAT with a forwarded port, `127.0.0.1:53320`) is checked, remembered and synced at once, so "Sync now" on the host reaches a guest it cannot discover.
- Kotlin Settings no longer lets an older reload overwrite a newer one (for example after saving a wallet while the screen was still loading). Dashboard, Analytics, Distribution and the Operations list and currency-transfer quote now use the same `LatestLoad` helper as Debts, Mandatory and Budget instead of their own job/generation counters.
- Fixed local-network sync dropping a peer's "pull now" notice that arrived within 5 seconds of the previous pull from that peer, which left a fresh edit unsynced until the next announcement; only multicast announcements are throttled now.
- Silenced the two Kotlin Desktop compiler warnings: the deprecated `Locale(String, String)` constructor is replaced with `Locale.of`, and `REDUNDANT_CALL_OF_CONVERSION_METHOD` is suppressed in the UniFFI-generated bindings (patched after generation, since the generator owns that code).
- Kotlin UI polish: Distribution and Dashboard "updated" toasts now appear (the following reload no longer erases them), a generated mandatory payment row in Operations shows a read-only notice instead of an edit dialog that would turn it into an ordinary expense, "Delete all" stays available under a filter and warns that it deletes the whole ledger, a generated report survives the hourly rate refresh, and the native engine library is extracted once per build instead of leaving a new temp copy on every launch.
- Rust engine: decimal parsing rejects a bare `-`, `+` or `.` instead of reading it as zero, currency transfers no longer panic on a malformed stored rate, and full-backup BLOB values are written as `hex:` (the old `base64:` label held hex) and decoded back into BLOB columns on restore.
- P2P sync hardening: a joining device uses its own Argon2 setting instead of trusting a `fast` flag from the pairing server, empty or malformed pairing requests no longer use up the five attempts, a device counts as paired only once a peer has joined (not after merely showing a code), a correctly signed request from a device with a clock more than 5 minutes off gets a readable error instead of a bare 401, user-fixable sync errors (wrong code, closed window, clock skew, sync off) reach Kotlin as validation errors, and a failed transaction start in the sync journal is rolled back.
- Kotlin Desktop on Linux and macOS: provider API keys can now be saved in secure storage (libsecret through `secret-tool` on Linux, the Keychain through `security` on macOS); the secret is passed on stdin, never on a command line. Windows keeps Credential Manager; environment overrides still win.
- Kotlin Desktop starts even when the activation port 47321 is taken or the single-instance lock file cannot be opened (for example a file in `/tmp` left by another OS user); the lock now lives in a per-user directory, and a client that connects without sending anything no longer blocks window activation.
- Kotlin autocomplete fields: Enter accepts a suggestion only when one is highlighted with the arrow keys, so typing "Food" and pressing Enter no longer turns it into the first match "Seafood".
- Kotlin Settings and Analytics: a secure-storage failure during "Test provider" now ends in an error instead of leaving Settings loading forever, a failed manual rate refresh is shown instead of being thrown on the UI dispatcher, provider diagnostics such as HTTP 401 stay visible after the screen reloads, and the Analytics spinner stops when a new run is rejected for an invalid date while the previous one was loading.
- Kotlin Debts, Mandatory and Budget: a refresh merges its result into the screen as it is when the load finishes, so a dialog opened, text typed or an item picked during loading is kept instead of being reset to the pre-load snapshot; newer loads cancel older ones, and fast clicks between debts can no longer bring back the previous debt (and send a payment or delete to it). Screens share the new `LatestLoad` helper for this.
- Kotlin Operations transfers: a transfer between two wallets in the same non-base currency can be edited again (validation now follows the wallets' currency, as the engine does), the Add transfer dialog sets the commission currency from the source wallet instead of being blocked for a non-base first wallet, a rates or list refresh no longer drops the currency-transfer quote (the dialog stuck on "Calculating transfer"), and filter edits cancel older loads and stay silent while a date is half typed.
- P2P sync: a slow pull or pairing no longer holds the process-wide sync lock, so status, stop and other sync calls stay responsive; stopping sync now waits for background pulls started by discovery, and exchanges still running elsewhere end with "sync is stopped" instead of writing after the stop.
- Kotlin Operations: a standalone income/expense note can no longer be a `[transfer:N]` commission marker (it would have been deleted together with that transfer), new records cannot be added to or moved into an archived wallet (records already there stay editable), and changing the date of a record or transfer now renumbers record ids in date order like a create does; the edited record stays selected under its new id.
- Hardened exchange-rate refresh: provider API keys and secret headers are passed to curl through a config on stdin instead of the command line (no longer visible in the process list), the `api_key` query value is percent-encoded, redirects are followed manually so every hop must be public HTTPS and credentials are sent only to the original host, the checked public IP is pinned for the request (no DNS rebinding), the private-address check now covers IPv4-mapped IPv6, shared (100.64/10), broadcast and documentation ranges, and responses are size-capped.
- Kotlin dashboard: after the first-run initial balance dialog every screen is reloaded, so net worth includes the system wallet balance instead of staying at 0.00 until restart. Empty totals no longer render as "-0.00".
- Fixed money handling for wallets whose currency differs from the base currency: funds checks for transfers, currency transfers and mandatory payments now compare amounts in the source wallet's own currency; same-currency transfers between non-base wallets store `amount_base` at the base rate instead of rate 1; editing a transfer keeps its currency-transfer columns in step; changing the base currency on a fresh database moves the system wallet with it.
- Fixed Kotlin Desktop operation edits rewriting the stored base amount: an edit that keeps the date and currency keeps the historical `rate_at_operation`.
- Fixed custom currency providers sending a request body that starts with `@` as a local file (curl now gets `--data-raw`, and only HTTPS is allowed, also for redirects).
- Hardened the alpha TCP sync daemon: per-connection timeouts, a 16 MiB message limit and duplicate-safe inbound inserts in an IMMEDIATE transaction.
- Fixed P2P sync edge cases: a merged duplicate (e.g. a tag created on two devices, or a rename onto an existing name) is no longer deleted by the loser's tombstone; failed merges and changes stamped more than a day ahead are parked instead of blocking the peer; answers to signed requests are now signed too, so a forged answer cannot move the cursor or replace a peer address; `pull` stops when a peer does not advance; pairing keeps the group key when the first exchange fails.
- Fixed Settings showing a wallet's initial balance as its current balance when the current balances could not be computed; the card now says the balance is unavailable.
- Fixed transfer validation assuming `KZT` when the base currency is not loaded yet.
- Fixed the Kotlin `?` help shortcut firing while typing in text and date fields; `F1` still opens help everywhere.
- Fixed keyboard-shortcut recovery forgetting the focused field and open autocomplete, which could let idle-only keys such as `Delete` or `Enter` act on the screen or dialog after a failed shortcut.
- Fixed Distribution arrow navigation over an empty tree raising a "Keyboard shortcut recovered" toast.
- Fixed Kotlin decimal parsing (Distribution percentages) accepting JVM-only syntax such as `1e2`, `5f` or `5d`.
- Fixed Budget date validation rejecting dates with surrounding spaces that the save path already accepted.
- Fixed date filters and open drafts silently changing meaning after switching the format region in Kotlin Desktop (for example GB `06/12/2026` re-read as 12 June under US); kept dates are now re-rendered in the new region's format.
- Fixed comma-grouped amounts such as `1,000` being stored as `1.00` in period-decimal regions; a lone comma stays a decimal comma in comma-decimal regions.
- Fixed manual currency rates rejecting the region's decimal comma while rates were displayed with it; the engine still receives canonical `495.5`.
- Fixed PDF statement dates for AU/GB/IE/IN/NZ/ZA disagreeing with the UI date format, the capital chart month labels contradicting the axis caption, and the untranslated `Opening` chart point.
- Fixed Rust PDF money tests that expected a plain space before the currency instead of the no-break space the formatter emits.
- Preserved distinct standalone records that have identical stable fields during local sync by treating canonical fingerprints as counts instead of dropping repeated fingerprints within the same inbound batch; repeated pushes remain idempotent against records already present on the receiver.
- Restored the `utils.backup_utils.json` compatibility seam so backup-export tests that patch `backup_utils.json.dump` still exercise the atomic write path after the backup helper split.
- Made Kotlin Operations transfer creation visibly reflected in the UI by showing wallet balances, a detailed transfer success notice, and an aggregated transfer journal row with source/target wallet direction.
- Added Kotlin Operations transfer edit UX through an `AlertDialog`, preserving commission marker amount while moving linked records and commission markers to the updated source wallet/date.
- Added Kotlin Operations transfer delete UX through a transfer edit action and confirmation dialog, removing linked operation rows and commission markers through Rust storage integrity checks.
- Clarified in the Kotlin transfer edit dialog that transfer commissions are edited as standalone operations and deleted together with the transfer.
- Replaced Kotlin Operations delete placeholders with confirmation-backed delete-all and selective-delete flows that preserve unsupported linked records and report skipped rows.
- Fixed Rust-backed Kotlin wallet creation so the first wallet in a new empty database is marked as the system wallet by default.
- Fixed Rust-backed Kotlin transfer creation and CSV import so transfer IDs are normalized after gaps and linked operation rows plus commission markers keep the remapped transfer IDs.
- Fixed CSV replace-import so source file row order is preserved when assigning operation ids, keeping the Kotlin journal order consistent with old-to-new exports.
- Fixed XLSX replace-import to use the same ordered tabular import pipeline as CSV, preserving source row order and transfer id remapping.
- Fixed Rust-backed Kotlin Operations CSV/XLSX migration so debt-linked operation rows are exported/imported with `related_debt_id`, while same-database replace-import remaps `debt_payments.record_id` to the newly inserted record.
- Hardened Rust-backed Kotlin Operations CSV/XLSX migration for debt-linked rows: missing debts, missing source records, mismatched debt ownership, duplicate source rows, corrupted payment backlinks, and payment-history desyncs now block commit instead of creating detached or partially imported debt-owned records.
- Hardened beta.1 Kotlin/Rust import and delete safety after contract audit: import preview now exposes blocking debt-linked integrity errors to Kotlin before commit, partial import notices include the first skipped-row error, and Debts payment deletion verifies linked operation ownership before deleting a cashflow row.
- Fixed Rust-backed Kotlin Debts payment/write-off/close actions so remaining-balance validation and linked cashflow writes happen inside one storage transaction, with raw debt payment writes rejecting overpayments as well.
- Fixed Rust-backed Kotlin Operations deletion so debt-linked cashflow rows can be deleted from selective and delete-all Operations flows; matching debt payment history rows are removed synchronously and debt remaining/status is restored, while debt-linked rows without payment history are deleted as operation rows only.
- Fixed Rust-backed Kotlin Operations and Debts write/delete paths so `records.id` and `debts.id` are normalized after gaps, with record tags, debt payment links, and debt-linked operation rows remapped in the same transaction.
- Sync: loading a whole ledger no longer waits for the disk of both devices on every page. With a slow disk, replacing a ledger of 14 000 operations takes half the time.
- Restoring and saving a backup name the number of operations. They called the rows of all tables "rows", many times more than there are entries.

### Docs

- Updated v3 beta-cycle documentation: archived historical alpha readiness records under `docs/archive/v3-alpha/`, added `docs/v3_beta_plan.md` as the live beta entry point, and refreshed README/architecture wording for the post-alpha beta track.
- Clarified the local sync documentation around fingerprint-based duplicate detection and record multiplicity.
- Synced `README.md`, `README_EN.md`, and `docs/architecture.md` with the current package layout, direct import paths, and removal of legacy tab/app shim layers.
- Documented the Operations-only fixed tag palette and its SQLite `tags.color` source of truth.

### Testing

- Validated the beta.1 Kotlin shell with `cargo test --manifest-path rust\ledgera_engine\Cargo.toml -p ledgera_engine_kotlin_ffi --lib --bins`.
- Validated `:ledgera-ui:desktopTest` from an ASCII `subst` path because the local Windows Gradle/JUnit worker still cannot load test classes reliably from the Cyrillic checkout path.
- Validated the standalone Operations CRUD slice with targeted `ledgera_engine_storage` record tests and the full `ledgera_engine_kotlin_ffi` lib/bin test gate.
- Validated the Operations transfer creator slice with targeted `ledgera_engine_storage` transfer tests, the full `ledgera_engine_kotlin_ffi` lib/bin gate, and `:ledgera-ui:desktopTest` from an ASCII `subst` path.
- Validated the Operations transfer edit slice with targeted `ledgera_engine_storage` transfer tests, the full `ledgera_engine_kotlin_ffi` lib/bin gate, and `:ledgera-ui:desktopTest` from an ASCII `subst` path.
- Validated the Operations transfer delete slice with targeted `ledgera_engine_storage` transfer tests, the full `ledgera_engine_kotlin_ffi` lib/bin gate, and `:ledgera-ui:desktopTest` from an ASCII `subst` path.
- Validated the Operations bulk-delete slice with targeted `ledgera_engine_storage` delete tests, the full `ledgera_engine_kotlin_ffi` lib/bin gate, and `:ledgera-ui:desktopTest` from an ASCII `subst` path.
- Validated the Operations CSV/XLSX import/export slice with targeted `ledgera_engine_storage` import/xlsx tests, the full `ledgera_engine_kotlin_ffi` lib/bin gate, and `:ledgera-ui:desktopTest` from an ASCII `subst` path.
- Validated the Settings wallet-create slice with targeted `ledgera_engine_storage` wallet tests, the full `ledgera_engine_kotlin_ffi` lib/bin gate, and `:ledgera-ui:desktopTest` from an ASCII `subst` path.

## [3.0.0-alpha.4] - 2026-06-03

### Added

- Added the first Kotlin Compose Multiplatform Desktop project under `kotlin/ledgera-ui`, including the alpha.4 Operations screen for listing records, adding standalone income/expense records, selecting wallets, filtering by record type, and showing basic validation/error states.
- Added the `ledgera_engine_kotlin_ffi` Rust crate with UniFFI bindings for the Kotlin Operations MVP.
- Added Kotlin-facing Rust APIs for filtered record reads, standalone record creation, wallet listing, wallet balances, and engine status checks.
- Added Gradle wrapper/configuration and a `kotlin-alpha4` CI job for Kotlin Desktop jar/test validation on Ubuntu and Windows.

### Changed

- Kept Tkinter/Python as the primary runtime UI while introducing Kotlin Desktop as a parallel alpha.4 client over the same Rust storage engine.
- Matched the Kotlin build to the CI Java 21 toolchain and configured `desktopTest` against Kotlin desktop test outputs/runtime dependencies.
- Disabled local Kotlin daemon/incremental compilation for this Gradle project to avoid Windows cache-lock instability during alpha.4 test runs.
- Kept the Kotlin FFI API intentionally narrow: standalone income/expense records and wallet reads only, with no transfer/debt/budget/distribution write ownership.

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Marked `gradlew` executable in git so Linux runners can invoke `./gradlew`.
- Corrected Kotlin FFI wallet balance DTO mapping so balances include both wallet initial balance and record delta.
- Added Rust FFI test coverage for wallet initial balance and balance after creating a record.

### Testing

- Validated the Kotlin FFI Rust crate with `cargo test --manifest-path rust/ledgera_engine/Cargo.toml -p ledgera_engine_kotlin_ffi --lib --bins`.
- Validated Kotlin Desktop jar and tests with `.\gradlew.bat :ledgera-ui:desktopJar :ledgera-ui:desktopTest --no-daemon` from an ASCII `subst` path that avoids the local Windows Gradle/JUnit issue with Cyrillic checkout paths.
- The UniFFI generator may print a non-fatal warning when `ktlint` is unavailable; generated Kotlin still compiles in the alpha.4 gate.

### Deferred

- Full Kotlin feature parity with the 9-tab Tkinter desktop UI remains beta.1 scope.
- Android, iOS, CRDT sync, transfer/debt/budget/distribution Kotlin screens, and Tkinter deprecation remain later beta/RC milestones.
- The Kotlin Operations MVP does not own schema migrations, import/export, updater, reporting, or broad repository replacement.

## [3.0.0-alpha.3] - 2026-05-31

### Added

- Added Rust-backed planning write-path MVPs for Distribution, Budget, and Debt services while preserving the existing Python public APIs, dataclasses, validation, and GUI contracts.
- Added the first local `ledgera-sync` MVP for additive LAN synchronization of standalone cashflow records between Desktop instances.
- Added Rust-backed AuditEngine v2 parity through a read-only `audit_run` batch path covering the current 15-check audit contract.
- Added seam-level diagnostic logging for Rust bridge capability decisions, sync lifecycle/results, audit execution/fallback, controller sync entrypoints, and planning Rust/Python boundaries.

### Changed

- Extended `bridge.ledgera_bridge` with planning, sync, audit, and storage-control surfaces while keeping `LEDGERA_ENABLE_RUST_CORE=1` opt-in and `LEDGERA_FORCE_PYTHON_FALLBACK=1` rollback semantics.
- Kept Python ownership of public planning models, service signatures, GUI/controller contracts, validation, and dataclass reconstruction while Rust owns selected atomic SQLite mutations.
- Kept sync intentionally narrow: standalone income/expense records only, inserted as new local rows by fingerprint, with no update/delete propagation, CRDT, cloud relay, credentials, or schema migration.
- Made sync discovery startup fail explicitly when the UDP discovery port cannot be bound instead of reporting a listening daemon with a dead discovery responder.

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Aligned Rust audit future-date validation with Python local-date semantics by passing the Python-side local `today` into the Rust audit path.
- Normalized wildcard sync discovery hosts so peers discovered from `0.0.0.0` / `::` resolve to the sender address instead of an unusable wildcard address.
- Exposed controller-level sync daemon options so LAN/discovery mode can be started through the app controller without manual service scripts.
- Hardened Rust/Python seam observability so Rust fallback and partial capability states are visible in debug logs without logging financial payloads or full DB paths.

### Testing

- Added Rust tests for planning write paths, sync lifecycle/discovery failure, AuditEngine v2 checks, and smoke exports through `ledgera_core`.
- Isolated daemon-lifecycle sync tests around the shared Rust daemon singleton so parallel Rust test execution remains deterministic.
- Added Python parity tests for Distribution, Budget, Debt, SyncService, AuditService, bridge capability gating, forced Python fallback, and seam-level logging.
- Validated the alpha.3 slice with targeted `cargo test`, `cargo clippy --all-targets -- -D warnings`, `maturin build --release`, targeted `pytest`, and `npx -y pyright`.
- Manually validated local two-Desktop sync by pushing a standalone record into a second app clone in `0.049s`.

### Deferred

- General record CRUD, transfer sync, debt/budget/distribution sync, update/delete propagation, conflict resolution, CRDT, pairing UI, auth/encryption, Kotlin/Android, and cloud/relay sync remain out of alpha.3 scope.
- Rust-owned schema migrations, WAL bootstrap policy, and broad repository ownership remain future v3 milestones.

## [3.0.0-alpha.2] - 2026-05-30

### Added

- Added Rust-backed analytics hot paths for `MetricsService` and `TimelineService`, including savings rate, burn rate, category and tag aggregates, tag coverage, monthly summaries, monthly cashflow, cumulative totals, and net-worth delta reads.
- Added Rust-backed currency helper paths for provider-order resolution, rate normalization, default-rate derivation, and `CurrencyService.get_rate()` parity while keeping HTTP providers, secrets, and runtime config ownership in Python.
- Added a GUI-oriented analytics refresh snapshot that batches the dashboard refresh path through one compact Rust/Python bridge payload.
- Added alpha.2 benchmark tooling for the analytics refresh path, including backend selection, stale-extension preflight output, and explicit `gui` versus `top10` limit modes.
- Added criterion benchmark coverage for the Rust metrics engine and expanded alpha CI gates for analytics, currency, bridge parity, forced Python fallback, and benchmark compile checks.

### Changed

- Extended `bridge.ledgera_bridge` with typed metrics, timeline, currency, and storage-control accessors while preserving centralized capability detection and fallback policy.
- Updated the analytics tab controller seam so the GUI can use the Rust-backed refresh snapshot without changing the public Tkinter-facing behavior.
- Optimized the Rust analytics refresh path with compact tuple payloads, one-pass period aggregation, deterministic category ordering, and no-tag fast-path handling.
- Kept Python as the owner of dataclass reconstruction, currency provider I/O, secrets, config persistence, and all DB write paths.

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Prevented limited Rust metrics snapshots from satisfying later unbounded metrics queries by requiring exact cache-limit matches.
- Kept analytics snapshot methods optional in the GUI controller protocol so older/fake controllers continue to type-check and use the fallback method calls.
- Fixed Rust/Python parity gaps for empty and whitespace-padded currency codes and strengthened parity coverage for equal category totals and no-tag analytics fixtures.

### Testing

- Added Rust/Python parity coverage for metrics, timeline, currency, analytics snapshots, compact refresh payloads, no-tag fast paths, and forced Python fallback behavior.
- Verified the GUI-like analytics refresh benchmark reaches the alpha.2 speed target when run against a freshly built and installed `ledgera_core` wheel.
- Validated the alpha.2 slice with `cargo test`, `cargo clippy --all-targets -- -D warnings`, `maturin build`, targeted `pytest`, and `npx -y pyright`.

### Deferred

- Rust-owned currency HTTP parsing, provider secrets, SQLite cache persistence, DB write paths, sync, Kotlin/Native FFI, and planning-domain migration remain out of alpha.2 scope.
- Timeline-specific `>=5x` criterion reporting remains a follow-up; the measured speedup target is currently demonstrated on the GUI-like analytics refresh path.

## [3.0.0-alpha.1] - 2026-05-28

### Added

- Added the initial Rust engine workspace under `rust/ledgera_engine` with `core`, `storage`, and `ffi` crates.
- Added the PyO3-backed `ledgera_core` extension and the Python bridge package `bridge.ledgera_bridge`.
- Added Rust-backed parity helpers for money math, balance reads, and selected read-only SQLite repository paths.
- Added alpha.1 CI gates for Rust check/test/clippy, wheel build, targeted parity pytest, forced Python fallback pytest, and pyright.

### Changed

- Kept Rust runtime usage opt-in through `LEDGERA_ENABLE_RUST_CORE=1`; Python remains the default app runtime path.
- Centralized Rust extension loading and capability checks behind `bridge.ledgera_bridge`.
- Updated Windows and Linux packaging workflows to build and install the Rust extension wheel before PyInstaller.

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Replaced `maturin develop` in CI with `maturin build` plus wheel installation so GitHub Actions does not require an activated virtualenv.
- Kept transaction-sensitive and Python-normalized repository reads on the Python SQLite connection to avoid stale reads from Rust's separate SQLite connection.
- Silenced pyright source warnings for the compiled `ledgera_core.ledgera_core` extension imports.

### Deferred

- Rust-owned SQLite write paths, WAL bootstrap, migrations, and ID normalization remain out of alpha.1 scope.
- Kotlin/Native FFI, sync, mobile UI, and broader domain-engine migration remain scheduled for later v3 milestones.

## [2.6.1] - 2026-05-25

### Changed

- Refreshed the packaged Linux AppStream card metadata for the `v2.6.1` patch release
- Unified Linux package marketing text so AppStream and `nFPM` metadata now render from the same packaging-owned source

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Fixed Fedora packaged-updater terminal chooser startup by waiting for the dialog to become viewable before applying the modal grab
- Fixed Ubuntu, GNOME Console, Tilix, and Xfce-family packaged-updater terminal launch by using terminal-specific documented command invocation modes

### Testing

- Added regression coverage for Linux terminal chooser modal startup ordering plus `kgx`, `tilix`, `mate-terminal`, `xfce4-terminal`, and `x-terminal-emulator` launch handoff

## [2.6.0] - 2026-05-23

### Added

- Added runtime migration for packaged user-data roots so existing `FinAccountingApp` installs can move best-effort into the new `Ledgera` data root on first packaged launch
- Added secure-storage compatibility fallback so existing `FinAccountingApp` ExchangeRate API keys remain readable while the new runtime starts writing under the `Ledgera` service name

### Changed

- Completed the full `FinAccountingApp -> Ledgera` rename across product identity, installer/artifact identity, and runtime/internal identity
- Windows bundle identity is now fully `Ledgera`: the checked-in spec is `Ledgera.spec`, the packaged executable is `Ledgera.exe`, and installer packaging keeps the same `Ledgera-<version>-setup.exe` artifact line
- Linux bundle identity is now fully `Ledgera`: the checked-in spec is `Ledgera.linux.spec`, AppImage internal layout now uses `usr/lib/Ledgera/Ledgera`, and `.deb` / `.rpm` system packages now install the bundle into `/opt/Ledgera`
- Packaged runtime state now resolves under `AppData\Ledgera` on Windows and `XDG_DATA_HOME` / `~/.local/share/Ledgera` on Linux
- Runtime environment overrides now prefer the `LEDGERA_*` names while keeping legacy `FIN_ACCOUNTING_*` and `FINACCOUNTING_*` overrides as compatibility fallbacks

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Fixed packaged Linux install-root marker scripts and smoke-check expectations so updater package-kind detection follows the new `/opt/Ledgera` layout
- Fixed startup/runtime continuity during the rename so existing packaged users do not lose updater cache, SQLite data, backups, or OS-backed API credentials when moving from `FinAccountingApp` to `Ledgera`
- Fixed startup input responsiveness so the main shell restores keyboard focus earlier and staggers heavy post-startup refresh work instead of leaving hotkeys and input widgets stalled until the first click
- Fixed packaged Windows hotkeys so `Ctrl` / `Ctrl+Shift` bindings no longer depend on fragile Tk modifier-state masks in packaged startup flows
- Fixed local Linux package verification ergonomics so `.deb` and `.rpm` can be verified independently and missing `rpm` tooling now fails with an explicit message instead of `FileNotFoundError`

### Testing

- Added regression coverage for packaged runtime data-root migration from legacy `FinAccountingApp` paths into `Ledgera`
- Added secure-storage compatibility coverage for reading legacy `FinAccountingApp` credentials and cleaning them up after writing to `Ledgera`
- Added regression coverage for packaged-Windows hotkeys, staged startup focus/refresh orchestration, AppImage desktop/icon naming, optional `.deb` / `.rpm` verification, and Linux install-root marker contracts

## [2.5.1] - 2026-05-23

### Added

- Added persisted downloaded-update state for packaged updater flows, so Windows installers and packaged Linux packages can survive restart with a ready-to-install CTA instead of forcing a second download
- Added best-effort post-upgrade cleanup markers so downloaded installer/package artifacts are removed only after the next successful launch of the target-or-newer version
- Added startup polish for the deferred busy surface and the first-run initial setup wizard

### Changed

- `Settings -> Application updates` now uses a two-state primary CTA: `Check for updates` before download and `Install update` after a valid downloaded artifact is already present
- Packaged Linux update UX is now stricter about runtime honesty: unknown package-kind installs stay on the manual path instead of showing an optimistic ready-to-check state
- Linux terminal-based update handoff now checks that the required package manager (`apt` / `dnf`) exists before spawning the terminal flow

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Fixed startup reconciliation so stable-vs-prerelease comparisons with the same core version no longer raise `TypeError` during cleanup gating
- Fixed malformed persisted updater state handling so broken JSON in `schema_meta` is cleared instead of being silently retried forever

### Testing

- Added regression coverage for persisted install CTA restore on packaged Linux and Windows
- Added startup reconciliation coverage for target-version cleanup and old-version no-cleanup behavior
- Added updater version-comparison coverage for stable vs prerelease cleanup gating

## [2.5.0] - 2026-05-23

### Added

- Added packaged-Linux in-app updater support for `.deb` and `.rpm` installs, including GitHub Release checks, artifact matching by install type, streamed downloads into a user-scoped `updates` cache, and post-download install handoff
- Added terminal-based Linux install handoff for packaged updates, with supported terminal auto-detection, chooser fallback, and persisted terminal preference reuse
- Added package-kind markers under the Linux install root so packaged runtimes can reliably distinguish `.deb` vs `.rpm` during updater selection

### Changed

- `Settings -> Application updates` is now a cross-platform updater surface: packaged Windows and packaged Linux use real download/install handoff flows, while `AppImage` and source-mode runtimes stay on an explicit manual GitHub Releases path
- Windows source-mode updater behavior is now aligned with Linux source-mode: testing/dev checkouts no longer pretend to support in-app installation and instead use a manual release-page fallback
- Updater release discovery is now prerelease-aware: stable builds ignore prereleases, prerelease builds can see newer prereleases and then transition to the final stable release
- GitHub Release scanning now walks multiple API pages instead of depending on a single `latest` or first-page result
- Linux and Windows prerelease packaging metadata now accept release versions such as `2.5.0-rc2` without breaking package smoke checks or Inno Setup product-version metadata

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Fixed packaged-Linux updater detection so the package-kind marker is resolved from the actual install root instead of a `PyInstaller` resource path
- Fixed updater UI consistency so packaged Linux no longer shows a manual/source-mode status block while the update check action is active
- Fixed updater failure fallback so the release page remains available after failed update checks in supported environments
- Fixed stable-client release selection so GitHub releases marked `prerelease=true` stay hidden from stable builds even when their tag looks stable

### Testing

- Added regression coverage for packaged Linux updater selection, terminal handoff, release-page fallback, and package-kind detection from the install root
- Added prerelease updater coverage for `rc -> rc`, `rc -> stable`, stable-ignore-prerelease, and paginated GitHub release scanning
- Added prerelease packaging coverage for Debian/RPM version normalization and Windows installer metadata generation

## [2.4.0] - 2026-05-21

### Added

- Added first-class Linux system-package packaging on top of the existing `PyInstaller --onedir` bundle, with `.deb` and `.rpm` artifacts
- Added a staged Linux package assembly layer under `packaging/linux` for `/opt/FinAccountingApp`, `/usr/bin/ledgera`, desktop-entry registration, icon installation, and AppStream metadata
- Added packaging-owned AppStream metadata plus pedantic validation and Linux package smoke checks in CI instead of relying on release docs as the only metadata source

### Changed

- The Linux release workflow now builds and publishes three `Ledgera` artifact types: `Ledgera-linux.AppImage`, `.deb`, and `.rpm`
- Packaged Linux manual-update messaging now points users to downloading a newer Linux package or AppImage from GitHub Releases instead of mentioning only AppImage
- Packaged Linux install layout is now explicitly defined for system packages: read-only bundle files live under `/opt/FinAccountingApp`, while mutable user data still resolves under `XDG_DATA_HOME` or `~/.local/share/FinAccountingApp`
- Linux package/software-center identity now uses `Ledgera` on `.deb` / `.rpm` package name, desktop/AppStream IDs, launcher path, and artifact names while keeping internal `FinAccountingApp` runtime paths for compatibility
- Windows installer-facing branding now also uses `Ledgera` for installer artifact names, install directory defaults, and updater asset selection while keeping the internal bundled executable name `FinAccountingApp.exe`
- Windows CI now builds and uploads the installer path on non-tag workflow runs too, so installer regressions are validated on PRs and manual runs instead of only on tagged releases
- Added a short documented caveat that `GNOME Software` may omit license details or release notes for locally installed third-party packages even when AppStream metadata is bundled
- Statement/report ordering is now deterministic within the same day by using `date + record.id` as the effective tie-break contract
- Narrowed the Linux Wayland/XWayland `Combobox` policy so `deb` / `rpm` packaged Linux builds now stay on the native `ttk.Combobox` path by default, while `AppImage` and source-mode Linux keep the compatibility fallback for problematic selector flows
- Linux tag autocomplete now uses the custom popup path in `AppImage` and source-mode Linux, while `deb` / `rpm` packaged Linux and Windows keep the native `ttk.Combobox` experience for that selector
- Linux export popup dismissal now treats app-level focus loss as a real close condition so the custom export popup does not remain orphaned after app switching
- Tk widget helpers and Linux popup managers now cancel pending `after(...)` callbacks on teardown to avoid stray Tk callback errors during test and shutdown flows

### Testing

- Added Linux system-package smoke checks for `.deb` and `.rpm` payload contents and package metadata
- Added regression coverage for Linux package rootfs staging, package-env generation, deb payload parsing, and Debian version normalization
- Added targeted regression coverage for same-day statement ordering, Linux export popup focus loss, `Ledgera` title branding, and Tk callback cleanup paths

## [2.3.0] - 2026-05-20

### Added

- Added a dedicated Wayland compatibility layer for critical `Combobox` and popup flows in the Tk GUI
- Added native-Wayland runtime detection with `XWayland` fallback awareness for Linux GUI compatibility decisions

### Changed

- Packaged Linux GUI support now moves beyond the previous `X11`-only contract and treats `Wayland` / `XWayland` as supported through an app-managed compatibility popup path
- Critical readonly selectors now use a custom popup fallback on Linux Wayland-family sessions to avoid fragile Tk `Combobox` popdowns
- Important editable selectors now support deterministic popup selection through the same Linux compatibility layer without changing the default Windows and `X11` behavior
- Linux tag autocomplete now uses the custom popup path only on Linux, while Windows keeps the native `ttk.Combobox` experience for that selector
- Linux GUI compatibility documentation now states explicitly that native Linux `ttk.Combobox` dropdown behavior is not the supported contract for critical selector flows

### Testing

- Added regression coverage for Wayland runtime detection, popup selection behavior, status-bar selector integration, and the theme-layer popdown fallback guard
- Added smoke coverage for Linux popup support in the `Settings -> Currency` comboboxes and a scripted self-test mode in the Wayland combobox debugger

## [2.2.0] - 2026-05-19

### Added

- Added a first Linux packaging path based on `PyInstaller --onedir` plus AppImage wrapping
- Added a dedicated Linux GitHub Actions workflow that smoke-builds AppImage packages on PRs and publishes `FinAccountingApp-linux.AppImage` on tags

### Changed

- Packaged runtime data is now platform-aware: Windows builds keep user-scoped `AppData`, while packaged Linux builds use `XDG_DATA_HOME` or `~/.local/share/FinAccountingApp`
- Linux packaged builds keep the in-app updater disabled for install/download actions and now point users to manual AppImage updates from GitHub Releases instead
- Clarified that this manual-update policy applies to packaged Linux builds specifically, not to every non-Windows runtime
- Documented that the current Linux AppImage target is compatible with `X11` only; native `Wayland` support is not claimed yet

### Docs

- Synced `README.md`, `README_EN.md`, and `docs/architecture.md` with the `v2.2.0` Linux/AppImage packaging flow, platform-aware runtime paths, Linux manual-update policy, and `X11`-only package note

## [2.1.0] - 2026-05-18

### Added

- Added a Windows-only in-app updater flow in `Settings` that checks the latest GitHub Release, detects the Windows installer asset, downloads it with a modal progress dialog, and offers installer handoff from the running app
- Added dedicated updater models and service boundaries for release metadata, download progress, and installer download results
- Added updater-specific runtime paths under `AppData\updates` so downloaded installers stay outside the install tree and outside source checkouts

### Changed

- Reworked the `Settings` layout so `Application updates` is visible on the first screen alongside wallets, currency settings, backup, and audit instead of being buried below the longer currency form
- Relaxed updater version parsing so release tags with suffixes such as `-rc1` or `+build` do not silently disable update detection
- Clarified source-mode updater UX: the app now explains that the downloaded installer updates the installed Windows build, not the current source checkout

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Fixed updater source-mode storage so installer downloads no longer land in the repository checkout
- Fixed the modal updater dialog so download status text advances through real stages instead of staying forever on the initial preparing message
- Added an explicit installer-file existence guard before process launch handoff
- Improved Windows shell registration metadata so the installed app and installer expose cleaner product/version identity to Start Menu and Windows Search
- Removed manual Windows version-resource syncing by generating bundled EXE metadata from `version.py` and letting the installer read its version from the built executable

### Testing

- Added targeted regression coverage for updater metadata detection, streamed downloads, source-mode updater paths, settings updater prompts, and installer launch guards

### Docs

- Synced `README.md`, `README_EN.md`, and `docs/architecture.md` with the `v2.1.0` updater flow, settings layout, and `AppData` updater cache contract

## [2.0.1] - 2026-05-16

### Security

- Moved `exchange_rate_api_key` persistence out of `currency_config.json` and into secure OS-backed secret storage, while keeping env-var override support
- Restored honest `env -> secure storage -> legacy fallback` precedence for the ExchangeRate API key and prevented legacy fallback mode from turning currency settings into a save dead end
- Fixed API-key persistence edge cases so environment overrides no longer erase stored keys and no longer become persisted credentials during unrelated settings saves
- Added runtime security diagnostics for API-key storage mode, user-data location, and packaged-vs-source execution mode
- Added plaintext-data warnings to backup/export flows and defaulted backup/report/operations export dialogs to user-writable `AppData` directories
- Added size guardrails to low-level backup JSON parsing and the standalone JSON->SQLite migration utility
- Tightened secure-storage backend detection, added exact-limit regressions for import size guardrails, and aligned the `Reports` export warning flow with the other export surfaces
- Prepared the Windows release workflow for optional code signing of both `FinAccountingApp.exe` and the installer when certificate secrets are available
- Narrowed signing-secret exposure in CI to the signing steps only and cleaned up the temporary `.pfx`

### Docs

- Documented the current security posture explicitly: `AppData` runtime state, plaintext backup/export files, uninstall behavior, and recommended host protections such as `BitLocker`

## [2.0.0] - 2026-05-15

### Changed

- Reworked the desktop GUI around real per-tab packages with thin public `*_tab.py` compatibility shims instead of flat tab implementation modules
- Finished the shell and tab lifecycle cleanup so lazy build, rebuild, hotkeys, and refresh orchestration now flow through narrower shell adapters instead of a single oversized GUI entry path
- Promoted mandatory expenses into a dedicated top-level `Mandatory` tab while keeping the rest of the settings/runtime preferences flow focused on wallets, currency/rates, backup, and audit
- Aligned the tab architecture across `operations`, `reports`, `analytics`, `dashboard`, `budget`, `debts`, `distribution`, `mandatory`, `settings`, and `infographics`
- Prepared the Windows `PyInstaller --onedir` build layout: bundled resources are now resolved through a shared app-path contract, packaged mutable runtime state moves to user-scoped `AppData`, and the migration utilities remain available inside the bundle as raw Python scripts

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Removed the remaining synchronous `Reports` generate/export hotspots from the UI thread by moving heavy report work onto the existing background execution path
- Stopped `Infographics` month/year filter changes from reloading the full record set on every interaction by reusing a shell-owned cached snapshot
- Tightened shell refresh error handling so lifecycle-safe widget teardown is still tolerated, but real contract and value errors are no longer silently swallowed
- Reduced avoidable work in the records refresh flow and finished several GUI typing and contract-seam cleanups discovered during the refactor wave
- `BalanceService` now excludes transfers by `transfer_id` instead of relying on the literal `Transfer` category label, so ordinary user categories named `Transfer` are no longer dropped from cashflow totals
- `CurrencyService.update_runtime_currency_config(...)` now persists runtime currency/provider changes before mutating in-memory runtime state
- `CurrencyAggregator` now clears stale `last_provider_name` when every provider in the chain fails
- `JsonFileRecordRepository.replace_all_data(...)` now preserves top-level tag metadata during full restore flows, including tag color, usage count, and last-used date
- `RecordService` now prefers `schema_meta.base_currency` as the authoritative base-currency source for inline record edits instead of inferring it from the system wallet
- `app/use_cases.py` now exposes an explicit named re-export surface instead of wildcard facade imports

### Testing

- Full GUI cleanup gate is green: targeted GUI regressions pass, `pyright` passes project-wide, and release-facing docs are synchronized with the `2.0.0` architecture/runtime state

---

## [2.0.0-beta.3] - 2026-05-13

### Changed

- Added a first-run currency setup wizard before the initial usable startup and kept `base_currency` ownership with SQLite after bootstrap
- Aligned `Settings -> Валюта и курсы` with the same runtime currency/provider contract used by the first-run wizard
- Turned `auto_update` into active runtime behavior driven by `update_interval_minutes` instead of passive config metadata

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Preserved inactive fallback-provider settings when editing the active provider mode at runtime
- Applied provider/API-key changes immediately in online runtime instead of waiting for the next scheduled refresh
- Validated user-entered `update_interval_minutes` strictly in the setup wizard and `Settings`
- Fixed the `Settings` currency section so the read-only base currency code is shown reliably

### Testing

- Added targeted coverage for first-run setup, main startup, runtime currency config, auto-update, and Tk-based `Settings` currency UX

---

## [2.0.0-beta.2] - 2026-05-12

### Changed

- Continued the `2.0.0` beta stabilization line on top of the completed `amount_base` / `limit_base` storage migration
- Kept the two-layer currency model stable: `base_currency` remains the persisted accounting layer while `display_currency` stays UI-only
- Carried forward the repository capability protocol cleanup and shell/runtime extraction as the baseline architecture for the next beta update

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Preserved compatibility with pre-precision SQLite schemas by backfilling missing legacy `*_minor` columns before startup rename migration
- Preserved imports from pre-rename CSV/XLSX full-backup files by falling back from `amount_base` to legacy `amount_kzt`
- Preserved legacy JSON repository records and transfers that still store normalized amounts under `amount_kzt`
- Restored transfer reconstruction during CSV full import so valid linked transfer pairs no longer fail integrity checks
- Localized exported report headers and section labels while making base-currency columns explicit with the actual code (for example `KZT`) instead of generic `base currency` wording
- Switched report statement order to `newest first` in both the `Reports` tab and exported statement files
- Taught the generic import parser to accept localized report `CSV` / `XLSX` exports without treating title/balance/subtotal rows as ordinary operations
- Tightened budget/distribution repository capability guards with explicit capability markers instead of empty protocol checks
- Narrowed the `RecordService` base-currency fallback so unexpected repository/runtime failures are no longer silently converted into `KZT`

### Testing

- Full release gate is green: `pyright` passes and the full `pytest` suite passes before beta cut

---

## [2.0.0-beta.1] - 2026-05-11

### Changed

- Promoted the completed `amount_base` / `limit_base` storage contract from alpha migration work into the first beta release line
- Locked the two-layer currency model into stabilization mode: `base_currency` remains the persisted accounting layer while `display_currency` stays UI-only
- Carried forward the repository capability protocol cleanup and shell/runtime extraction as the baseline architecture for beta

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Preserved compatibility with pre-precision SQLite schemas by backfilling missing legacy `*_minor` columns before startup rename migration
- Preserved imports from pre-rename CSV/XLSX full-backup files by falling back from `amount_base` to legacy `amount_kzt`
- Preserved legacy JSON repository records and transfers that still store normalized amounts under `amount_kzt`
- Restored transfer reconstruction during CSV full import so valid linked transfer pairs no longer fail integrity checks

### Testing

- Full release gate is green: `pyright` passes and the full `pytest` suite passes before beta cut

## [2.0.0-alpha.2] - 2026-05-10

### Breaking Changes

- DB schema: `amount_kzt` / `amount_kzt_minor` renamed to `amount_base` / `amount_base_minor` in `records`, `transfers`, and `mandatory_expenses`
- DB schema: `limit_kzt` / `limit_kzt_minor` renamed to `limit_base` / `limit_base_minor` in `budgets`
- Python naming aligned with base-currency storage, including `Record.amount_base`, `Record.signed_amount_base()`, `convert_money_to_base()`, and `wallet_balance_base()`

### Migration

- Added `migrations/migration_002_rename_amount_kzt_to_base.py`; migration runs automatically on startup and is idempotent
- `schema_meta` now stores `base_currency = KZT` for migrated and newly initialized databases

### Added

- Added `CurrencyService.display_currency`, `set_display_currency()`, `to_display()`, and `display_symbol` for runtime-only display conversion
- Added a status-bar display currency switcher that refreshes visible amounts without changing stored base values
- Added `app/repository_protocols.py` to express upper-layer repository capabilities without direct `SQLiteRecordRepository` typing
- Added `gui/shell/*` helpers and `gui/tabs/infographics_support.py` to move shell/runtime and infographics orchestration out of the main Tkinter shell module

### Changed

- Renamed the commercial fallback provider from `open_exchange` / `OpenExchangeProvider` to `exchange_rate` / `ExchangeRateProvider`
- Aligned report/export/status-bar documentation and runtime messaging with the new `base_currency` / `display_currency` contract
- Moved shell/runtime orchestration out of `gui/tkinter_gui.py` into dedicated status, refresh, lifecycle, notebook, preferences, startup, records, and setup helpers
- Switched upper `app`, `services`, and `gui.controllers` layers from direct concrete SQLite typing to narrower repository capability protocols

### Removed

- Removed deprecated `*_kzt` Python aliases and helper methods that had been kept only for the transition period

### Tests

- Added architecture-boundary and protocol-regression coverage for the contract cleanup
- Restored Tk-based local test execution as an optional local gate by validating the Tcl/Tk runtime path separately from product code

---

## [2.0.0-alpha.1] - 2026-05-10

### Added

- `infrastructure/currency_providers.py` with `BaseRateProvider`, `NBKProvider`, `CBRProvider`, `OpenExchangeProvider`, and `StaticProvider`
- `infrastructure/currency_aggregator.py` with `CurrencyAggregator` for ordered provider fallback
- `currency_config.json` for runtime currency-provider selection and OpenExchange configuration
- `CurrencyService.__init__(..., aggregator=...)` dependency injection support for online-rate tests

### Changed

- Replaced the monolithic online rate fetch path in `app/services.py` with provider-backed aggregation while preserving the public `CurrencyService` API
- Switched `CBRProvider` to parse the publicly reachable Rambler mirror of the Central Bank of Russia rates table instead of calling `cbr.ru` directly in blocked regions

### Internal

- Kept `CurrencyService` behavior backward compatible with `v1.15.2`, including cache fallback and default offline rates

---

## [v1.15.2] - 2026-05-10

### Changed

- Clarified inline amount-edit semantics so `KZT` operations and transfers now edit the primary amount directly, while non-`KZT` flows keep editing the `KZT` equivalent

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Fixed SQLite bulk replace so top-level `tags` from backup/import survive restore even when they currently have no `record_tags`
- Fixed `KZT` transfer and inline-record editing so the stored primary amount stays consistent with what the editor shows
- Fixed `sqlite_sequence` maintenance for `distribution`, `assets`, `goals`, and JSON->SQLite migration flows by routing updates through a shared helper

### Tests

- Added regression coverage for `KZT` amount editing, orphan-tag restore, tag-sequence reset, migration reruns, and duplicate-free `sqlite_sequence` updates

### Docs

- Updated `README.md`, `README_EN.md`, and `CHANGELOG.md` for `v1.15.2`

No breaking changes.

---

## [v1.15.1] - 2026-05-09

### Added

- Added shell-level runtime helpers for background work, deferred startup, status refresh, and lazy tab lifecycle (`gui/runtime_coordinator.py`, `gui/startup_coordinator.py`, `gui/status_bar_coordinator.py`, `gui/tab_lifecycle.py`)
- Added application-level import/runtime helpers (`app/import_support.py`, `app/preferences_service.py`, `app/audit_runner.py`, `app/repository.py`) to formalize boundaries that were previously implicit
- Added small UX polish on top of `v1.15.0`, including `Ctrl+T` tag-mode switching in analytics, inline transfer editing, and reusable popup tooltip support

### Changed

- Split former orchestration hotspots into narrower modules: `app/use_cases_*`, `services/import_*_support.py`, and dedicated GUI coordinators/helpers
- Moved import transaction ownership out of the GUI layer into app/service support modules and decomposed `ImportService` into payload/replacement/execution/mandatory helpers
- Introduced the application-level `RecordRepository` contract and aligned use cases with it instead of depending on infrastructure-owned ports
- Tightened GUI/runtime typing boundaries so shell helpers now use protocol-shaped contracts and the codebase passes `pyright`
- Refined analytics/infographics presentation for large category sets and chart redraw behavior

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Fixed background GUI callbacks so `on_success(...)` failures no longer surface as raw Tk tracebacks
- Fixed chart refresh suspension so failed redraw/update steps do not leave chart updates permanently blocked
- Fixed legacy JSON auto-migration so failed persistence is surfaced explicitly instead of silently continuing with unsaved state
- Fixed import/create and backup/migration edge cases around runtime durability, rollback, and repository save behavior

### Tests

- Added regression coverage for architecture boundaries, GUI runtime coordinators, startup/status shell helpers, repository durability, and typed test helpers around the new app-level contracts

### Docs

- Reframed `README.md`, `README_EN.md`, and `docs/architecture.md` around the `v1.15.1` stabilization pass and the post-`v1.15.0` architectural cleanup

No breaking changes.

---

## [v1.15.0] - 2026-05-09

### Added

- Added first-class operation tags with dedicated domain/storage support (`tags`, `record_tags`), repository APIs, color metadata, usage counters, and JSON backup/migration coverage
- Added tag-aware UI in `Operations`: free-form tag entry, suggestions, validation, color picking, and tag sidecar display
- Added single-tag and multi-tag report filtering plus tag export surfaces in `XLSX` / `PDF`
- Added tag budgets and tag-based forecast/pace tracking in the budget subsystem
- Added tag analytics coverage mode with dedicated table + bar chart and explicit non-additive semantics
- Added `tag_integrity` checks to the audit engine

### Changed

- Extended import/export/backup pipelines so tags participate in `JSON`, `CSV`, `XLSX`, SQLite bulk replace, and JSON→SQLite migration flows
- Generalized budgets from category-only scope to `scope_type` / `scope_value` (`category` or `tag`)
- Localized budget forecast statuses through UI-facing localization keys instead of hardcoded service text
- Report exports now include a `By Tag` sheet in `XLSX` and `Group report on tag` in `PDF`

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Fixed import create-paths so imported records no longer lose tags after operation reset/recreate flows
- Fixed analytics tag coverage so each tag reflects the full amount of matching records instead of splitting one record across multiple tags
- Fixed several UI and typing edge cases around tag dropdowns, color pickers, analytics layout, and repository/storage type hints

### Tests

- Added/updated regression coverage for tag persistence, tag import/export, tag analytics, tag budgets, tag audit checks, and new export layouts

### Docs

- Updated `README.md`, `README_EN.md`, and `docs/architecture.md` for the tag system, tag budgets, tag analytics, tag export, and backup/migration changes

No breaking changes.

---

## [1.14.0] - 2026-05-04

### Added

- Added reusable UI shell helpers in `gui/ui_theme.py`, including card-section builders, spacing tokens, Treeview zebra helpers, and deeper palette application for shell widgets
- Added stronger theme propagation for Canvas, Treeview, and Combobox popdown widgets across the desktop shell

### Changed

- Redesigned the desktop interface shell with more consistent card-based layouts, refreshed spacing, and cleaner visual hierarchy across major tabs
- Refreshed `Operations`, `Debts`, `Budget`, `Reports`, `Analytics`, and `Settings` layouts to better fit the updated theme system
- Updated `gui/tkinter_gui.py` so shell initialization, DPI bootstrap wiring, and theme application live closer to the GUI layer
- Tightened dark/light theme styling for notebook tabs, headings, status bar controls, inline panels, and tables

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Improved desktop-shell consistency so tab content, auxiliary canvases, and list-heavy views follow the active palette more reliably
- Stabilized migration/runtime tests around the current SQLite migration paths and audit/runtime expectations

### Tests

- Updated regression coverage for redesigned shell behavior, runtime storage paths, audit expectations, and JSON→SQLite migration flows

### Docs

- Updated `README.md`, `README_EN.md`, and `docs/architecture.md` for `v1.14.0` and the redesigned desktop shell

No breaking changes.

---

## [1.13.0] - 2026-04-29

### Added

- Added global hotkey system with comprehensive keyboard shortcuts for all major tabs (`gui/hotkeys.py`)
- Added hotkey help dialog accessible via `F1` or `?` with detailed table of shortcuts
- Added support for tab switching via `Alt+1`…`Alt+8`
- Added shortcut guards that ignore keypresses when focus is inside input fields (`Entry`, `Combobox`, `Text`)
- Added focus‑aware blocking for destructive shortcuts (`Del`, `Ctrl+Del`, `Ctrl+W`) to prevent accidental data loss
- Added proper `Enter` key handling that allows normal text input in `Combobox` and `Text` widgets
- Added hotkey deactivation when the operations inline editor is open
- Added dedicated tests for hotkey registration and behavior (`tests/test_hotkeys.py`)

### Changed

- Updated `gui/tkinter_gui.py` to register hotkeys at startup and manage tab‑specific bindings
- Enhanced `gui/tabs/operations_tab.py`, `budget_tab.py`, `debts_tab.py`, `reports_tab.py`, `analytics_tab.py` to expose action methods for hotkey handlers
- Improved focus detection logic to avoid conflicts with inline editors and modal dialogs
- Updated Russian and English locale files with new hotkey‑related UI strings

### Tests

- Added regression coverage for hotkey registration, focus guards, tab‑specific shortcuts, and the help dialog
- Extended GUI tests to verify hotkeys do not interfere with text input

### Docs

- Updated `README.md` and `README_EN.md` with complete hotkey table and detailed behavior description
- Synchronized version references across `pyproject.toml`, `README.md`, `README_EN.md`, and `version.py`

No breaking changes.

---

## [1.12.0] - 2026-04-25

### Added

- Added persisted runtime `theme` / `language` preferences through SQLite schema metadata
- Added live light/dark theme support through `gui/ui_theme.py` with runtime palette switching
- Added `ImportCapabilities` in `app/finance_service.py` so import flows can detect supported bulk-replace/load operations through one explicit capability contract
- Added `gui/logging_utils.py` with shared structured UI error logging used by deferred startup and audit-related GUI flows
- Added warning surfaces for degraded grouped report export: `XLSX` exporters now create a `Warnings` sheet and `PDF` exporters embed a visible warning block when grouped sections cannot be built
- Added thread-safe SQLite connection wrappers in `storage/sqlite_storage.py` to coordinate concurrent reads, backups, and background GUI work

### Changed

- The application shell, status bar, dialogs, audit report views, and major tabs are now theme-aware at runtime
- Theme and language can now be switched through runtime UI preferences instead of only startup defaults
- `ImportService` is now section-aware for partial `JSON` payloads and uses `json_sections_present` when available, falling back to payload inspection only when older payloads omit section metadata
- `JSON` records-only imports now preserve unrelated runtime entities such as `debts`, `assets`, `goals`, `budgets`, and distribution data instead of treating missing sections as an implicit wipe
- Import normalization now preserves `related_debt_id` links more carefully: when the payload does not supply debt data, existing links are retained when possible; when it does, links are constrained to allowed debt IDs
- `CreateIncome` / `CreateExpense`, `FinanceService`, and `FinancialController` now propagate `related_debt_id` through create-path imports, including `CSV` / `XLSX`
- Bootstrap now distinguishes `BackupExportError`, runs `PRAGMA quick_check`, and applies more conservative export behavior for large SQLite databases stored under OneDrive-managed paths
- JSON repository save/load error handling is more explicit, with corruption quarantine and dedicated save/corruption error types

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Fixed import rollback/remap edge cases so `debt_payments.record_id` and `records.related_debt_id` survive normalization and repository-level record replacement more reliably
- Fixed runtime persistence so explicit `wallet.id` and `record.id` values are preserved when `SQLiteStorage` inserts imported entities
- Fixed grouped report export degradation so `XLSX` / `PDF` output still succeeds with a user-visible warning instead of silently dropping grouped content or failing hard
- Fixed GUI scheduling and tooltip geometry edge cases by tightening `after` job management and safer `TclError` handling around delayed UI work
- Fixed JSON repository failure modes on damaged or locked files by quarantining unreadable payloads and preserving unsaved data in `.error` snapshots

### Tests

- Added/updated regression coverage for runtime theme/language preferences, theme palettes, section-aware import behavior, debt-link preservation, repository corruption/save-failure handling, thread-safe SQLite backup/select flows, explicit-ID SQLite inserts, grouped-export warning paths, and GUI compatibility around ttk-based debt forms

### Docs

- Updated `README.md`, `README_EN.md`, and `docs/architecture.md` for `v1.12.0`, runtime theme/language preferences, import capability negotiation, partial-JSON semantics, repository durability, grouped-export warnings, and OneDrive-aware bootstrap behavior

No breaking changes.

---

## [1.11.0] - 2026-04-08

### Added

- Added external localization packs in `locales/ru.txt` and `locales/en.txt` with unified `tr(...)` lookups for shell/tabs/dialogs
- Added `gui/i18n.py` language loader with safe fallback behavior (`selected language -> ru -> default`)
- Added shared GUI theming/util modules: `gui/ui_theme.py`, `gui/ui_helpers.py`, `gui/ui_text.py`
- Added `.gitattributes` to normalize text/source line endings and reduce cross-platform CRLF/LF noise
- Added Windows DPI-awareness bootstrap in app startup to keep Tk + native file dialogs sharp on HiDPI displays

### Changed

- Refreshed Tkinter UI to a soft-blue minimal style: calmer contrast, unified controls, updated status bar, notebook/treeview/scrollbar/checkbutton states
- Reworked Settings inline panels to use consistent two-column layout with equal-width action rows (`Create/Edit/Add to records`)
- Improved Distribution tables so columns stretch to the right edge in both empty and populated states
- Improved dashboard/infographics chart layout behavior for compact window sizes and better axis/legend visibility
- Localized Distribution action buttons and messagebox flows to eliminate hardcoded UI strings
- Replaced raw enum values in Debts/Budget tables with localized labels for kind/status/pace values
- Added application icon hooks (`.ico` + `iconphoto` fallback) for the top-left window icon and future EXE packaging

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Fixed multiple mixed-language GUI tails by routing remaining tab/shell strings through i18n keys
- Fixed Dashboard tab render issues caused by geometry conflicts and tightened chart area allocation
- Fixed stale default hover colors from `clam` (brown accents) by enforcing blue palette mappings in ttk style maps
- Fixed fragile GUI test behavior in incomplete Tcl/Tk environments by introducing deterministic Tk availability guards in tests
- Hardened DPI bootstrap exception handling on unsupported/non-Windows environments so startup never fails because of DPI API calls

### Tests

- Added/updated localization coverage for language-pack parsing and fallback behavior
- Extended GUI regression checks for dashboard/debts/analytics flows under the refreshed UI layer
- GUI Tk tests now skip cleanly when Tcl/Tk runtime files are unavailable, preventing environment-only red builds

### Docs

- Updated `README.md` and `README_EN.md` for `v1.11.0`, external language packs, UI polish, and test-environment guardrails

No breaking changes.

---

## [1.10.1] - 2026-04-07

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Fixed import rollback for SQLite so failed restore flows no longer leave partially updated `assets`, `goals`, or other newer entities behind
- Extended non-SQLite import rollback so JSON/file-based repositories now restore `debts` and `debt_payments` too, instead of only records/transfers
- Fixed operation-id normalization after import so `debt_payments.record_id` links are preserved instead of being nulled during record reindexing
- Fixed bulk asset snapshot upsert so late validation failures no longer leave partial writes in the database
- Fixed non-strict JSON import so orphan `asset_snapshots` are skipped early instead of failing later during asset replacement
- Fixed non-strict JSON import so orphan `debt_payments` are skipped early and orphan `records.related_debt_id` links are cleared before bulk replace
- Fixed bulk JSON import so `assets` and `goals` are no longer applied twice after `replace_all_for_import(...)`
- Hardened import payload validation to reject duplicate `wallet.id`, multiple `system` wallets, and duplicate/invalid `distribution_snapshots` earlier in the pipeline
- Hardened backup creation so JSON backup files are written atomically via temp file + `fsync` + `os.replace`
- Hardened the currency-rate cache and JSON repository writes so temp files are flushed and synced before replace
- Hardened JSON -> SQLite migration validation so reruns now compare payload signatures for wallets, transfers, records, and mandatory templates instead of relying only on counts/balances

### Tests

- Added regression coverage for SQLite/file import rollback, debt-payment link preservation during normalization, atomic asset snapshot batch updates, orphan asset/debt snapshot handling in non-strict JSON import, duplicate wallet/system-wallet payload rejection, distribution snapshot validation, atomic backup/cache writes, JSON repository fsync behavior, and stronger JSON -> SQLite equivalence checks

No breaking changes.

---

## [1.10.0] - 2026-04-06

### Added

- Added strategic wealth-management domains: `assets`, `asset_snapshots`, and `goals`
- Added services, use cases, controller flows, and SQLite persistence for manual asset registry, snapshot history, and strategic goals
- Added a dedicated `Dashboard` tab with net worth trend, asset allocation, goals overview, quick actions, and bulk asset snapshot update
- Added Dashboard goal-management UI flows: create, complete, reopen, and delete
- Added Dashboard asset-management UI flows: create, edit, deactivate, and bulk snapshot save
- Full backup/import/JSON->SQLite migration now support `assets`, `asset_snapshots`, and `goals`
- Audit engine now includes integrity checks for assets, asset snapshots, and goals

### Changed

- Net worth now includes the latest active asset snapshots in addition to wallets, debts, and loans
- Goal progress is now derived dynamically from current asset aggregates through the asset service
- Dashboard forms now use inline validation and clearer warnings for asset currency changes and invalid goal timelines

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Fixed asset edit flow so `created_at` is handled correctly end-to-end in controller/use-case/service paths
- Fixed bulk asset snapshot UX issues around cramped layout and unclear validation feedback
- Hardened asset/goal UI validation for invalid dates, currencies, amounts, and edge-case form states

### Tests

- Added regression coverage for asset/goal domain models, asset service/controller flows, dashboard service/tab behavior, backup/import/migration, runtime SQLite storage, and the expanded audit engine

### Docs

- Updated `README.md` and `README_EN.md` for `v1.10.0`, the new `Dashboard` tab, strategic asset/goal flows, asset-aware net worth, and expanded audit coverage
- Compacted README structure and moved detailed technical mapping into `docs/architecture.md`

No breaking changes.

---

## [1.9.1] - 2026-04-03

### Changed

- `ImportService.import_file(...)` now allows bulk replace for `JSON` imports even under `ImportPolicy.CURRENT_RATE`, preserving debt-linked restore flows through the fast SQLite replace path
- `import_full_backup_from_json(...)` remains the primary low-level backup parser and now returns the structured `ImportedBackupData` object explicitly in tests/docs
- `import_backup(...)` remains available only as a deprecated compatibility wrapper over `import_full_backup_from_json(...)`

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- `SQLiteStorage.initialize_schema()` now pre-adds `records.related_debt_id` for pre-`1.9.0` databases before applying the full schema, preventing startup/migration failures when debt indexes are created
- Backup JSON debt-payment parsing now handles empty `record_id` values more cleanly during import validation

### Tests

- Added regression coverage for pre-`1.9.0` SQLite schema bootstrap compatibility, deprecated backup-wrapper behavior, structured backup import results, and `CURRENT_RATE` JSON bulk replace with debts/debt payments

### Docs

- Updated `README.md` and `README_EN.md` for `v1.9.1`, the legacy/deprecated backup helper split, `ImportedBackupData`, and pre-schema compatibility for `related_debt_id`
- Documented that PDF export dependencies are now optional: base install uses `requirements.txt`, while PDF support can be added via `requirements-pdf.txt` or `pip install .[pdf]`

No breaking changes.

---

## [1.9.0] - 2026-04-02

### Added

- Added the `Debts` tab with debt/loan creation, payment registration, write-off, close, delete, history, and progress visualization
- Added debt domain models, SQLite tables, repository/service/use-case/controller flows, and dedicated GUI/runtime test coverage
- Full backup/import/migration pipelines now support `debts` and `debt_payments`
- Audit engine now includes `debt_balance_integrity`
- XLSX/PDF report export now includes debt summary sections when debts overlap the report period

### Changed

- Net worth calculations now account for open debts and loans
- Reports monthly summary now correctly extends from `Period` start to the current month when `Period end` is empty
- Debt report export is wallet-aware for wallet-filtered reports
- Legacy backup JSON import helpers remain available, but `ImportService.import_file(...)` is now the documented primary app-level import path
- Debt deletion in the GUI now explicitly warns that linked cashflow records and wallet balances are preserved

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Fixed several debt-flow data integrity issues around ID renormalization and linked record deletion
- Fixed GUI full-backup export so user-triggered backups include `debts` and `debt_payments`
- Fixed startup JSON/technical backup sync to account for SQLite WAL/SHM activity and avoid stale empty exports
- Fixed Settings tab initialization crash caused by invalid `Treeview` anchor configuration
- Fixed debt progress bar rendering for small or evenly split paid/write-off states

### Tests

- Added/updated regression coverage for debt domain, debt service, debt controller, debts tab, report controller, backup/import/export, audit, and runtime storage paths

### Docs

- Updated `README.md` and `README_EN.md` for the `Debts` tab, debt-aware reports/net worth, backup/import semantics, and import API roles
- Clarified import API roles: `ImportService.import_file(...)` is the primary app-level import path, while `gui.importers` / `import_full_backup_from_json(...)` remain legacy-compatible helpers

No breaking changes.

---

## [1.8.2] - 2026-03-29

### Added

- JSON full backup now includes `budgets` alongside records, mandatory expenses, distribution structure, and frozen snapshots
- `FinanceService` / `BudgetService` / `FinancialController` now expose `replace_budgets(...)` for full-backup restore flows

### Changed

- Full-backup import and JSON -> SQLite migration now restore budgets in addition to distribution data
- Startup maintenance was split from repository bootstrap so the GUI can defer heavy post-startup work until after the main window appears
- `FinancialApp` now builds tabs lazily and runs deferred startup sync after the first UI paint, reducing startup blocking
- Operations and Settings refresh paths now also trigger full cross-tab refresh where needed
- Analytics Dashboard net worth now respects the selected period end date (`To`) instead of always using the current balance
- `backup.py` loads budget/distribution services lazily to reduce import-time coupling

### Tests

- Added coverage for budget export/import in full backup, budget restore in JSON -> SQLite migration, runtime JSON restore, and deferred startup maintenance paths

### Docs

- Updated `README.md` and `README_EN.md` for budgets in full backup, deferred startup maintenance, Analytics Dashboard date semantics, and the expanded import/export API

No breaking changes.

---

## [1.8.1] - 2026-03-24

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Restored legacy transfer-row parsing in `services/import_parser.py` for `ImportPolicy.LEGACY`
- Restored export of orphan/unlinked transfer aggregates in tabular CSV/XLSX data export
- Preserved source record order during post-import ID normalization while keeping deterministic transfer ID remapping
- GUI full-backup export now writes correct snapshot metadata with `meta.storage="sqlite"`

### Changed

- Full-backup import and JSON -> SQLite migration now reject malformed `distribution_items` / `distribution_subitems` instead of silently skipping broken structure payloads
- Tooltip positioning logic was extracted and hardened for multi-monitor layouts with negative window origins
- Backup/export/import docs were updated to reflect distribution structure restore, strict backup validation, and GUI backup metadata

### Tests

- Added regression coverage for legacy transfer parsing, orphan transfer export, tooltip geometry, strict distribution-structure validation, GUI backup metadata, and deterministic import ID normalization

No breaking changes.

---

## [1.8.0] - 2026-03-24

### Added

- Added the Distribution System with persisted `distribution_items` and `distribution_subitems`
- Added `domain/distribution.py` models and `services/distribution_service.py` for CRUD, validation, and monthly cashflow allocation
- Added a new `Distribution` tab between `Budget` and `Settings` for structure editing and period-based distribution review
- Added frozen `distribution_snapshots` with `auto_fixed` support for fixed month rows in JSON backup/import
- Added `tests/test_distribution_service.py` and schema/runtime coverage for the new tables and snapshot flows

### Changed

- Main notebook order is now `Infographics | Operations | Reports | Analytics | Budget | Distribution | Settings`
- Distribution calculations reuse existing minor-unit SQL helpers so the new major feature stays compatible with `v1.7.2`-`v1.7.4` money precision fixes
- Startup now auto-freezes closed distribution months before export, while background JSON export skips repeated auto-freeze
- Full JSON backup export now writes atomically via temp file + replace and can restore distribution snapshots on import

### Tests

- Added service-level coverage for distribution CRUD, validation, monthly net-income calculation, history ranges, snapshot restore, and auto-fixed month protection

### Docs

- Updated `README.md` and `README_EN.md` for the Distribution tab, snapshot-aware backup/import, and atomic JSON export behavior

No breaking changes.

---

## [1.7.4] - 2026-03-23

### Added

- Added shared GUI support modules for import flow, Operations refresh logic, and Settings audit dialogs
- Added grouped report export for summary-by-category view in `CSV`, `XLSX`, and `PDF`
- Added `services/currency_support.py` to normalize wallet balances and timeline initial balances to KZT

### Changed

- Reports summary now shows wallet-specific balances when a wallet filter is selected
- `BalanceService`, `TimelineService`, `GenerateReport`, `CalculateWalletBalance`, and `SoftDeleteWallet` now support multi-currency wallet initial balances via `CurrencyService`
- Budget tab now exposes `Include mandatory` directly in the table and refreshes after related operations/settings changes
- SQLite repository now resolves records and mandatory expenses directly by row/id and supports indexed transfer lookup
- JSON backup pruning now honors `keep_last=0` by skipping backup creation and removing matching retained files
- Batch budget result calculation now uses a single SQL aggregation query for current spend
- `PDF`/`XLSX` grouped category sections are skipped when they would only duplicate a single-category filtered report

### Tests

- Added coverage for multi-currency wallet initial balances in balance, timeline, report, and wallet use cases
- Added coverage for batch budget calculations, mandatory-expense budget inclusion, grouped export behavior, and backup pruning with `keep_last=0`

### Docs

- Updated `README.md` and `README_EN.md` for grouped report export, budget refresh behavior, multi-currency balance analytics, and the new helper modules

No breaking changes.

---

## [1.7.3] - 2026-03-23

### Added

- Excel exports now apply readability styling: colored headers, highlighted totals, `freeze_panes`, `auto_filter`, auto-width columns, and numeric amount cells
- Analytics Dashboard now includes an `ⓘ` tooltip explaining the displayed metrics

### Changed

- `Analytics` replaces annualized expenses with `Year expense` in the Dashboard
- `Cost per day/hour/minute` is now derived from year-to-date expenses instead of annualized burn rate
- `FinancialController` adds `get_year_expense(...)` and removes `get_average_annual_expenses(...)`
- Wallets refresh after editing a selected record in `gui/tabs/operations_tab.py`

### Tests

- Updated `tests/test_analytics_tab.py` for year-to-date expense and time-cost calculations
- Extended `tests/test_excel.py` to cover styled XLSX exports and numeric cell values

### Docs

- Updated `README.md` and `README_EN.md` to document the Analytics metric changes and improved XLSX export formatting

No breaking changes.

---

## [1.7.2] - 2026-03-22

### Added

- Expanded support for date validation in `validation.py` (dates are now rejected if they are earlier than UNIX time)
- After deleting an entry, wallets are updated

### Changed

- `gui/tabs/settings_tab.py` restores the `Refresh` button in the wallet frame

### Tests

- 2 scenarios in `tests/test_validation.py` covering date validation before UNIX time

### Docs

- Updated `README.md` and `README_EN.md` to describe the new date validation rules

---

## [1.7.1] - 2026-03-21

### Added

- Global status bar at the bottom of the main window with an `Online` toggle and runtime currency status
- `CurrencyService.set_online(bool)`, `CurrencyService.is_online`, `CurrencyService.last_fetched_at`, and `CurrencyService.refresh_rates()`
- `FinancialController` online-mode helpers with persistent `schema_meta["online_mode"]`
- `tests/test_online_mode.py` covering runtime online/offline switching scenarios

### Changed

- Saved online mode is restored on application startup without requiring a restart
- Currency status text refreshes periodically so the last update timestamp stays current
- Online-mode switching no longer blocks the GUI while exchange rates are being fetched in the background

### Docs

- Updated `README.md` and `README_EN.md` to describe the new status bar and online toggle

No breaking changes.

---

## [1.7.0] - 2026-03-21

### Added

- Budget System with persistent `budgets` table, overlap-safe date ranges, `limit_base_minor`, and `include_mandatory`
- `domain/budget.py` with `Budget`, `BudgetResult`, `BudgetStatus`, `PaceStatus`, and pace computation helpers
- `services/budget_service.py` for budget CRUD, spend aggregation, overlap checks, and category suggestions
- New Budget tab between Analytics and Settings with creation form, Treeview summary, and pace-aware progress canvas
- Budget use cases and controller delegation methods for create/list/delete/update/result flows
- Distinct income / expense / mandatory-expense category helpers in `services/metrics_service.py`
- `tests/test_budget_service.py` plus schema contract coverage for the new table/indexes

### Changed

- `gui/tabs/operations_tab.py` category inputs now use editable `ttk.Combobox` widgets with suggestions that switch by operation type
- Inline category editing in `Operations` now uses category-specific `Combobox` suggestions for income / expense / mandatory records
- `gui/tabs/settings_tab.py` restores the `Refresh` button in the mandatory expenses action bar
- `Add to Records` now validates empty selection early and shows a clearer error dialog instead of proceeding without a selected template
- SQLite schema initialization now creates the `budgets` table automatically for existing and new databases

### Tests

- 19 scenarios in `tests/test_budget_service.py` covering CRUD, overlap detection, pace states, include_mandatory flag, transfer exclusion, category queries, and precision with minor units.

### Docs

- Updated `README.md` and `README_EN.md` to document the budget system and its features

No breaking changes.

---

## [1.6.0] - 2026-03-19

### Added

- Precise money helpers in `utils/money.py` for quantization, minor units, and canonical FX-rate formatting
- SQL helper expressions in `services/sqlite_money_sql.py` for minor-unit based sums and signed money calculations
- Precision columns in SQLite schema: `*_minor` for money and `rate_at_operation_text` for exchange rates

### Changed

- SQLite storage/repository now persist and read money values through dual representation: `REAL` + exact minor units
- Existing SQLite databases are auto-migrated/backfilled with precision columns on startup
- Migration, import, backup, and analytics flows now use quantized money/rate helpers instead of raw float arithmetic
- Balance, metrics, and timeline analytics now aggregate through minor-unit SQL expressions to reduce rounding drift

### Tests

- Extended `tests/test_migrate_json_to_sqlite.py` to verify `*_minor` and `rate_at_operation_text` migration payload
- Added Excel import coverage for quantized `existing_initial_balance` in `tests/test_excel.py`

### Docs

- Updated `README.md` and `README_EN.md` to document the precision model and new helper modules

No breaking changes.

---

## [1.5.1] - 2026-03-18

### Added

- Reports UI refactor: a dedicated `ReportsController` + `services/report_service.py` DTO helpers
- Tooltips and shared record kind colors for Treeviews (`gui/tooltip.py`, `gui/record_colors.py`)
- Lazy SQLite → JSON export on startup (skips when `data.json` is up-to-date; may run in background for large DB)

### Changed

- Reports tab now supports grouped drill-down via double-click and a `Back` button
- Summary totals can be switched between fixed-rate and current-rate mode (`Totals mode`)
- Operations list migrated from Listbox to Treeview with sortable columns and kind-based coloring
- Remove `prettytable` dependency and deprecated Report table helpers (`as_table`, `monthly_income_expense_table`)

### Tests

- Add/extend export contract coverage for CSV/XLSX reports and mandatory templates (`tests/test_csv.py`, `tests/test_excel.py`)
- Add bootstrap/backup coverage for SQLite → JSON export and backup pruning (`tests/test_bootstrap_backup.py`)

### Docs

- Update `README.md` and `README_EN.md` to match the new Reports/Operations UI and lazy export behavior

No breaking changes.

---

## [1.5.0] - 2026-03-15

### Added

- `Analytics` tab in the main Notebook (between Reports and Settings)
- Dashboard section: net worth (KZT), savings rate (%), burn rate (KZT/day)
- Net worth timeline chart (line chart on `tk.Canvas`, monthly granularity)
- Category Breakdown: spending and income Treeviews + expenses pie chart on `tk.Canvas`
- Monthly Report: Treeview with income, expenses, cashflow, savings rate per month
- Period filter (`From` / `To`, `YYYY-MM-DD`) with `Refresh` button
- Positive/negative cashflow rows colored green/red in Monthly Report

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Wallet lists/menus now refresh after operations that change wallets/data (GUI)

### Tests

- Added `tests/test_analytics_tab.py` with 8 headless scenarios (service-level)

### Docs

- Updated `README.md` and `README_EN.md` to document the Analytics tab

No breaking changes.

---

## [1.4.3] - 2026-03-15

- `MetricsService` in `services/metrics_service.py` — read-only financial metrics service (live SQL aggregates; no intermediate storage)
- `CategorySpend` and `MonthlySummary` frozen dataclasses as result types
- Metrics methods:
  `get_savings_rate`, `get_burn_rate`, `get_spending_by_category`, `get_income_by_category`,
  `get_top_expense_categories`, `get_monthly_summary`
- `RunMetrics` use case in `app/use_cases.py`
- Metrics delegation methods in `FinancialController`:
  `get_savings_rate`, `get_burn_rate`, `get_spending_by_category`, `get_income_by_category`,
  `get_top_expense_categories`, `get_monthly_summary`

### Tests

- Added `tests/test_metrics_service.py` with scenarios covering empty DB, transfer exclusion,
  limits, division-by-zero safety, and read-only guarantee.

### Docs

- Updated `README.md` and `README_EN.md` to mention Metrics Engine and the enhanced startup notification.

No breaking changes.

---

## [1.4.2] - 2026-03-14

### Added

- Mandatory auto‑pay now displays a detailed informational GUI message on startup when payments are applied.
- The message includes a list of created mandatory expenses with category, amount (KZT) and date for improved transparency.

### Changed

- `ApplyMandatoryAutoPayments` use case now returns a list of created `MandatoryExpenseRecord` objects instead of a simple count.
- `FinancialController.apply_mandatory_auto_payments()` adapted to return the list.
- GUI startup logic in `tkinter_gui.py` builds a user‑friendly summary from the returned records.

### Tests

- Existing auto‑pay scenarios in `tests/test_mandatory_ux.py` updated.
- All modified modules (`use_cases.py`, `controllers.py`, `tkinter_gui.py`) compile without syntax errors.
- No regression introduced; test suite passes.

### Docs

- Updated `README.md` and `README_EN.md` to mention the enhanced startup notification.

No breaking changes.

---

## [1.4.1] - 2026-03-14

### Added

- Mandatory auto-pay now supports all periods: `daily`, `weekly`, `monthly`, `yearly` (anchored by template `date`)
- Mandatory templates: wallet dropdown on create, plus inline editing of `wallet` and `period` after creation
- Operations tab inline edit: update `date` and `wallet` in addition to `amount_base`, `category`, and optional `description`

### Changed

- Transfers are protected from inline edits when the selected record has category `"Transfer"` (in addition to `transfer_id` linkage)

### Tests

- Extended `tests/test_mandatory_ux.py` with auto-pay scenarios for all periods
- Added record inline edit coverage for wallet/date updates

### Docs

- Updated `README.md` and `README_EN.md`

No breaking changes.

---

## [1.4.0] - 2026-03-13

### Added

- Timeline Engine: read-only analytical service for historical net worth and cashflow
- `TimelineService` in `services/timeline_service.py` with 3 methods:
  `get_net_worth_timeline` — net worth per month via SQL window function
  `get_monthly_cashflow` — income/expenses/cashflow per month with optional date range
  `get_cumulative_income_expense` — running totals for income and expenses
- `MonthlyNetWorth`, `MonthlyCashflow`, `MonthlyCumulative` frozen dataclasses as result types
- `RunTimeline` use case in `app/use_cases.py`
- Timeline delegation methods in `FinancialController`:
  `get_net_worth_timeline`, `get_monthly_cashflow`, `get_cumulative_income_expense`

### Changed

- "Transfer" category excluded from charts (expenses by category, daily/monthly cashflow)

### Removed

- Remove obsolete log messages about the selected repository

### Tests

- Added `tests/test_timeline_service.py` with 12 scenarios covering empty DB behavior,
  initial balance baseline, transfer neutrality for net worth, transfer exclusion in cashflow,
  date filters, and read-only guarantee
- Extended `tests/test_charting.py` with scenarios for covering aggregated data with the excluded "Transfer" category

### Docs

- Updated `README.md` and `README_EN.md` with Timeline Engine description

No breaking changes.

---

## [1.3.3] - 2026-03-11

### Added

- `date` field (optional, YYYY-MM-DD) and `auto_pay` flag in mandatory expense templates
- Inline editing of `amount_base` and `date` templates directly in the settings list
- `Description` field in the `Add operation` form (Operations tab)
- `Description` field in the `Transfer` form (Operations tab)
- `date` support for `mandatory_expenses` in CSV/XLSX import-export and JSON backup/export flows
- Coloring of text in the list of operations by type income/expense/mandatory/transfer

### Changed

- The `Edit Amount KZT` button has been renamed to `Edit` (Operations tab)
- `auto_pay` is calculated automatically from `date`: non-empty date → `auto_pay=True`
- The form for adding a mandatory expense has been expanded with the `Date (optional)` field
- `data.json` startup export now keeps `mandatory_expenses.date` instead of dropping it
- Startup JSON backups are now pruned via `JSON_BACKUP_KEEP_LAST`

### Removed

- `mandatory_expense_no_date` check removed from Data Audit Engine (date field is now valid)

### Tests

- Added `tests/test_mandatory_ux.py` covering template dates, inline edits, and auto-pay behavior
- Added `tests/test_schema_contracts.py` to enforce schema/domain period constraints
- Updated `tests/test_audit_engine.py`: removed outdated assertions, check count = 10
- Added round-trip coverage for `mandatory_expenses.date` in CSV/XLSX, backup JSON, startup export, and JSON -> SQLite migration

### Docs

- Updated `README.md` and `README_EN.md`

No breaking changes.

---

## [1.3.2] - 2026-03-09

### Added

- Balance Engine: read-only analytical service for derived financial state
- `BalanceService` in `services/balance_service.py` with 6 methods:
  `get_wallet_balance`, `get_wallet_balances`, `get_total_balance`,
  `get_cashflow`, `get_income`, `get_expenses`
- `WalletBalance` and `CashflowResult` frozen dataclasses as result types
- Balance delegation methods in `FinancialController`:
  `get_wallet_balance`, `get_wallet_balances`, `get_total_balance`,
  `get_cashflow`, `get_income`, `get_expenses`
- Index `idx_records_wallet_date` on `records(wallet_id, date)` in `db/schema.sql`

### Tests

- Add `tests/test_balance_service.py` with 13 scenarios covering wallet balance,
  historical balance, transfer neutrality, cashflow, and read-only guarantee

### Docs

- Update `README.md` and `README_EN.md` with Balance Engine description

No breaking changes.

---

## [1.3.1] - 2026-03-09

### Changed

- Removed pure schema-level duplicate checks from the Data Audit Engine
- Narrowed audit scope from 9 checks to 8 business-level checks
- Kept the audit strictly read-only

### Added

- Transfer amount alignment check between `transfers` rows and linked `expense` / `income` records
- Amount positivity check for records, transfers, and mandatory expense templates

### Tests

- Updated `tests/test_audit_engine.py`
- Audit coverage now includes 16 scenarios
- Kept commission exclusion logic and read-only guarantee coverage

### Docs

- Updated `README.md` and `README_EN.md` to reflect the refined audit scope
- Updated `CHANGELOG.md` for `v1.3.1`

No breaking changes.

---

## [1.3.0] - 2026-03-09

### Added

- Data Audit Engine: on-demand, read-only diagnostic of the SQLite database
- `AuditReport`, `AuditFinding`, `AuditSeverity` dataclasses in `domain/audit.py`
- `AuditService` in `services/audit_service.py` with 9 integrity and consistency checks:
  transfer pair integrity, orphan records, amount consistency, rate positivity,
  date validity, wallet references, currency codes, record types,
  mandatory expense date absence
- `RunAudit` use case in `app/use_cases.py`
- `run_audit()` method in `FinancialController`
- `Finance Audit` block in `Settings` tab with `Run Audit` button
- Modal audit report dialog with color-coded Errors, Warnings, and Passed sections

### Tests

- Add `tests/test_audit_engine.py` with 17 scenarios covering all checks,
  commission exclusion logic, and read-only guarantee

### Docs

- Update `README.md` and `README_EN.md` with Data Audit Engine description
  under the Settings tab section

No breaking changes.

---

## [1.2.3] - 2026-03-08

### Added

- Import Dry-run Mode: full parse and validation cycle without writing to SQLite
- `ImportResult` dataclass (`domain/import_result.py`) with fields `imported`, `skipped`, `errors`, `dry_run`; replaces bare tuple returns from `ImportService`
- Import preview dialog in `Operations` tab: displays record count, skipped rows,
  and errors before the user confirms the operation
- `dry_run: bool = False` parameter in `ImportService.import_file(...)` and `FinanceService` protocol

### Changed

- `ImportService.import_file(...)` now returns `ImportResult` instead of a plain tuple
- `Operations` tab import now executes a two-step flow: dry-run preview, user confirmation, then real import
- All callers of `import_file` updated to use `ImportResult` field access

### Tests

- Add dry-run coverage to import service and SQLite import pipeline tests
- Update import controller and runtime storage tests to use `ImportResult` field access

### Docs

- Update `README.md` and `README_EN.md` with dry-run mode description under the import section

No breaking changes.

---

## [1.2.2] - 2026-03-07

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Enforce strict integer validation for `wallet_id` and `transfer_id` across JSON/CSV/XLSX import paths
- Stop silent coercion of malformed IDs in import, repository loading, and legacy JSON migration flows
- Fix SQLite schema path resolution during bootstrap
- Remove direct internal storage access from bootstrap, backup, and migration code
- Preserve report metadata in `grouped_by_category()` subreports while keeping zero initial balance

### Refactor

- Add public admin/query APIs for SQLite storage and repository bootstrap operations
- Extract shared helpers from `use_cases.py` and `controllers.py` to reduce responsibility overlap
- Refactor `migrate_json_to_sqlite.py` to use public storage APIs and explicit transactions
- Extract shared CSV/XLSX tabular export helpers
- Remove redundant `sys.path` bootstrapping from entry and GUI modules

### Changed

- Strengthen SQLite constraints for currency codes and date-shaped fields
- Make snapshot metadata use `version.py` and caller-provided storage mode
- Treat `MandatoryExpenseRecord.type` consistently as `mandatory_expense`
- Align CSV/XLSX export labeling and row-building through shared helpers

### Tests

- Stabilize pytest temp-path handling for the current Windows/OneDrive workspace
- Add regression coverage for strict import ID contracts and malformed payload handling
- Add coverage for bootstrap/runtime SQLite integrity flows
- Add regression coverage for grouped report metadata preservation
- Add contract coverage for snapshot metadata and mandatory record type

### Docs

- Update `README.md` and `README_EN.md` for import validation, launch mode, report grouping, and snapshot metadata

No breaking changes.

---

## [1.2.1] - 2026-03-07

### Refactor

- Finalize SQLite as the only runtime storage backend
- Remove `USE_SQLITE` feature flag and runtime branching
- Simplify bootstrap to always initialize and validate `finance.db`
- Remove JSON runtime bootstrap and startup export flow
- Keep JSON only for import, export, backup, and migration workflows

### Changed

- Repositories now use SQLite runtime storage by default
- Import pipeline now commits application data through SQLite transactions only
- Transfer-linked records now cascade on SQLite transfer deletion

### Tests

- Add SQLite runtime coverage for bootstrap initialization
- Add integration coverage for JSON/CSV/XLSX import into SQLite
- Add rollback regression coverage to ensure failed imports do not mutate the database
- Add cascade-delete verification for transfers and linked records

### Docs

- Update `README.md` and `README_EN.md` to describe SQLite as primary runtime storage
- Add release draft for tag `Finalize SQLite storage backend`

This release removes the legacy dual-backend runtime model.

---

## [1.2.0] - 2026-03-05

### Added

- Immutable snapshot backup format
- SHA256 integrity validation
- Readonly import protection
- Force override mode

### Security

- Prevent import of modified backups
- Guarantee transactional rollback on integrity failure

### Docs

- Update `README.md` and `README_EN.md` with new backup format details
- Document the force override mode and integrity validation process

---

## [1.1.3] - 2026-03-04

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Reject duplicate `initial_balance` rows during import (transaction aborts)
- Enforce strict positive integer `wallet_id` parsing for import rows
- Normalize imported `mandatory_expenses` template IDs to `1..N` in bulk replace path
- Reject non-finite numeric payloads (`NaN`, `inf`) in import amounts and IDs
- Remove `date` from `mandatory_expenses` schema/export payloads (CSV/XLSX/backup)
- Align JSON/SQLite repositories and migration flow to persist mandatory templates without `date`
- Restore compatibility wrappers `report_from_csv` / `report_from_xlsx` for report adapters

### Tests

- Add regression coverage for duplicate `initial_balance` handling
- Add contract test for strict `wallet_id` validation (no fractional values)
- Add coverage for mandatory template ID normalization in bulk import
- Add regression tests for overflow/non-finite numeric values in import rows

### Docs

- Update `README.md` and `README_EN.md` with new import validation rules
- Document that `mandatory_expenses` templates no longer store/export `date`

No breaking changes.

---

## [1.1.2] - 2026-03-04

### Performance

- Implement bulk import replace flow via `replace_all_for_import`
- Build records/transfers in memory and persist once for faster JSON imports
- Decouple SQLite startup cost when `USE_SQLITE=False`
- Lazy-load SQLite modules in bootstrap
- Optimize Windows file lock retry logic (`WinError 5/32`)

### Refactor

- Remove `report_from_csv` wrapper
- Simplify import pipeline integration

No breaking changes.

---

## [1.1.1] - 2026-03-02

### Removed

- Remove deprecated web frontend directory

---

## [1.1.0] - 2026-03-02

### Fixed

- Kotlin UI: at start the operations page no longer says for a moment that there are no wallets while they are still being read. The name you gave a distribution group is shown as it is, not translated when it looks like a word of the program.
- Harden SQLite bootstrap integrity checks
- Restore deterministic ID normalization
- Fix transfer append ordering issues

### Stability

- Strengthen SQLite data consistency guarantees

---

## [1.0.1] - 2026-03-01

### Refactor

- Overhaul SQLite import pipeline with service architecture
- Add safety guardrails for migration consistency

---

## [1.0.0] - 2026-03-01

### Added

- SQLite as primary storage
- Storage abstraction layer
- Robust bootstrap process
- JSON-to-SQLite migration support

### Changed

- Application storage backend migrated from JSON to SQLite

This marks the beginning of the SQL era.

---

## [0.6.0] - 2026-02-28

### Added

- Storage abstraction layer
- JSON-to-SQLite migration foundation

### Stability

- Final stable JSON-based release

This is the last stable release before SQLite migration.

---

## [0.5.0] - 2026-02-19

### Added

- Wallet transfers with commissions
- Net worth calculation
- Wallet domain model

---

## [0.2.0] - 2026-01-20

### Changed

- Replace CLI with multi-window Tkinter GUI

---

## [0.1.0] - 2026-01-20

### Added

- Initial CLI-based financial accounting prototype
- Layered backend structure (domain, application, infrastructure)
