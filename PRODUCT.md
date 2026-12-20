# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Star Citizen players on Linux, served in two tiers (confirmed 2026-12-20):

- **Everyday players and switchers from Windows.** They want the game to start and stay working. They do not know Wine, Proton, DXVK or environment variables, and should not have to.
- **Experienced Linux players.** They tune runners, DXVK, Gamescope, environment variables and USER.cfg cvars and want full control.

Everyday use is designed for the first tier. Expert options stay complete but live one level deeper ("Erweitert"), never removed.

Usage scene: a desktop or laptop, usually in the evening, the app open next to or before the game; often a second monitor, tablet or phone nearby for the Remote Deck / Cockpit.

## Product Purpose

Install, start, keep working and tune Star Citizen on Linux through Wine/Proton, without the player having to understand the compatibility stack. Success: the app opens, shows that everything is ready, and one click starts the game with the right settings; when something breaks, the app says what and offers the fix.

## Positioning

A Star-Citizen-specific Linux manager (not a generic launcher like Lutris/Heroic): it knows SC's channels (LIVE, PTU, EPTU, Tech-Preview, Hotfix), its files (`USER.cfg`, `attributes.xml`, `actionmaps.xml`, `Data.p4k`), keybindings and joysticks, localization packs, the LUG community runners, and drives a tablet/phone "Remote Deck" and Cockpit from SC telemetry.

## Operating Context

Daily loop: open app → check ready state → pick launch profile / channel → start → (optionally) tablet & cockpit while playing → game ends.
Occasional jobs: install SC (RSI Launcher), download/switch Wine runners and DXVK, back up and restore game settings and keybindings per channel, edit graphics settings (USER.cfg), manage languages, free disk space (shader cache, Data.p4k sharing between channels), troubleshoot after kernel/driver/game updates, pair a tablet.
Community context: LUG (Linux Users Group) wiki and runners are the reference.

## Capabilities and Constraints

- Tauri 2 desktop app on Linux; the UI is a WebKitGTK webview, frameless window with a custom titlebar. Vanilla JS, no framework, i18next with `de` and `en`.
- Rust backend owns all logic; the frontend calls `invoke` commands and listens to events. UI redesign must not change command contracts.
- Launch profiles (runner, launch options, env vars, per-profile tablet/cockpit switch) vs. per-channel settings backups (snapshots of `actionmaps.xml`, `attributes.xml`, `USER.cfg`) are different things and must be named distinctly.
- Remote Deck (LAN server, pairing, devices, proxy) and the Cockpit window, cockpit setup wizard, settings tabs App/Cockpit and the per-profile switch on the launch page were just shipped and must keep working.
- The telemetry passphrase is never shown or logged except behind a deliberate "Anzeigen".
- Real game launches from a dev build trigger EAC error 70003; release builds only.
- All visible text exists in `de` and `en`; German uses real umlauts.

## Brand Commitments

- Name "Penguin Citizen", spelled that way.
- Dark theme (binding).
- Logo use is not binding (may be reduced or repositioned).

## Evidence on Hand

- Website with screenshots: `docs/penguin-citizen.de/` (screenshots dated 2026-08, pre-Remote-Deck).
- UI/UX review: `docs/superpowers/reports/2026-12-20-ui-ux-review.md`.
- No user research, metrics or testimonials exist; do not invent any.

## Product Principles

1. **Ready, then go.** The first screen answers "can I play?" and starts the game in one click.
2. **Symptoms before switches.** Options are named after the problem they solve; the technical term follows in small print.
3. **One place per thing.** Each setting has exactly one home; other places link to it.
4. **Say where it is saved.** "Speichern" keeps it in the app; "Ins Spiel schreiben" changes Star Citizen's files. Nothing changes silently.
5. **Depth on demand.** Expert controls stay complete, one level down.
