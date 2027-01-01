# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.8.0] - 2027-01-01

### Added
- **The tracked contract on the tablet and in the Cockpit window** — A new page "Contract" shows the title, contract giver, current objective, completed objectives and time left. It opens only from its tab. Thanks to @MagnanGG. (#36, #37)
- **The app says when a new version is available** — A notice below the version number opens the page of the new version. Nothing is downloaded, and Settings → App has a switch to turn the check off. Thanks to @MagnanGG. (#38, #39)
- **The notice follows the AUR package** — If the app was installed from the AUR, it compares the package version with the AUR instead of GitHub. Pure package updates such as `0.7.1-2` are reported too, and a new release only once its package is there.

### Security
- **`zbus` updated to 5.19.3** — Fixes a deadlock that could stop a D-Bus service from answering (RUSTSEC-2026-0752).

### Build
- **`npm run screenshots` takes all pictures of the website and handbook** — It opens the app's pages with invented sample data and the deck with the demo's data in a headless Chromium. Nothing has to be started or clicked, and no private path gets into a picture. It replaces the button "Capture Website Assets" of the development build, which took pictures of the real machine.
- **505 backend tests passing**, `cargo clippy --tests --all-targets -- -D warnings` clean.

## [0.7.1] - 2026-12-31

Thanks to @MagnanGG for all changes with a number in this release.

### Added
- **The app asks before closing while the game runs** — Closing the window also ends the RSI Launcher and Star Citizen if they were started from the app. It now asks first. (#27)

### Changed
- **Sizes, numbers and dates follow the app language** — German and French use a decimal comma, and French shows Ko/Mo/Go. (#35)
- **Clearer French wording** — Small corrections after a second full review. (#34)

### Fixed
- **Settings survive a full disk** — If the disk was full or the app was killed while `config.json` was being written, all launch profiles and settings were lost and the first setup appeared again. The old file now stays in place until the new one is complete. (#23)
- **Running the setup again keeps your launch profiles** — If the game folder was missing at the start, for example because its drive was not mounted, finishing the setup replaced all profiles and settings with defaults. (#25)
- **Launch no longer ends a game that was started another way** — If Star Citizen is already running, for example from a desktop shortcut, Launch now says so instead of killing it. "Quit game" and closing the app can also no longer hit another program that got the same process number. (#26)
- **Backups report files that could not be copied** — Creating or updating a backup claimed success even when files were missing. An incomplete new backup is now removed, and an import stops before changing anything if its safety backup fails. (#29)
- **The buttons in the Language tab respond again** — Install, Update and Remove did nothing once the dates of the translations had loaded. (#22)
- **The translation update at launch works** — It failed every time and then said that everything was up to date. (#28)
- **Updating a translation no longer adds `g_language` lines to `USER.cfg`** — Duplicates from earlier updates are removed with the next one. (#24)
- **A lowercase `user.cfg` is recognised** — The app showed no settings and created a second `USER.cfg` next to it. (#30)
- **DXVK is only installed when it is safe** — The installation now stops while the launcher or the game runs, and an archive without the expected files no longer counts as installed. (#32)
- **Deleting a game version warns about linked versions** — If other versions use its `Data.p4k` through a link, the confirmation names them. (#31)
- **Remaining English texts are translated** — The install path check, backup contents, the Compare tab and labels for screen readers were always in English. (#35)
- **The app asks before closing while a `Data.p4k` is being copied** — The question existed, but the app closed at once and ended the copy.
- **Community figures no longer overlap their labels on the Play page.** (#33)

### Build
- **494 backend tests passing**, `cargo clippy --tests --all-targets -- -D warnings` clean.

## [0.7.0] - 2026-12-30

### Added
- **French translation** — The app and the tablet page are now available in French, and "Auto (System)" picks it on a French system. Thanks to @MagnanGG. (#20)
- **Turn off game telemetry and reset its setup with one button** — Settings → Cockpit has a new button "Turn off and reset…". It turns Tablet & Cockpit off for every launch profile, removes all paired devices and removes the passphrase from Penguin Citizen and the game settings of every channel. If a drive with game settings is not mounted, it says so instead of leaving the passphrase there unnoticed. Thanks to @MagnanGG. (#14, #15)
- **Get the game back after an interrupted repair** — If a repair by version 0.6.1 or older left the game in the backup, the app says so, and Help & diagnostics offers to get it back. A newer game folder in its place is kept next to the installation, and the app says where. (#18)

### Changed
- **Restoring a backup or applying a saved profile keeps your current telemetry settings** — An older backup could turn game telemetry back on and bring back an old passphrase. The telemetry values also no longer make a saved profile look modified.
- **Repair, Reset and Install wait for their turn** — They no longer run at the same time. Reset does not start while the launcher or the game is running, even after an app restart. Repair does not start while the game is running, and stops a launcher that hangs by itself.

### Fixed
- **Reset and repair no longer touch other files in the installation folder** — If the chosen folder held other files, e.g. `~/Games`, Reset Application deleted them too. Now it only deletes what the app, Wine and the graphics drivers created there, and the confirmation shows the folder and names what is kept. Runners from other launchers in a shared `runners` folder are kept as well; so are runners downloaded with versions before 0.5.14, because they carry no marker yet. Repair leaves all these files in place. Setup suggests a subfolder when the chosen folder already holds other files. Thanks to @MagnanGG. (#19, #21)
- **Warning about other programs in the same Wine environment** — They are part of the Wine environment and are deleted with it. Reset and deleting an old copy now name them first, and setup suggests another folder. (#19)
- **A repair no longer strands the game in a backup** — Repair moved the whole installation, game included, to a backup and only brought the game back after the reinstall. If the reinstall could not finish or the app was closed, the game stayed there and Help offered to delete it. Now the game goes straight back to its place, so setup can be interrupted and continued. Repair first checks that setup can finish, and it also works for adopted installations. Deleting a backup that still holds the game needs its own confirmation. (#18)
- **Setup after a repair asks for a runner again** — The old runner stayed selected although it was gone, and the installation failed.
- **Cancelling the Data.p4k copy dialog no longer deletes game data** — Closing the dialog before the copy started deleted the `Data.p4k` of the target version. Now nothing is touched until you click Start. A copy goes to a temporary file first and replaces the old `Data.p4k` only when it is complete, so a cancelled or failed copy leaves the old file in place. Replacing a file therefore needs room for both. Cancel now really stops a running copy; before, it went on in the background. If the app is killed during a copy, the unfinished `Data.p4k.copying` is removed at the next start. (#16)
- **Sharing a linked Data.p4k back to its source no longer deletes the only real copy** — If PTU's `Data.p4k` was a symlink to LIVE, sharing it from PTU to LIVE deleted the real file. Symlink, Copy and Move now refuse this and change nothing. (#17)
- **Setup accepts an existing installation with less than 100 GB free** — The setup wizard rejected a folder with less than 100 GB of free space even when Star Citizen was already installed there, for example with LUG Helper, and the system check would have blocked the next step as well. Both now show a warning instead. A new installation still needs 100 GB. (#11)
- **Loading a profile says when files are missing** — It reported success even if `attributes.xml` could not be restored. The profile is then not marked as active, so an update cannot overwrite it with a mix.
- **The pairing form fits its card in Firefox** — The inputs and the button stuck out of the card and ran off narrow screens. Thanks to @MagnanGG. (#12, #13)
- **Confirmation dialogs keep their line breaks** — Messages with several paragraphs were shown as one block.

### Security
- Updated `zbus` and `zvariant` for RUSTSEC-2026-0724, RUSTSEC-2026-0740 and RUSTSEC-2026-0741.

### Build
- **481 backend tests passing**, `cargo clippy --tests --all-targets -- -D warnings` clean.

## [0.6.1] - 2026-12-21

### Fixed
- **The app icon shows up with icon themes such as Papirus** — Under KDE, themes that have their own `penguin` icon replaced ours with a generic Tux in the launcher and the dock, because the icon name `penguin-citizen` was shortened at the hyphen. The desktop entry now uses the icon name `de.penguincitizen.PenguinCitizen`, which the .deb, the AppImage and the AUR package all install. We could only check the launcher lookup locally; please tell us in an issue if the icon is still wrong for you.

## [0.6.0] - 2026-12-20

### Added
- **A new interface, organised around what you want to do** — The whole app was redesigned. It used to mirror its own internals, with one page per technical part. The new navigation is task-based: **Play**, **Game versions**, **Wine & DXVK**, **Help & diagnostics** and **Settings**, plus **Setup** before the first install. Old page names still lead to the matching new page, so links and shortcuts keep working. The design is recorded in `DESIGN.md`.
- **Play: a readiness list instead of a dashboard** — The Play page has three tabs: Launch, Launch profiles and Launch options. The Launch tab lists what still stands between you and the game, and every row links straight to its fix. Unsaved launch options show a bar with "Save to profile" and "Discard". If you leave the page they are kept, and the bar is waiting when you come back.
- **Help & diagnostics** — The system check (with "Fix"), the shader cache for each game version, repairs (the old Wine environment is kept as a copy until you delete it), display diagnostics and further help now live on one page. The old dashboard is gone.
- **Game versions with task-named tabs** — Keybindings, Graphics & performance, Backups, Language, Storage and Compare. Keybindings have their own tab instead of being folded under backups, and other pages can link directly to any tab.
- **Wine & DXVK says what a choice changes** — "Use in 'X'" saves the runner straight into the active launch profile and says which profile that is. If that profile has other unsaved launch options, the app asks before saving them too.
- **Remote Deck: a tablet or phone as a cockpit panel** — A tablet or phone on your home network shows live Star Citizen data and triggers game actions at the press of a button. Penguin Citizen serves a page on the LAN, and devices pair with a QR code. The page switches automatically between six layouts (Pilot, Ship, Self, Mining, Salvage, Scan). Each press sends exactly one action and is never repeated.
- **The Cockpit window shows the same deck on the desktop.**
- **One switch per launch profile** — The "Tablet & Cockpit" card on the Play page turns game telemetry, game actions and the tablet server on or off together for the active launch profile. Switching profiles applies the new profile's setting; connected tablets stay connected if the value does not change.
- **Setup wizard "Set up Tablet & Cockpit"** — Four steps: checks; the passphrase (keep it or generate a new one, and the game's existing passphrase is adopted when needed); writing `attributes.xml` and `USER.cfg` for each game channel, with a backup first; and pairing a device. Until setup is complete, the switch opens the wizard instead of turning anything on.
- **Settings in two tabs, "App" and "Cockpit"** — The App tab saves every change immediately and confirms it next to the field. The Cockpit tab shows the profile status, setup, the Cockpit window and device management: pairing, the device list with unpairing, firewall help, and optional HTTPS through your own reverse proxy with a connection test. "Manage devices →" on the Play card jumps straight there.
- **The app writes the game's telemetry settings itself** — At launch, Penguin Citizen writes the telemetry settings for each channel. It touches only the attributes `GameTelemetryEnabled`, `GameTelemetryPassphrase` and `GameTelemetryTriggerActions`, and it never creates a missing `attributes.xml`. Off really means off (`server.game.telemetry.enabled = 0`), but only for users who completed setup. Nothing is written, and the passphrase is never rotated, while the game is running.
- **Demo mode for developers** — `PENGUIN_DECK_DEMO=1` together with the Cargo feature `deck-demo` feeds simulated data to the deck without the game.

### Changed
- **Buttons say where a change goes** — "Write to game" changes the game files. "Create backup" and "Update backup" change the app's own copy. "Save to profile" stores launch options in the launch profile. Settings without a button save immediately. The keybindings tab now shows the active backup with its own "Write to game" button.
- **Saved snapshots of the game settings are now called backups** — On the Game versions page the app used to call them "profiles", which clashed with launch profiles. Launch profiles keep their name. The hints there also say what the button really does: it overwrites the game files with the backup, and it does not open the backup for editing.
- **The setup wizard uses switches instead of checkboxes** and scrolls as a whole page.
- **German and English texts are complete** — Every UI string exists in both languages (`check:i18n` reports no errors). German now uses real umlauts, and "game version" and "launch profile" each mean exactly one thing.
- **Clear names for two different resets** — On the Backups bar, "Revert" is now **Restore backup** (it writes the backup to the game again). On Graphics & performance, "Reset" is now **Reset all to defaults**. The repair on Help & diagnostics speaks of a "copy of the old Wine environment" instead of a "backup", so "backup" only means a snapshot of your game settings.
- **More of the interface follows the app language** — The names of all Graphics & performance settings, the joystick tuning modes and column headers, the system check results and the messages of its fixes. The system check now sends translation keys with raw values, so numbers appear in the local format. The display diagnostics explain the display fix in plain words.
- **Passphrase, profile switches and setup state live in `deck.json` instead of `config.json`.** Existing values are migrated once. The commands `telemetry_get_state`, `telemetry_set_enabled` and `deck_set_enabled` were removed. They are replaced by `cockpit_get_state`, `cockpit_set_profile_enabled`, `cockpit_wizard_check` and `cockpit_wizard_apply`, with the event `cockpit-state`.
- **Remote Deck: console look with instrument groups, per-face shields, quantum travel card and toggle switches** — Each deck page is now a console with framed groups (the Pilot page has Ship, Systems and Flight). New instruments: a shield ring with front, back, left and right faces and an overall percentage, fill columns for hull, hydrogen and quantum fuel, a warning-lamp list with words (OK / CAUTION / WARNING / OFF), a quantum card with state, destination, ETA and distance, segmented mode switches (master mode, and previous / current / next for the operator mode), switch tiles with a lever, and rings for health and oxygen. Shields, hull, fuels, health and oxygen turn amber below 25 % and red below 10 %, and always show a word or number as well. Missing data reads "No data". The icons are the app's own and the colours come from the app palette. On a phone in portrait the groups become full-width cards, with the master/operator mode group first on every page. Emergency exit and jettison cargo are visually guarded with a warning stripe; pressing them behaves as before. Pairing, controls and the available actions are unchanged.

### Fixed
- **Updating a translation keeps what was installed** — "Update" on the Language tab reinstalled the hybrid variant without blueprint markers, whatever had been chosen at install time. The variant and the blueprint option are now stored with the installation and reused for updates.
- **Older versions can no longer wipe the telemetry settings** — Older app versions rewrote `config.json` without the telemetry fields and lost the passphrase. It now lives in `deck.json`, which older versions do not touch.

### Build
- **409 backend tests passing**, `cargo clippy --tests --all-targets -- -D warnings` clean.
- The blueprint data for 5.0.205 is published. The automatic publisher had stopped pushing: its systemd unit's `PrivateTmp=true` made ssh reject its own config. It now pushes again and retries commits that an earlier run left unpushed.

## [0.5.16] - 2026-11-15

### Added
- **Blueprint markers are back, from our own data** — Missions that drop blueprints again get `[BP]` in the title and a block in the description: possible blueprints, required reputation, faction and cooldown. The data no longer comes from a third-party project. It comes from **our own repository**, [penguin-citizen-blueprints](https://github.com/TomRhodan/penguin-citizen-blueprints), and is generated from the game files themselves. The feature can no longer die because someone else deletes their files.
- **The data is tied to a game version** — It is stored as `<CHANNEL>/<build>.json` with an `index.json`, not as a single file. Localization keys shift between patches, and PTU keys on a LIVE install would mark the wrong missions. The app reads `build_manifest.id` and asks for exactly that build. If it has to fall back to another build, it says so: "The blueprint data comes from game version X, Y is installed. The markers may be incomplete." Falling back is better than refusing, because data from the previous patch still marks most missions correctly. It never happens silently.
- **Bilingual from the same data** — Ranks, factions and item names stay `global.ini` keys instead of finished sentences. The app resolves them against the installed translation, so a German `global.ini` gives German text and an English one gives English. Only the labels follow the UI language. The old source's pre-rendered German could not do that.
- **`bp-extract`, the tool behind it** — A developer binary behind the `bp-extract` feature reads the mapping from `Data.p4k`: `ContractGenerator` → reward pools → blueprints, plus reputation, faction, standing and cooldown. It sits behind a Cargo feature so that the DataCore dependency ([StarBreaker](https://github.com/diogotr7/StarBreaker), MIT) **never** reaches the shipped app: `cargo tree -e normal` shows it zero times there.

### Removed
- **The old, externally fed blueprint integration** (replaced by the one above) — Its data came from `rjcncpt/StarCitizen-Deutsch-INI`, which deleted it on 2026-09-29 with the commit "Baupläne entfernt". Since then `blueprints/version.json` and `blueprints/Data/bp-contracts_short.json` returned a 404. A 404 is not an error to reqwest, so the text `404: Not Found` went into the JSON parser. It aborted the **whole** translation install with "Failed to parse blueprint JSON" as soon as someone ticked the checkbox. The data was deleted, not moved, so there was nothing to redirect to. The old path was removed completely and replaced by our own extraction. The normal install (`live/global.ini`, `live/full/global.ini`) was never affected and is unchanged. Existing metadata from older installs with `blueprints_installed` is still read.

### Security
- **The RSI Launcher installer is checked against RSI's own SHA-512 before it runs** — `latest.yml` lists the digest right next to the file name the app has always read, but it was never verified, and the roughly 320 MB went unchecked into `wine <installer> /S`. The manifest parser now reads both halves and explicitly rejects a manifest without a digest. An installer that cannot be checked is not installed unchecked instead. On a mismatch the file is discarded. The HTTP status of `latest.yml` and of the DXVK download is now checked as well, so an error page is no longer processed as a manifest or as `dxvk.tar.gz`.
- **`safe_unpack` no longer lets links point outside the target directory** — Path traversal and archive bombs were covered, but symlink and hardlink entries were not. The check covered *where an entry is written*, not *where a link points*, so a runner archive could plant a link into the host system. Absolute targets, and targets that climb out via `..`, are now rejected. Relative links inside the archive stay allowed, because Wine and Proton builds need them (`bin/wineboot -> wine`). A blanket ban would have broken every runner install.
- **Carried over from 0.5.15:** `h2` 0.4.15 → 0.4.18 against RUSTSEC-2026-0258. The bump was committed right after the 0.5.15 tag and had no CHANGELOG entry until now.
- **An optional add-on can no longer take the translation install down with it** — This was the real lesson from the failure above. The blueprint step checks the HTTP status **before** parsing and the schema before use, and it rejects implausibly large responses. Every failure is logged, reported as a warning on the result, and skipped. The translation is installed in every case.
- **`zstd` 0.13.3 → 0.13.5 and `zstd-safe` 7.2.4 → 7.4.1** against RUSTSEC-2026-0391 and the related `zstd-safe` advisories. They are dated 16 October but reached the advisory database only after 0.5.15 was prepared. The same lockfile that passed cleanly in October reported four hits in November.
- **Dependencies with open advisories bumped** — `rustls` 0.23.41 → 0.23.46 (RUSTSEC-2026-0285, -0346, -0348, -0349), `rustls-webpki` 0.103.13 → 0.103.16 (RUSTSEC-2026-0382) and `tokio` 1.52.3 → 1.54.1 (RUSTSEC-2026-0386). For context: the Linux build uses `native-tls`/OpenSSL, and `rustls` sits in the lockfile only as an inactive optional dependency of `reqwest`, so the shipped binary was not vulnerable. `cargo audit` reads the lockfile and cannot tell the difference, though, which is why the CI step was red and why every third-party audit saw the same list.

### Fixed
- **A failed RSI Launcher install no longer leaves an empty log** — The silent NSIS install ran with `stdout` and `stderr` going to `/dev/null`. The very cases that arrive as bug reports left no trace. 0.5.14 had moved the progress lines into the log, but the installer subprocess itself stayed silent. Its output now goes to a file and is copied into `debug.log` after the run, limited to the last 200 lines. It is a file and not a pipe, because the launcher that the installer starts would inherit a pipe handle. The DXVK DLL overrides also report their exit status now instead of discarding it.
- **A missing gamepad subsystem no longer crashes the app** — When `Gilrs::new()` failed, `list_device_axes` called it a second time and `expect()`ed the result. On a host without a running udev that took down the whole app. The panic happened inside the held `SHARED_GILRS` mutex, so the lock was poisoned afterwards and every later call failed. Now an error message comes back, with a pointer to udev and `/dev/input`.

### Changed
- **The screenshot bot no longer captures `installation-progress.png`** — The step clicked `#install-btn-main` and waited a fixed 2500 ms. Without a real install running there is no progress view, so it captured the system check again and overwrote the committed image with a copy of `system-check.png`. The image stays in the repository and is refreshed by hand when needed.
- **Tauri 2.11.5 → 2.12.5** (with `wry` 0.55 → 0.57), the `@tauri-apps` packages to 2.12.4 / 2.8.3 / 2.7.2, and `vite` to 6.4.5. This closes the four high-severity npm advisories in the build toolchain; none of them reaches the shipped binary. The Tauri bump also removes the unmaintained `unic-ucd` crates from the dependency tree. `i18next` 26 and `vite` 8 are left out on purpose: they are major bumps with their own testing needs.

### Build
- **206 backend tests passing** (27 new; 9 were dropped with the old blueprint feature). 15 of them cover the new injection and the version matching: case-insensitive keys, `,P` variant suffixes, exactly one block per split line, no real line break inside a value, untouched lines byte-identical, falling back to an older build, and refusing a channel with no data. The other 12 cover the manifest parser against the real `latest.yml`, the fallback to the `files:` entry, rejection of a manifest with no digest or an empty one, a non-`.exe` payload and an error page, SHA-512 verification across a chunk boundary, allowed relative links, absolute and escaping link targets, and hardlinks pointing outside. `cargo clippy --tests --all-targets -- -D warnings` is clean, and `cargo audit` reports nothing. With this, `installer/install.rs` has its first tests.

## [0.5.15] - 2026-08-22

### Added
- **Runners already present on the system are found and offered** — A Linux box often carries perfectly usable Wine builds that Penguin Citizen never installed: the CachyOS packages `wine-cachyos-opt` and `proton-cachyos-slr`, or whatever ProtonPlus and protonup-qt dropped into a Steam `compatibilitytools.d` directory. A new `system_runners` module scans `/opt/wine-cachyos`, the system-wide Steam compatibility tools and the per-user Steam directories (Flatpak included), deduplicating by canonical path so the `~/.steam/root` and `~/.local/share/Steam` views of the same folder appear once. They are listed with a `CachyOS`/`Steam`/`System` badge, are usable in launch profiles, and have no delete button — the package manager owns them. A `System runners` checkbox hides them again, and a locally installed runner of the same name always wins.
- **`runners::runner_dir()` resolves a runner name to its directory** — Nine call sites built `<install_path>/runners/<name>` by hand, which made runners outside that directory impossible. The resolver checks the local copy first and falls back to a system runner, so launching, prefix tools, binding capture, the installer, repair and the profile validation all reach system runners without further changes. The wineserver cleanup after a session additionally remembers the runner the last launch used, so a system runner's wineserver is shut down too.
- **`Render via XWayland` switch for the Wayland settings** — Which graphics driver Wine uses is a per-prefix registry setting, and the LUG wayland builds load `winewayland.drv` no matter what `DISPLAY` says — removing `DISPLAY`, which is all the Wayland toggle did, never switched anything for them. Both switches now write `HKCU\Software\Wine\Drivers` directly: Wayland on gives `wayland,x11`, the new sub-option (or Wayland off) gives `x11`. This is what makes the RSI Launcher window appear again on Wine 11.14 and 11.15, and the launch console reports the chosen driver.
- **A warning when Wayland meets a runner that cannot show the launcher** — Wine 11.14 and 11.15 create the launcher's surfaces, clear their xdg role again and never receive a configure event: the launcher runs but stays invisible. Combining Wayland with such a runner now warns at launch, pointing at Wine 11.16 (where it is repaired) and at the XWayland switch as the alternative. The range is closed deliberately — warning about every future version would send users away from the fix.

### Changed
- **Errors and warnings stay on screen for 30 seconds and can be clicked away** — Every notification disappeared after three seconds, which is not enough to read one that carries an instruction, and there was no way to dismiss or re-read it. Problems now last 30 seconds, information four, all of them close on click or via an explicit ×, and long text wraps instead of staying on one line.
- **A download only counts as installed when a usable Wine binary is there** — The available-runners list checked for the mere existence of the target directory, so an extraction that produced nothing usable was marked as installed while every other list skipped it.
- **Runner archives for other CPU architectures are no longer offered** — proton-cachyos publishes arm64 builds next to the x86_64 ones. They download and extract without complaint but keep their wine under `files/bin-arm64`, which no x86_64 host can execute, so they installed and were then invisible everywhere. Architecture tokens in an asset name are now checked against the host; names without one are unaffected, which is every LUG, RawFox and GE build.

### Fixed
- **The launcher was reported as exited seconds after starting (Wine 11.14 and newer)** — The process Penguin Citizen spawns is only Wine's loader, and from 11.14 on it exits shortly after the RSI Launcher relaunches itself, while the launcher keeps running in the prefix. Reporting that as an exit reset the interface, dropped the tracked PID so Stop no longer worked, and made the next Start collide with the still-running launcher's single-instance lock — which looked exactly like "the runner starts and dies immediately". The session is now considered over only once no process is left in the prefix (`wineserver -w`).
- **A runner install with no usable Wine binary reported success** — The install verified nothing after extraction, so an unusable archive left a multi-gigabyte directory behind and claimed to have worked. It now fails with an explicit message and removes the directory again.
- **Runner directories skipped for lacking a Wine binary are logged** — `scan_runners` and `get_runner_details` dropped invalid directories silently, so a runner that had installed but was not listed anywhere left no trace in `debug.log` to explain why.

### Build
- **188 backend tests passing** (17 new: architecture filter, arm64 layout rejection, runner-directory resolution precedence, system-runner scanning including deduplication and origin labels, wine session detection, graphics-driver selection, wine version parsing and the affected-version range), `cargo clippy --tests --all-targets -- -D warnings` clean.

## [0.5.14] - 2026-08-08

### Added
- **Installed runners now show size, install date, Wine version and origin** — The runner list only ever displayed a name. A new `get_runner_details` command reports the directory size, the installation timestamp, the version reported by `wine --version`, the detected layout (standard Wine vs. Proton) and the source the build came from; the full install path is available as a tooltip on the runner name. This deliberately does not extend `scan_runners`, which five other pages call and which must stay fast — the details are fetched in parallel and patched in when they arrive. Provenance is recorded in a `.penguin-citizen-runner.json` marker written at install time, with a fallback that matches older runners against the release cache by name.
- **Winetricks is reachable from the Prefix Tools card** — Both the graphical Winetricks menu (`run_winetricks`, checked up front for `zenity`/`kdialog` so a missing GUI dependency reports an error instead of appearing to do nothing) and a set of one-click repair actions. The actions are an allowlist traceable to the Star Citizen LUG sources: `vcrun2022` (documented fix for RSI Launcher error 3221225477), `arial` + `tahoma` (the fonts the LUG install recipe uses) and `win11`. DXVK is deliberately not offered — it has its own card with a version picker, and a Winetricks run would replace the DLLs while leaving the version marker stale. A new `detect_winetricks_verbs` command reads the prefix's `winetricks.log` so actions already applied stay marked.
- **Prefix Tools state which prefix and runner they act on** — The card previously used the active profile's runner without saying so. It now shows the prefix path and a runner selector, defaulting to the active runner. The selection applies to the tools only and never touches the launch profiles.
- **Live console for prefix tool operations** — Winetricks can sit silent for minutes while downloading. Long-running operations now show a console with a status bar naming the running task, a ticking elapsed timer and streamed output, ending in an explicit success or failure state.
- **Installation progress is recorded in `debug.log`** — `emit_progress` previously only sent Tauri events, so the entire installation log lived in the wizard window and was gone once it closed; an installation was impossible to diagnose after the fact. Every progress line, including streamed Winetricks output, is now also written to `debug.log`. Repeating counters (bytes downloaded, seconds waited) route through a separate UI-only path so they don't drown the file.

### Changed
- **The downloadable runner list is sorted newest-first** — Entries were appended in GitHub's response order and never sorted, so the newest build was not reliably at the top. The list is now ordered by release publication date descending, with ties broken by a natural comparison of the release tag (a plain string comparison ranks `11.9-1` above `11.14-1`). Sorting is stable, so assets belonging to the same release keep their upstream order. A runner cache written before this change carries no publication date and is refetched once.
- **The RSI Launcher installer now runs with the LUG DLL overrides** — `dxwebsetup.exe` and `dotNetFx45_Full_setup.exe` are disabled for the launcher setup, matching the LUG reference install, so the bundled redistributable sub-installers cannot stall the silent install.
- **The `LIVE` directory is created after installation** — The RSI Launcher sometimes fails to create it, which then breaks the first game install. The LUG helper works around this the same way.
- **PowerShell stays actionable once installed** — The row previously collapsed to a badge with no button. Refreshing PowerShell is the documented LUG remedy for the "dotnet48 required" prompt during launcher installs, so that action must remain reachable.

### Fixed
- **Prefix tool output only appeared after the operation had finished** — The log element was rendered only when the log already had content, but that render happened immediately after the log was cleared. Every streamed line was therefore appended to a DOM node that did not exist and was silently dropped, until the closing render dumped everything at once. Clicking a Winetricks action looked like nothing happened for minutes. The console is now present for the whole run and seeded with a first line.
- **`install_powershell` passed a directory as `WINESERVER`** — The third value returned by `get_wine_paths` is the runner's `bin` directory, but it was bound as the `wineserver` binary. The `wineserver -k` call therefore tried to execute a directory and failed silently (its result was discarded), and Winetricks received `WINESERVER=<runner>/bin` instead of the executable.
- **Winetricks repair actions no longer skip already-installed packages** — Without `-f`, Winetricks prints `<verb> already installed, skipping` and exits successfully, so a repair action would have done nothing on exactly the prefixes that needed it.
- **Runner usage badges appeared in English in the German UI** — `badge.usedByProfileOne`, `badge.usedByProfileMany` and `badge.fallback` were missing from both locale files and only worked through their inline fallback text.

### Build
- **138 backend tests passing** (12 new: natural version comparison, runner sort order including stability and undated entries, layout detection, recursive directory size), `cargo clippy --tests --all-targets -- -D warnings` clean on Rust stable 1.97.

## [0.5.13] - 2026-07-26

### Fixed
- **German localization install with "Blueprint-Integration" failed with `Failed to parse blueprint JSON: missing field \`title\``** — The blueprint dataset (`bp-contracts_short.json`, pulled unpinned from the `main` branch of `rjcncpt/StarCitizen-Deutsch-INI`) changed shape: of its 813 entries, only 365 still carry the `title`/`description` override fields, while the other 448 are contract-metadata-only entries (carrying `contractInfo`, `prerequisites`, cooldowns, etc. plus just the loc-keys). The `BpEntry` deserialization struct required `title` and `description` as non-optional strings, so serde aborted the entire parse on the first metadata-only entry and the whole install failed. Both fields are now optional (`Option<String>` with `#[serde(default)]`, also tolerating an explicit JSON `null`); entries without override text are cleanly skipped. This also fixed a latent second bug: the "blueprint data only partially matches" warning was computed against `entries_total × 2`, which after the upstream format change would have fired on every install even on a perfect match — it now compares against the number of injectable strings the data actually carries.

### Build
- **126 backend tests passing** (3 new blueprint-parser regression tests), `cargo clippy --tests --all-targets -- -D warnings` clean on Rust stable 1.97.

## [0.5.12] - 2026-07-11

### Fixed
- **RSI Launcher download aborted near completion with "error decoding response body"** ([#8](https://github.com/TomRhodan/penguin-citizen/issues/8)) — The shared HTTP client set a 30-second *total* request timeout, which reqwest applies to the entire request including body streaming. The ~320 MB RSI Launcher installer cannot finish inside 30 s at typical bandwidth, so reqwest aborted the in-flight body near the end (observed at ~97 %) and surfaced it as a stream decode error. Smaller downloads (winetricks, DXVK) finished well under the window and were unaffected. The client now uses a per-read `read_timeout` (resets on each received chunk), which detects a genuinely stalled connection without capping total transfer duration.

### Changed
- **All streaming downloads now retry and resume automatically** — The RSI Launcher, Wine/Proton runner and DXVK downloads route through a shared helper that, on a mid-stream failure (stall or CDN connection reset), retries up to four times with exponential backoff and resumes from the current byte offset via an HTTP `Range` request (falling back to a full restart if the server ignores the range). This also recovers from the intermittent CDN resets reported in #8. Per-module progress reporting and cancellation behaviour are unchanged.

### Security
- **quick-xml bumped 0.37 → 0.41** ([RUSTSEC-2026-0194](https://rustsec.org/advisories/RUSTSEC-2026-0194), [RUSTSEC-2026-0195](https://rustsec.org/advisories/RUSTSEC-2026-0195)) — quick-xml 0.37.5 is affected by two high-severity advisories (quadratic runtime when checking a start tag for duplicate attribute names; unbounded namespace-declaration allocation enabling memory-exhaustion DoS), both fixed in ≥ 0.41.0. The dashboard Atom-feed parser was updated for the 0.38 API change (entity references are now separate `Event::GeneralRef` events) so escaped characters in news titles/summaries are still resolved.

### Build
- **npm and cargo dependencies refreshed** to their latest semver-compatible versions (Tauri 2.11.4/2.11.5, plus routine lockfile updates); major upgrades (vite 8, i18next 26) deferred.
- Added the `fallow` static-analysis tool and configuration; removed verified-dead exports.
- **123 backend tests passing**, `cargo clippy --tests --all-targets -- -D warnings` clean on Rust stable 1.97.

## [0.5.11] - 2026-06-06

### Fixed
- **External links never opened when the default browser was a Flatpak** ([#7](https://github.com/TomRhodan/penguin-citizen/issues/7)) — Two bugs reinforcing each other: (1) `detect_default_browser` took only the first whitespace token of the `.desktop` file's `Exec=` line. For native browsers that's `/usr/bin/firefox`, but for a Flatpak browser it's `/usr/bin/flatpak`, with the actual app id buried later. The direct-launch path then ran `flatpak --new-window URL`, which flatpak rejects, and dropped to the portal fallback. (2) The portal/gio/xdg-open fallbacks all used a `spawn → sleep 100 ms → try_wait` heuristic that returned `Ok(())` whenever the child was still running after 100 ms. `dbus-send --print-reply` to the XDG portal routinely takes longer than that, so the code reported success without ever knowing whether the URL had been opened — the silent fail in the Bazzite logs. `detect_default_browser` now parses the full Exec line into a `Vec<String>` (XDG field codes like `%u`/`%U` stripped) so direct launch becomes `flatpak run <opts> <app-id> --new-window URL` on Flatpak setups and `firefox --new-window URL` on native ones. The portal/gio/xdg-open path now uses synchronous `output()` and checks the real exit status; only the direct browser launch keeps `spawn` (a running browser process is the desired end state there). Affects every external link in the app: LUG Wiki, RSI News, Google login redirects from the RSI Launcher, About-page links.

### Internal
- **`util::clean_appimage_env` helper applied to the four `open_browser` subprocess sites** — finishes the migration started in 0.5.10 from inline `env_remove(LD_LIBRARY_PATH/LD_PRELOAD/APPDIR/APPIMAGE)` blocks to the shared helper. No behavior change on non-AppImage builds.

### Build
- **121 backend tests passing**, `cargo clippy --tests --all-targets -- -D warnings` clean.

## [0.5.10] - 2026-05-28

### Fixed
- **winetricks downloads failed on Fedora 44 / Bazzite when running the AppImage** ([#6](https://github.com/TomRhodan/penguin-citizen/issues/6)) — When the host shipped a newer OpenSSL than the AppImage bundle (e.g. Bazzite/Fedora 44 with OpenSSL 3.6.2 vs. the AppImage's 3.4/3.5), the AppImage-injected `LD_LIBRARY_PATH` leaked into the winetricks subprocess. The host's `wget` then loaded the older `libssl.so.3` / `libcrypto.so.3` from the AppImage mount, while other host libs (`libunbound.so.8`, `libngtcp2_crypto_ossl.so.0`) required newer OpenSSL symbols — every winetricks download (arial, tahoma, powershell) aborted with `version 'OPENSSL_3.X.0' not found`, and the installation wizard stopped at the first verb. Penguin Citizen now strips `LD_LIBRARY_PATH`, `LD_PRELOAD`, `APPDIR` and `APPIMAGE` from the winetricks and `wineserver -k` invocations in both `installer::install` and `prefix_tools::install_powershell`, matching the cleanup pattern already used for terminal detection, the Wine shell launcher and the XDG browser fallback. No effect on non-AppImage builds (the variables simply aren't set there).

### Build
- **121 backend tests passing**, `cargo clippy --tests --all-targets -- -D warnings` clean.

## [0.5.9] - 2026-05-21

### Fixed
- **App crashed at startup on NVIDIA + Wayland systems** ([#5](https://github.com/TomRhodan/penguin-citizen/issues/5)) — WebKitGTK's DMABUF renderer is incompatible with NVIDIA's Wayland driver, producing `Gdk-Message: Error 71 (Protocol error)` before the main window opened (the visible "missing config" message was misleading). Penguin Citizen now detects this combination at startup by reading `/sys/class/drm/card*/device/vendor` plus `WAYLAND_DISPLAY` and sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` in the process environment before WebKitGTK initializes. Tracked upstream at [tauri-apps/tauri#10702](https://github.com/tauri-apps/tauri/issues/10702). AMD and Intel users keep the faster DMABUF path; the full decision is logged at startup so future bug reports are self-diagnosable.

### Added
- **System Diagnostics card on the About page** — surfaces the detected GPU vendor, Wayland session state, the WebKit-workaround status (Active/Inactive badge) and the reason for the decision. Users can copy this straight into bug reports without opening `debug.log`.
- **`PENGUIN_FORCE_DMABUF=1` / `PENGUIN_DISABLE_DMABUF=1` env-var overrides** — support escape hatches: the first forces the workaround off (e.g. keep DMABUF on an NVIDIA box if you know it works); the second forces it on (e.g. to verify the fix on a non-NVIDIA system).

### Internal
- **`sc-watch` developer tool (work in progress)** — new internal `cargo` binary for empirically capturing the mapping between Star Citizen's in-game settings (USER.cfg, attributes.xml, actionmaps.xml) and their UI labels while SC is running. Each session produces a Markdown table that can be used to refresh `src/pages/environments/usercfg.js` for future SC patches. Shipped in this release: the binary itself (`src-tauri/src/bin/sc-watch.rs`), the curated label seed map (`src/data/sc-attribute-labels.json`) and the corresponding `usercfg.js` import. The environments-page module split that this feeds into is at 6/9 modules — bindings, profiles and `index.js` are still pending and will land in a follow-up release.

### Build
- **121 backend tests passing** (was 120), incl. a new sysfs probe test for `webkit_workaround::detect_gpu_vendor_sync`. `cargo clippy --tests --all-targets -- -D warnings` clean.

## [0.5.8-2] - 2026-05-15

### Fixed
- **Installation page blank after entering Step 2 (Konfiguration)** — `installation.js` was still reading the pre-Launch-Profiles config layout (`config.performance`), which no longer exists after the v1→v2 schema migration in 0.5.8. The result was `TypeError: undefined is not an object (evaluating 'configState.performance.esync')` and a blank wizard body, blocking fresh installs and repairs. The page now loads from `config.launch_working_state.performance` like the rest of the app.
- **Installation save path silently wiped advanced PerformanceSettings** — the matching save in Step 2 sent the legacy `{install_path, selected_runner, performance}` shape, which serde discarded into defaults. Every save would have reset gamescope, NVIDIA tweaks, custom env vars, gamemode, etc. that the Launch page manages but the Installation page does not surface. The page now mutates the loaded `AppConfig` in place and writes the full object back, mirroring the `launchConfig` pattern already in use on the Launch page. Triggered by the same v1→v2 migration; would have surfaced as a regression the moment the page-blank bug was fixed.
- **`run_installation` would have failed after the Step 2 fix** — the invoke payload also used the v1 shape and produced an empty `launch_working_state.runner_name`, which `start_installation` rejects with "No runner selected". Now sends the same `loadedConfig` reference that the save path produces.

## [0.5.8] - 2026-05-04

### Added
- **Launch Profiles** — named, switchable launch configurations. Each profile bundles a Wine runner and the full set of performance toggles, so swapping between "Stable" and "Wayland Test" is a one-click action instead of a manual reset. The active profile lives in `AppConfig.launch_profiles` (always at least one), and the live working state is mirrored into `launch_working_state`; divergence between the two surfaces as a `Unsaved Changes` pill on the Launch page with explicit `Update Profile` / `Revert` buttons.
- **Per-profile Wine Runner dropdown on the Launch page** — the runner is now a profile-scoped setting, no more roundtrip through the Wine Runner page when you want to test a different build. A warning pill flags profiles whose runner has been uninstalled.
- **Launch Profiles management page** (Sidebar → Launch Profiles) — card grid for create / rename / edit description / duplicate / delete / set-active, with backend-enforced unique names, last-profile and active-profile delete protection, and a global `Wine Runner Fallback` selector for "what if the profile's runner gets uninstalled at launch time".
- **Profile Wizard** — opened from the Dashboard. Single-step modal with a recommended Wine runner pre-selected (LUG-Helper builds preferred, then GE-Proton, then alphabetical), a profile-name field with conflict validation, and two save paths: `Save & Done` returns to the Dashboard, `Customize` jumps to the Launch page for tweaks. Wizard profiles ship with `wayland=false` for a "solid" default; everything else is `PerformanceSettings::default()`. The Dashboard's launch button morphs into the wizard when no usable profile exists.
- **Dashboard launches and stops the game in place** — clicking the launch button no longer navigates to the Launch page. The card walks through `Launch → Starting… → ⦁ Star Citizen is running + Stop`, driven by `launch-started` / `launch-exited` events. Power users still have the full Launch page in the sidebar.
- **`Used by N profile(s)` / `Fallback` badges on the Wine Runner page** — each installed runner now shows which profiles depend on it (with profile names as tooltip) and whether it's the global fallback. Aimed at preventing accidental deletion of a runner that several profiles still reference.
- **Wine Runner Fallback** — a global runner that takes over at launch time if the active profile's runner is no longer installed. Configured on the Launch Profiles page. The launch flow emits a `runner-fallback-used` event so the user sees a toast when it kicks in.
- **10 new Tauri commands** for the profile system: `create_launch_profile`, `update_launch_profile`, `revert_launch_working_state`, `switch_launch_profile`, `rename_launch_profile`, `update_profile_description`, `delete_launch_profile`, `duplicate_launch_profile`, `set_fallback_runner`, `get_runner_usage`, plus `create_and_activate_launch_profile` for the wizard's deterministic-body path.

### Changed
- **Config schema migrated from v1 to v2** on first load. The previous top-level `performance: PerformanceSettings` and `selected_runner: Option<String>` fields are wrapped into a `Default` Launch Profile; existing settings are preserved verbatim. If `selected_runner` was unset, the migration auto-picks the first installed runner alphabetically. A one-time intro banner flag (`has_seen_profile_intro`) is reserved for an upcoming UX hint. Migration is idempotent (subsequent loads on a v2 file are no-ops).
- **`launch_game`, `check_installation`, install and repair flows** all read from `launch_working_state` instead of the legacy `config.performance` / `config.selected_runner`. The runner resolution at launch time now consults the global fallback as a second-chance before erroring out.
- **Native `window.confirm()` / `prompt()` / `alert()` replaced** in the new Launch-Profiles UI with the existing styled modals from `utils/dialogs.js` (animated overlay, dark theme, escape/click-out support, toast notifications instead of blocking alerts).

### Fixed
- **`DashboardCache.invalidate is not a function`** — the wizard's "Save & Done" path called a method that never existed on the cache helper. The profile was created on disk but the toast error stuck the dashboard in a stale state. Replaced with a direct `loadLocalStatus()` call (which overwrites the cache via `set()` at its end).

### Build
- **120 backend tests passing** (was 79), including 35 new tests covering schema migration, ensure-default-profile invariants, all profile CRUD edge cases (uniqueness, last-profile / active-profile delete protection, dirty-switch behavior), runner usage info, and the wizard's `create_and_activate` path. `cargo clippy --tests --all-targets -- -D warnings` clean.

## [0.5.7] - 2026-05-03

### Fixed
- **Wayland monitor selection sent the display model name instead of the DRM connector** — `WAYLANDDRV_PRIMARY_MONITOR` and `PROTON_WAYLAND_MONITOR` were being populated with values like `"LG HDR 4K"` (a leftover from the Tauri `available_monitors()` fallback). Wine ignores anything that is not a connector name (`DP-1`, `HDMI-A-1`, `eDP-1`, …), so the env vars had no effect. Fixes:
  - `load_config` migrates persisted display-model values to the actual primary connector at every app start (logged as `[config] Migrating primary_monitor "LG HDR 4K" -> "DP-1"`).
  - The backend validates the value before exporting the env vars and silently skips them on a non-connector pattern, falling back to Wine's auto-detection.
  - The Tauri-API fallback in `launch.js` no longer feeds bogus names into the dropdown; if all CLI detectors fail, the user gets a free-text input with a connector hint (`z.B. DP-1, HDMI-A-1, eDP-1`).
- **Monitor detection silently returned empty results** — `kscreen-doctor`, `gnome-monitor-config`, `wlr-randr` and `xrandr` were all spawned with the default `Stdio::inherit()`, so `wait_with_output()` captured nothing and the parser saw empty input even on success. All detection commands now use `Stdio::piped()` for stdout/stderr and `Stdio::null()` for stdin.
- **`detect_monitors` had no diagnostics** — Added per-detector logging so failure modes are obvious in `debug.log`. Sample: `[detect_monitors] kscreen-doctor returned 3 monitors: ["DP-1", "DP-2", "HDMI-A-2"]` or `[detect_monitors] wlr-randr exited with Some(1), stderr: compositor doesn't support wlr-output-management-unstable-v1`.

### Added
- **Wine debug log file** — In debug log mode, Wine stdout/stderr is redirected to `~/.config/penguin-citizen/logs/wine.log` (truncated per launch) instead of `/dev/null`. The launch overlay shows the path. Lets you `grep waylanddrv ~/.config/penguin-citizen/logs/wine.log` to see what Wine actually does without breaking the Electron-launcher detach (which `Stdio::piped()` would block).
- **Log rotation at app startup** — `debug.log` is truncated to the last 2 sessions on init (1 previous + the new one). Keeps the file readable during heavy debugging without manual cleanup. Tunable via `KEEP_PREVIOUS_STARTS` constant in `lib.rs`. Covered by 4 unit tests.
- **Backend connector-name validator** — `is_valid_connector_name()` in `installer/mod.rs` accepts standard DRM prefixes (`DP-`, `HDMI-A-`, `HDMI-B-`, `eDP-`, `LVDS-`, `VGA-`, `DVI-`, `DSI-`, `Virtual-`); rejects whitespace and unknown patterns. 3 unit tests.

### Changed
- **Convenience npm scripts for Rust tasks** — `npm run lint` / `npm run test` from the project root run clippy and tests with the correct `--manifest-path src-tauri/Cargo.toml` baked in. Direct `cargo` invocations still work from `src-tauri/`. `CLAUDE.md` documents both.

### Build
- **Vite chunking** — Vendor code split into `vendor-tauri` (~15 kB) and `vendor-i18n` (~45 kB). The main `index.js` chunk dropped from 543 kB to 481 kB (under the 500 kB warn threshold). Improves browser cache reuse since vendor chunks change rarely.
- **Static instead of dynamic import for `@tauri-apps/api/window`** in `pages/environments/index.js` — eliminates the "dynamic import will not move module into another chunk" Vite warning since `main.js` already statically imports the same module.
- **Lint cleanup** — removed unused `std::io::Write` test import; simplified `assert!(!x.is_ok(), …)` to `assert!(x.is_err(), …)`. `cargo clippy --tests --all-targets -- -D warnings` is clean.

## [0.5.6] - 2026-05-02

### Added
- **AUR distribution** — Now available as [`penguin-citizen-bin`](https://aur.archlinux.org/packages/penguin-citizen-bin) on the Arch User Repository. Arch / Manjaro / EndeavourOS / CachyOS users can install with `yay -S penguin-citizen-bin`. The package extracts the official `.deb` from GitHub releases.
- **AUR update helper** — `scripts/update-aur.sh` automates the per-release AUR bump (pkgver, sha256sums, .SRCINFO) for the maintainer. Push to AUR remains manual per AUR rules around automation.

### Fixed
- **Incomplete Arch dependency list in CONTRIBUTING.md** — Added missing `gtk3`, `libsoup3`, and `base-devel` to the Arch Linux pacman command. A fresh Arch dev machine following the previous instructions would have failed to build.

### Notes
- 0.5.5 was skipped — it was briefly used during a Flathub submission attempt that has since been abandoned.

## [0.5.4] - 2026-05-01

### Added
- **Compare-with-SC panel** — New "Compare" tab on the Environments page that diffs the app's saved settings against the live Star Citizen state (USER.cfg + attributes.xml). Highlights mismatches, hides SC-internal noise (entitlement IDs, ship URN, FoIP camera handle), and supports a search filter. Verifies Apply-to-SC roundtrips without launching the game.
- **Mode-aware Joystick-Tuning-Dialog** — The tuning dialog now auto-derives the SC mode (Flight, EVA, Ground Vehicle, On Foot, Mining, Turrets, Weapons) from the binding context and shows it transparently. New layout splits per-mode controls (invert, sensitivity, exponent) and per-axis controls (deadzone, saturation) into clearly-labelled scope blocks; exposes the previously-hidden Sensitivity slider; lists related bindings on the same hardware axis with a "Tune" jump; shows live-SC sync state; adds a Reset-to-defaults button.
- **Settings parity** — ~70 new graphics/audio/combat/tracking/camera-lead settings exposed in the USER.cfg / attributes.xml editor, routed to the file SC actually reads.
- **Two-row binding pills** — Binding cells show the input label on row 1 (full pill width, no more mid-name truncation) and delete + tuning chips on row 2 with a discoverable rest-state opacity.

### Changed
- **Joystick tuning mapping** — Full mapping for all 7 SC modes (22 tags), verified empirically against `actionmaps.xml`.
- **Window Mode label order** — Now `[Windowed, Borderless, Fullscreen]`, matching the values SC writes.
- **`sc.sh` always rebuilds** — The script is only invoked for actual SC launches anyway, so a stale binary defeats the point. `--rebuild` flag dropped as redundant. `dev.sh` remains the fast path for UI iteration without game launch.

### Fixed
- **`actionmaps.xml` diff polluted with SC internals** — The profile-vs-live diff now uses a canonical XML serialization that filters all-default tuning entries (`<flight_view exponent="1"/>`), merges duplicate/split per-input `<option>` elements, and ignores attribute-order/whitespace changes. Previously every SC exit produced thousands of false-positive diff lines from SC's exit-time normalization.
- **Profile-status falsely "modified"** — `check_profile_status` falls back to canonical comparison when the byte hash of `actionmaps.xml` differs, so the "X Datei(en) geändert" banner only fires for real value changes.
- **Float-precision sync conflicts** — `detectAttributeConflicts` uses numeric comparison with an epsilon. SC's `1.4` ↔ `1.40000` ↔ `1.39999998` reformatting no longer triggers spurious sync conflicts.
- **Deadzone/Saturation lost on save** — `get_device_tuning` and `update_device_tuning` matched device-options blocks with single-space format (`"Name {GUID}"`) while SC and our writer use double-space. The match silently failed, creating duplicate `<deviceoptions>` blocks and dropping values on the next read. Both call sites now use `format_sc_device_name` consistently.
- **Binding mutations didn't refresh UI** — Add/Remove/Edit succeeded on the backend (toast fired) but the matrix never reloaded — the binding appeared stuck until a manual reload. Now triggers a scoped in-place refresh that preserves scroll position, search filter, and active category.
- **Tuning save left "Synchron" stale** — The profile-status banner stayed green after writing tuning to the profile. Now refreshes the active-profile-header in place after every binding/tuning mutation.
- **Header buttons died after in-place refresh** — Apply-to-SC, "Profil aktualisieren", "Zurücksetzen" lost their listeners whenever the header re-rendered. Moved into the existing delegated click handler so they survive arbitrary DOM rebuilds.
- **`QRCode` attribute** — Replaced the incorrect `r_DisplaySessionInfo` USER.cfg cvar with the actual `QRCode` attribute SC writes.
- **Several tracked attributes routed correctly** — HDR (`HDRMaxBrightness` / `HDRRefWhite`), Gamma, Brightness, Contrast, split Upscaling Mode + Technique, MotionBlur, FilmGrain, VSync, ChromaticAberration moved to `attributes.xml` with verified ranges and `alwaysWrite` flags where SC strips defaults.

## [0.5.3] - 2026-04-26

### Added
- **Data.p4k recycling between environments** — New "Verschieben" (move) action alongside Symlink and Copy. The Storage tab on a populated environment now offers a "Data.p4k mit anderem Environment teilen" panel: pick a target env, then move/copy/symlink with a replace-existing confirmation when the target already has a Data.p4k. Same-filesystem moves use `fs::rename` (instant, atomic). Cross-filesystem moves fall back to copy+delete with progress events. Backed by a new `move_data_p4k` Tauri command and a `replace_existing` flag on `copy_data_p4k`/`link_data_p4k`. Useful for the Hotfix↔Live recycling workflow: minimize re-downloads when both channels share content.
- **Localization variants for rjcncpt German** — Two German entries instead of one: "Deutsch (Hybrid)" (mission titles in English) and "Deutsch+ (Volle Übersetzung)" (mission titles translated). The install modal lets you pick between the two and optionally enable Blueprint Integration.
- **Blueprint injection (experimental)** — Optional client-side merge of rjcncpt's `bp-contracts_short.json` into `global.ini`, prepending `[BP]` markers to mission titles and appending blueprint info blocks to descriptions. Opt-in via toggle in the install modal. Includes a hit-rate sanity check that warns after install when the BP data fits poorly with the installed SC build, plus a pre-check command to display the BP version.
- **HOTFIX support for rjcncpt translation** — German translation can now be installed on HOTFIX environments (treated as LIVE). Previously incorrectly blocked.
- **Tuning editor for joystick axes** — Restored the modal for configuring per-axis tuning (curve exponent, deadzone, saturation, invert) that was lost during the environments.js split in 0.5.1.
- **Helper scripts** — `dev.sh` (dev mode for UI iteration) and `sc.sh` (release build for actual SC launches; the Tauri dev build triggers EAC 70003).

### Changed
- **Localization sources** — Removed Dymerz/StarCitizen-Localization as a German source (no longer maintained). Dymerz remains for French, Spanish, Italian, and Portuguese.
- **Atomic write for `global.ini`** — Translation install now writes to `global.ini.tmp` and renames over the target, preventing the SC client from observing a half-written file during install.
- **`ScVersionInfo` extended** — Adds `data_p4k_size`, `data_p4k_mtime`, `data_p4k_is_symlink`, `data_p4k_symlink_target` so the Storage tab can show file sizes and symlink targets in the share-section dropdown.

### Fixed
- **Starten-page toggles not persisted** — Wayland, ESync, FSync, DXVK Async, MangoHUD, monitor selection, GPU device filter, and Gamescope sub-options now save to disk immediately on change. Previously, navigating away from the Starten page silently discarded toggle changes.
- **`link_data_p4k` invocation** — JS frontend was sending snake_case keys that Tauri 2's auto-conversion didn't accept, causing the Symlink button to fail with "missing required key srcVersion". Fixed to camelCase to match the convention used by the other p4k commands.

### Security
- **rustls-webpki bumped to 0.103.12** (RUSTSEC-2026-0098/0099) — Patches two advisories where name constraints were incorrectly accepted for URI names and certificates asserting a wildcard name.

## [0.5.2] - 2026-04-12

### Added
- **Shader cache management** — New dashboard widget shows shader cache sizes per installed SC version (LIVE, PTU, HOTFIX, EPTU), with one-click clearing for SC shader caches and DXVK pipeline caches. Caches are matched to the correct SC version via the `Branch` field from `build_manifest.id`.
- **Launch page shader warning** — Non-blocking yellow banner appears when the shader cache is missing, alerting that the next launch will take longer due to shader compilation.

## [0.5.1] - 2026-04-09

### Security
- **Config file permissions** — All config, cache, and window-state files are now written with `0o600` (owner-only) permissions instead of inheriting the default umask, preventing other users from reading the GitHub token.
- **Winetricks integrity verification** — Winetricks is now downloaded from a pinned release tag (`20250102`) instead of `master`, with SHA-256 hash verification before execution.
- **Double-launch guard** — `launch_game` now rejects concurrent launches, preventing orphaned Wine processes from a second click.
- **PID reuse protection** — `stop_game` verifies the process still exists via `/proc/{pid}/comm` before sending signals, and uses `libc::kill()` directly instead of spawning `Command::new("kill")`.
- **Stricter Wine PID verification** — Wine helper process termination now uses exact process name matching (`WINE_NAMES.contains()`) instead of substring `contains()`, preventing accidental kills of unrelated processes.
- **GitHub rate limit handling** — HTTP 403/429 responses from the GitHub API now show a clear message suggesting to add a token, instead of a generic error.
- **Async runtime safety** — `stop_game` replaced `std::thread::sleep` with `tokio::time::sleep` to avoid blocking the Tokio worker thread.
- **Mutex poisoning recovery** — All `GAME_PID` lock acquisitions now use `unwrap_or_else(|e| e.into_inner())` instead of silently ignoring lock failures.

### Fixed
- **Memory leak** — `Gilrs::new()` was called on every version switch, spawning udev/inotify threads that accumulated (90+ zombie threads, 200+ MB growth). Now uses a single shared Gilrs instance across all device queries and capture sessions.
- **Double render** — Each version switch triggered `renderEnvironments()` twice due to localization labels being unnecessarily reloaded. Eliminated by preserving game-wide data across version resets.
- **Tauri listener race conditions** — `listen()` subscriptions used fire-and-forget `.then()` patterns that raced with re-renders, causing duplicate IPC subscriptions. Replaced with synchronous `await`.
- **Event listener cleanup** — Added page lifecycle system to the router; each page now exports a `cleanup()` function called before navigation to release Tauri event subscriptions.
- **Silent error swallowing** — 30+ `.catch(() => null)` blocks now log to the backend debug.log via centralized error handler.
- **Dashboard cards** — Cards now grow with content at any UI scale instead of showing scrollbars.
- **PID validation** — Wine helper SIGTERM now verifies the process via `/proc/{pid}/comm` before killing, preventing accidental termination of unrelated processes after PID reuse.

### Added
- **AppError type system** — Structured error enum replacing ad-hoc `Result<T, String>` with typed variants (Io, Network, Config, Validation, etc.) and automatic `From` conversions.
- **Shared HTTP client** — Global `http_client()` with connection pooling replacing 10 separate `reqwest::Client` instances.
- **Network offline detection** — Dashboard shows a warning banner when disconnected and auto-reloads data on reconnect.
- **Setup wizard improvements** — Back button, debounced path validation on keystroke, hint explaining disabled Continue button.
- **Accessibility** — `:focus-visible` styles, `aria-label` on navigation, `aria-current="page"`, `aria-live` on content area, `role="dialog"` and `role="alert"` on modals/notifications.
- **Debounce utility** — Reusable `debounce()` function with `flush()` and `cancel()` methods.
- **Unit tests** — 22 new tests for util.rs and config.rs (21 → 43 total).

### Changed
- **Architecture: environments.js** (5,921 lines) split into 9 focused modules with central state store (`getState`/`setState`/`resetState`).
- **Architecture: sc_config.rs** (4,691 lines) split into 6 submodules (versions, bindings, profiles, p4k, localization).
- **Architecture: installer.rs** (1,810 lines) split into 4 submodules (launch, install, repair).
- **Architecture: pages.css** (8,247 lines) split into 9 per-page stylesheets.
- **Destructive actions** — App reset now shows explicit "cannot be undone" warning.
- **Debug logs** — Replaced `console.log('[DEBUG]...')` with `debugLog()` backend logging.

### Security
- **Archive bomb protection** — `safe_unpack()` enforces 50 GB extraction size limit.
- **Environment variable blocklist** — Extended with Wine/Proton internals (WINEPREFIX, WINEARCH, etc.) and XDG paths.
- **Content Security Policy** — Added CSP to `tauri.conf.json` restricting scripts, styles, and image origins.
- **XSS audit** — Verified `escapeHtml()` is used consistently across all innerHTML assignments.

## [0.5.0] - 2026-04-08

### Added
- **Unified Settings Routing** — Star Citizen settings are now routed to the correct config file based on whether they have an in-game menu equivalent. Settings like VSync, Quality, Motion Blur, and Resolution write to `attributes.xml` (synced with the game), while engine-only tweaks (threads, shaders, view distance) stay in `USER.cfg`. Eliminates the flip-flop where `USER.cfg` would override in-game changes on every restart.
- **Bidirectional Sync** — Detects in-game settings changes after game exit and shows a conflict resolution UI (keep ours / accept in-game per setting).
- **Per-Setting Badge** — Each setting now shows a badge (SC/CFG) indicating where it is stored.
- **TSR Dropdown** — `r.TSR` expanded from toggle to 3-option dropdown (Off / TSR / DLSS) matching the in-game Upscaling attribute.
- **Monitor Detection Cache** — Monitor detection results are cached across page navigations with a manual refresh button (↻) for re-detection.

### Changed
- Settings tab renamed from "USER.cfg" to "Settings" / "Einstellungen".
- Automatic migration: overlapping settings removed from `USER.cfg` on first Apply.
- Binding editor modal widened from 440 px to 540 px.

### Fixed
- **Server Status Display** — Replaced fragile RSS keyword-matching with the structured cState JSON API (`index.json`), which provides explicit per-component status. Adds "Maintenance" as a new status type with blue indicator. Previously, maintenance windows were never detected because incident titles didn't match component keywords.
- **Monitor Detection Timeout** — CLI tools (`kscreen-doctor`, `gnome-monitor-config`, `wlr-randr`, `xrandr`) now have a 5-second timeout to prevent hangs in sandboxed environments. Falls back to Tauri's built-in monitor API when all CLI tools fail.

### Security
- Devtools disabled in production builds.
- Path traversal protection added to `sc_base_dir()` via `validate_version()`.
- Custom env var keys re-validated at launch time, not only on save.
- Unused `zip` dependency removed to reduce attack surface.
- `Mutex .lock().unwrap()` replaced with proper error propagation in dashboard.
- `wine.parent().unwrap()` replaced with fallible error handling.
- `escapeAttr()` centralized in `utils.js`, removing duplicate from `dashboard.js`.
- `cargo audit` step added to CI pipeline.

## [0.4.9] - 2026-04-06

### Added
- **Launcher Repair** — One-click repair for broken RSI Launcher installations. Renames the Wine prefix, guides through a fresh installation wizard, and automatically restores Star Citizen game data from the backup. Includes backup management with size display and cleanup option on the dashboard.

## [0.4.8] - 2026-04-06

### Added
- **Advanced Launch Options** — GPU-aware start options sourced from the LUG wiki: NVIDIA DLSS 4.0, Smooth Motion, G-Sync; AMD radv_zero_vram and RADV nogttspill fixes; `--in-process-gpu` for black/white launcher window; Vulkan Mailbox Mode; HDR WSI Layer; CPU Topology; GPU device filter for hybrid systems.
- **Gamescope integration** — Full Gamescope compositor support with resolution, HDR, cursor grab, and keyboard grab options.
- **GameMode support** — `gamemoderun` launch prefix toggle.
- **GPU auto-detection** — Automatically detects NVIDIA/AMD/Intel GPU and greys out irrelevant options.

### Changed
- **Launch page redesign** — Compact launch bar replaces the large play button. Options organized in a collapsible 3-column card grid with active-option badges. Log output gets remaining space via flex-grow.

## [0.4.7] - 2026-03-30

### Fixed
- **Environments freeze on HOTFIX tab** — The page skeleton no longer blocks all interaction during loading. The version selector is rendered immediately from already-loaded data, and version-tab clicks are handled even while content is still fetching.
- **Copy modal invisible** — The Data.p4k copy progress modal was being added to the DOM but never shown because the required `.show` CSS class was missing from `modal-overlay`.
- **Spurious "No P4K" error on HOTFIX** — `get_profile_bindings` now returns empty bindings gracefully when a version has no `Data.p4k` (e.g. a freshly created empty environment with a previously saved profile), instead of propagating an error and logging noise on every page load.
- **Extra skeleton flash after version switch** — The localization-labels background callback no longer triggers a full re-render when there are no bindings to display with the new labels.
- **Unsaved USER.cfg changes silently discarded** — Version-card click listeners attached during the skeleton loading phase now include the unsaved-changes confirmation dialog, matching the behavior of the full post-render listeners.
- **Panic on malformed master bindings** — `get_profile_bindings` now returns a clean error instead of panicking when `defaultprofile.xml` in `Data.p4k` parses to zero profiles.

### Changed
- **Redundant double data-loading removed** — The version card click handler no longer pre-loads all data before calling `renderEnvironments`; the render function handles the load itself, halving the number of backend calls per tab switch.
- **Profile-tab switches are now instant** — Switching between Profile / UserCfg / Localization / Storage tabs uses `rerenderFromState()` (synchronous, no skeleton, no backend calls) instead of a full async `renderEnvironments`.
- **Log noise reduced** — File logger (`debug.log`) is now at Info level. Terminal logger suppresses `reqwest::connect`, `reqwest::async_impl::client`, `gilrs_core`, and `gilrs::gamepad` debug spam while preserving warn/error output from all modules. Binding-capture `[CAPTURE]` messages downgraded to trace.
- **`detect_sc_versions` debug logging removed** — The function previously emitted 9+ lines per call on every page render; all intermediate debug lines removed.

### Added
- **`penguin-citizen-helper.exe` documented** — `CONTRIBUTING.md` now explains what the Wine DirectInput helper is, why it must be committed to the repository (CI cannot cross-compile it), and how to rebuild it after changes to `dinput_helper.c`. `README.md` mentions the helper in the Controller & Bindings feature description. The release workflow (`release.yml`) now fails fast with a clear message if the binary is missing.

## [0.4.6] - 2026-03-28

### Added
- **Mouse Binding Dialog** — Dedicated static-selection dialog for mouse inputs instead of live capture. Clicking a Mouse column cell opens a 3-column dialog (Axes / Scroll Wheels / Buttons) with all 11 SC-compatible mouse inputs. Save/Reset/Cancel work via the same Tauri commands as the existing binding editor.

### Fixed
- Tuning button (^) no longer appears on mouse axis bindings (mouse devices have no tuning data in SC profiles).

## [0.4.5] - 2026-03-27

## [0.4.0] - 2026-03-18

### Added
- **Internationalization (i18n)** - Full localization system using i18next with English and German support. All ~880 UI strings across the app are now translatable.
- **Language Selector** - New dropdown in Settings to switch the UI language instantly. Supports "Auto (System)" detection and manual override.
- **System Locale Detection** - New `get_system_locale` Rust command reads LANGUAGE/LC_MESSAGES/LANG environment variables to auto-detect the user's preferred language.
- **Translation Guide** - New `TRANSLATING.md` with step-by-step instructions for community translators. Weblate-compatible JSON format.
- **Locale Files** - 10 namespace files per language (common, dashboard, launch, installation, runners, environments, settings, setup, about, dialogs) in `src/locales/{lang}/`.

### Changed
- Static HTML elements (sidebar navigation, window buttons) now use `data-i18n` attributes for translation at startup.
- Module-level constants with UI strings (`LAUNCH_OPTIONS`, `CHECK_ITEMS`, `INSTALL_PHASES`, `QUALITY_LEVELS`, `SHADER_LEVELS`) converted to functions for deferred translation resolution.
- USER.cfg dropdown labels (Window Mode, Renderer, SSDO, Motion Blur) are now translatable via locale keys.
- `AppConfig` extended with optional `language` field (backward-compatible via serde default).

## [0.3.6] - 2026-03-17

### Fixed
- AppImage-safe folder opening using D-Bus XDG Portal with fallback to xdg-open.
- Browser launch in new window mode to prevent blocking the main app.

## [0.3.5] - 2026-03-16

### Fixed
- Set CLOEXEC on all inherited fds (3-1023) at startup, not just fd 1023, to prevent any child process from keeping the AppImage FUSE mount busy.
- Use `_exit()` instead of `exit()` to bypass GTK/WebKitGTK atexit handlers that can deadlock during shutdown.

## [0.3.4] - 2026-03-16

### Fixed
- AppImage FUSE keepalive fd marked CLOEXEC at startup so child processes (wine, wineserver) never inherit it, ensuring clean exit.

## [0.3.3] - 2026-03-16

### Fixed
- UI scale slider now uses pixel-based font sizing instead of percentage, fixing the bug where 90% made the UI larger instead of smaller.
- All CSS font sizes converted from px to rem so UI scale setting affects all text uniformly.
- Removed hard 1280x900 window size clamp that prevented saving larger window sizes; now clamps only to monitor bounds.
- XWayland/AppImage font size compensation so that 100% UI scale matches native Wayland appearance.
- AppImage process no longer lingers after closing the window (close fd 1023 to signal the FUSE daemon).
- Clean shutdown of all child processes (game, wineserver) when the app is closed.

## [0.3.1] - 2026-03-15

### Added
- Integrated automated screenshot bot for website and documentation assets.
- New Rust command for system-level window capture supporting multiple Linux backends (KDE, GNOME, Wayland).

### Fixed
- Improved external link robustness in AppImage builds via D-Bus XDG Portal escape.
- Removed various compiler warnings and deprecated API usage in the backend.

## [0.3.0] - 2026-03-15

### Added
- Robust external link handling for AppImage via D-Bus XDG Desktop Portal escape.

### Changed
- Refactored `openUrl` to a custom Rust-based `open_browser` command for increased reliability in sandboxed environments.
- Version bump to v0.3.0.

## [0.2.6] - 2026-03-14

### Fixed
- Built-in `xdg-open` handling in AppImage.

## [0.2.4] - 2026-03-14

### Fixed
- **RSI Launcher in AppImage** - Fixed RSI Launcher window not appearing in AppImage builds by setting LD_LIBRARY_PATH with system paths first for Vulkan, and adding XDG_RUNTIME_DIR fallback for X11/Wayland connections

### Changed
- Version bump to v0.2.4

## [0.2.1] - 2026-03-12

### Changed
- Version bump to v0.2.1

## [0.2.0] - 2026-03-11

### Added
- **Multi-Device Bindings** - New "+" button on keybindings to add bindings for additional devices (e.g., add a joystick binding alongside an existing keyboard binding)
- **Auto-Select New Profile** - Newly created profiles are now immediately set as the active profile

### Fixed
- **Binding Editor Dialog** - Fixed invisible binding editor modal (missing `.show` class for CSS opacity transition)
- **Remove Binding** - Removing a binding no longer deletes all bindings for that action; only the specific device binding is removed
- **Version Selector Highlight** - Active version card now uses a visible cyan accent instead of blending into the background

### Changed
- **Device Reordering** - Swap logic now operates on profile backups instead of live SC files, scoped by device type
- **Version Selector** - Improved empty state detection

## [0.1.9] - 2026-03-08

### Added
- **Environment Management** - Renamed "Profiles" page to "Environments" to better reflect its role in managing game versions, storage, and settings
- **Empty State UI** - New setup screen for missing versions with options to "Create Folder", "Symlink Data.p4k" (space-saving), or "Copy Data.p4k"
- **Git-style Profile Actions** - Added "Update Profile" (save current game files back to profile) and "Revert" (discard local game changes) buttons to the active profile header
- **Environment Deletion** - Safe deletion of Star Citizen version folders with safety whitelist

### Fixed
- **Profile Metadata Error** - Fixed path logic in profile update command
- **Character File Backup** - Profile updates now correctly include `.chf` character files
- **UI Consistency** - Segmented control styling for version selector and underlined tabs for better visual hierarchy

## [0.1.8] - 2026-03-07

### Changed
- **Data.p4k Copy Buffer** - Increased from 1MB to 8MB for faster copy speeds on SSDs

### Added
- **Data.p4k Copy Progress Modal** - Shows progress, speed, and ETA during copy operation

### Fixed
- Improved UI padding for profile cards and footer

## [0.1.7] - 2026-03-05

### Changed
- **Unified Binding System** - Merged Controller tab into Profiles; bindings are now managed directly within saved profiles
- **Import from Version** - Non-destructive import that creates a saved profile instead of overwriting SC files
- **Profile Cards** - Wider card layout (340px min) so profile names are fully readable
- **Contextual Hints** - Dismissible guidance hints for profiles, bindings, and devices sections

### Added
- Profile-scoped binding commands (get/assign/remove bindings per profile)
- Cross-version profile import with saved profile selection
- Device name resolution in binding list via device map

### Removed
- Separate Controller tab and binding_database system
- Direct SC file overwrite on cross-version import

### Fixed
- Launch page log output formatting (no longer collapsed into single line)

## [0.1.6] - 2026-03-03

### Changed
- **Launch Page** - Separated Wayland into a dedicated experimental section with clearer documentation

### Fixed
- **Device Identity** - Corrected device identity resolution to properly match controllers using product name instead of instance numbers
- **Binding UI** - Improved binding display and interaction on the Controllers page

## [0.1.5] - 2026-03-02

### Fixed
- **Binding Export** - Fixed v_pitch and other bindings not appearing in exported actionmaps.xml when they didn't exist in the original SC bindings
- **Device Instance Mapping** - Fixed bindings being exported to wrong joystick instances by properly matching devices via product name and GUID

### Added
- **Device Reconciliation** - New "Reconcile Devices" button on Profiles page that syncs device instances with current SC actionmaps.xml configuration. This handles cases where device order changes (e.g., input-remapper changes joystick assignments)

## [0.1.4] - 2026-03-02

### Changed
- **Controllers Page** - Separated controller and binding management into a dedicated "Controllers" page accessible from the sidebar. The Profiles page now focuses on backups and USER.cfg settings only.

## [0.1.3] - 2026-02-22

### Added
- **Quick Install Detection** - Automatically detects existing RSI Launcher installations and offers Quick Install (skip RSI Launcher download) or Full Reinstall options
- **Launch Log Transfer** - Installation logs are now displayed on the Launch page when navigating from installation completion
- **Dynamic Runner Sources** - Installation page now dynamically loads runner sources from LUG-Helper and displays tabs based on configured sources
- **Loading State** - Added loading spinner while fetching available Wine runners

## [0.1.2] - 2026-02-21

### Added
- Version bump to v0.1.2

## [0.1.1] - 2026-02-21

### Added
- **Fractional Scaling Support** - Window size and position now adapt correctly when moving between monitors with different DPI scaling (e.g., 100% ↔ 150%)
- **Wine Runner Sources** - Added LUG Experimental to available Wine runner sources
- **Wine Shell** - New prefix tool to launch a Wine command prompt in a terminal
- **About Page** - New About page with version info, links, and credits

### Updated
- Screenshots for dashboard, launch, wine runners, profiles, and about pages
- Default Wine runner sources configuration

## [0.1.0] - 2026-02-20

### Added
- **Command Center** - Live dashboard with RSI news, server status, and community funding stats
- **Installation Wizard** - System compatibility check, automated Wine prefix setup, and RSI Launcher installation
- **Launch Manager** - One-click launch with configurable performance options (ESync, FSync, DXVK Async, Wayland, HDR, FSR, MangoHUD)
- **Wine Runner Management** - Download and manage Wine/Proton runners from multiple community sources (LUG, Kron4ek, RawFox, Mactan)
- **DXVK Management** - Install and update DXVK versions with automatic DLL deployment
- **Profile Management** - Backup and restore Star Citizen profiles (actionmaps.xml, attributes.xml, USER.cfg)
- **Controller Configuration** - View connected devices, keybindings, and reorder joystick instances
- **USER.cfg Editor** - Visual editor for all Star Citizen graphics, performance, and quality settings
- **Localization** - Install community translations with one click, with automatic update detection
- **Prefix Tools** - Winecfg, DPI scaling, PowerShell installation via winetricks
- **Multi-version Support** - Manage LIVE, PTU, EPTU, and other Star Citizen channels

[0.5.4]: https://github.com/TomRhodan/penguin-citizen/compare/v0.5.3-0...v0.5.4-0
[0.5.3]: https://github.com/TomRhodan/penguin-citizen/compare/v0.5.2-0...v0.5.3-0
[0.5.2]: https://github.com/TomRhodan/penguin-citizen/compare/v0.5.1-0...v0.5.2-0
[0.5.1]: https://github.com/TomRhodan/penguin-citizen/compare/v0.5.0-2...v0.5.1
[0.5.0]: https://github.com/TomRhodan/penguin-citizen/compare/v0.4.9-0...v0.5.0-2
[0.4.9]: https://github.com/TomRhodan/penguin-citizen/compare/v0.4.8-0...v0.4.9-0
[0.4.8]: https://github.com/TomRhodan/penguin-citizen/compare/v0.4.7-1...v0.4.8-0
[0.4.7]: https://github.com/TomRhodan/penguin-citizen/compare/v0.4.6...v0.4.7-1
[0.4.6]: https://github.com/TomRhodan/penguin-citizen/compare/v0.4.5...v0.4.6
[0.4.5]: https://github.com/TomRhodan/penguin-citizen/compare/v0.4.0...v0.4.5
[0.4.0]: https://github.com/TomRhodan/penguin-citizen/compare/v0.3.6...v0.4.0
[0.3.6]: https://github.com/TomRhodan/penguin-citizen/compare/v0.3.5...v0.3.6
[0.3.5]: https://github.com/TomRhodan/penguin-citizen/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/TomRhodan/penguin-citizen/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/TomRhodan/penguin-citizen/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/TomRhodan/penguin-citizen/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/TomRhodan/penguin-citizen/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/TomRhodan/penguin-citizen/compare/v0.2.6...v0.3.0
[0.2.6]: https://github.com/TomRhodan/penguin-citizen/compare/v0.2.4...v0.2.6
[0.2.4]: https://github.com/TomRhodan/penguin-citizen/compare/v0.2.1...v0.2.4
[0.2.1]: https://github.com/TomRhodan/penguin-citizen/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/TomRhodan/penguin-citizen/compare/v0.1.9...v0.2.0
[0.1.9]: https://github.com/TomRhodan/penguin-citizen/compare/v0.1.8...v0.1.9
[0.1.8]: https://github.com/TomRhodan/penguin-citizen/compare/v0.1.7...v0.1.8
[0.1.7]: https://github.com/TomRhodan/penguin-citizen/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/TomRhodan/penguin-citizen/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/TomRhodan/penguin-citizen/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/TomRhodan/penguin-citizen/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/TomRhodan/penguin-citizen/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/TomRhodan/penguin-citizen/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/TomRhodan/penguin-citizen/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/TomRhodan/penguin-citizen/releases/tag/v0.1.0
