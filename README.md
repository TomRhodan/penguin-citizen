<p align="center">
  <img src="docs/penguin-citizen.de/assets/logo-hero.png" alt="Penguin Citizen" width="400">
</p>

<h1 align="center">Penguin Citizen</h1>

<p align="center">
  A Linux management tool for Star Citizen.<br>
  Install, configure, and launch Star Citizen with Wine/Proton - no terminal required.
</p>

<p align="center">
  Built with <a href="https://tauri.app/">Tauri 2</a> and vanilla JavaScript.
  <br>
  <strong>Version 0.6.1</strong>
</p>

---

## Screenshots

<p align="center">
  <img src="docs/penguin-citizen.de/assets/screenshots/play.png" alt="Play" width="720"><br>
  <em>Play - Launch profile, readiness check, news and server status on one page</em>
</p>

<details>
<summary>More screenshots</summary>

<br>

<p align="center">
  <img src="docs/penguin-citizen.de/assets/screenshots/launch-options.png" alt="Launch options" width="720"><br>
  <em>Launch options - Performance and display options per launch profile (ESync, FSync, Wayland, HDR, FSR, Gamescope)</em>
</p>

<p align="center">
  <img src="docs/penguin-citizen.de/assets/screenshots/game-versions.png" alt="Game versions" width="720"><br>
  <em>Game versions - Key bindings, graphics, backups and language for LIVE, PTU and the other channels</em>
</p>

<p align="center">
  <img src="docs/penguin-citizen.de/assets/screenshots/graphics-settings.png" alt="Graphics & performance" width="720"><br>
  <em>Graphics & performance - Visual editor for USER.cfg</em>
</p>

<p align="center">
  <img src="docs/penguin-citizen.de/assets/screenshots/wine-runners.png" alt="Wine & DXVK" width="720"><br>
  <em>Wine & DXVK - Download runners, manage DXVK and the Wine prefix tools</em>
</p>

<p align="center">
  <img src="docs/penguin-citizen.de/assets/screenshots/help.png" alt="Help & diagnostics" width="720"><br>
  <em>Help & diagnostics - System check with fixes, shader cache, repair and display diagnostics</em>
</p>

<p align="center">
  <img src="docs/penguin-citizen.de/assets/screenshots/settings-cockpit.png" alt="Tablet & Cockpit" width="720"><br>
  <em>Tablet & Cockpit - Pair a tablet or phone for live game data and one-tap game actions</em>
</p>

<p align="center">
  <img src="docs/penguin-citizen.de/assets/screenshots/localization.png" alt="Language" width="720"><br>
  <em>Language - Install community translations with one click</em>
</p>

<p align="center">
  <img src="docs/penguin-citizen.de/assets/screenshots/installation.png" alt="Setup" width="720"><br>
  <em>Setup - Guided Wine prefix setup and RSI Launcher download</em>
</p>

<p align="center">
  <img src="docs/penguin-citizen.de/assets/screenshots/about.png" alt="About" width="720"><br>
  <em>About - Version info, links, and community credits</em>
</p>

</details>

## Features

- **Play** - One start page: pick a launch profile, see whether everything is ready (game, runner, translation, shader cache, servers) and jump straight to the fix. RSI and LUG news, server status and community stats sit alongside.
- **Tablet & Cockpit** - Live game data and one-tap game actions on a tablet or phone in your home network, paired by QR code, plus a Cockpit window on the desktop. Uses Star Citizen's game telemetry; switched per launch profile.
- **Launch Profiles** - Named launch setups with their own runner, DXVK and launch options (ESync, FSync, DXVK Async, Wayland, HDR, FSR, Gamescope, MangoHUD).
- **Game Versions** - LIVE, PTU, EPTU, TECH-PREVIEW and HOTFIX from a single interface, with backups of your game settings that you write back to the game when you choose.
- **Key Bindings & Controllers** - View connected devices and bindings, reorder joystick instances, and tune axes. Axis detection uses a small bundled Windows helper (`penguin-citizen-helper.exe`) that runs inside Wine to query DirectInput -- this is the only reliable way to read raw axis data from joysticks on Linux/Wine.
- **Graphics & Performance** - Visual editor for all Star Citizen graphics, performance, and quality settings in USER.cfg.
- **Wine & DXVK** - Download and manage Wine/Proton runners from multiple sources (LUG, Kron4ek, RawFox, Mactan) or use the ones already on your system; install and update DXVK; Winecfg, DPI scaling, PowerShell and Winetricks for the prefix.
- **Language** - Install community translations with one click, with automatic update detection and optional blueprint markers on missions.
- **Help & Diagnostics** - System check with one-click fixes, shader cache, repair and display diagnostics in one place.

## Installation

### Arch Linux / Manjaro / EndeavourOS / CachyOS (AUR)

Penguin Citizen is available on the AUR as [`penguin-citizen-bin`](https://aur.archlinux.org/packages/penguin-citizen-bin) (extracts the official `.deb` from GitHub releases).

```bash
# With an AUR helper like yay or paru:
yay -S penguin-citizen-bin

# Or manually:
git clone https://aur.archlinux.org/penguin-citizen-bin.git
cd penguin-citizen-bin
makepkg -si
```

### Download from Releases

Pre-built packages are available on the [GitHub Releases](https://github.com/TomRhodan/penguin-citizen/releases) page. Download the package that matches your distribution.

#### Debian / Ubuntu / Linux Mint (.deb)

```bash
# Download the .deb file from the latest release, then install it:
sudo dpkg -i penguin-citizen_*.deb

# If there are missing dependencies, fix them with:
sudo apt install -f
```

#### AppImage (any distribution)

The AppImage is a portable executable that works on any Linux distribution without installation.

```bash
# Download the .AppImage file from the latest release, then make it executable:
chmod +x Penguin-Citizen_*.AppImage

# Run it:
./Penguin-Citizen_*.AppImage
```

## Usage

### First Run

1. Launch Penguin Citizen.
2. **Setup** guides you through the system check, the installation directory and installing the RSI Launcher.
3. After that the app opens on **Play**.

### Launching Star Citizen

- On **Play**, pick a launch profile and click **Launch Star Citizen**. The readiness list shows anything that still needs attention, with a link to the fix.
- Tune runner, DXVK and performance options on the **Launch options** tab and save them to the launch profile.

### Game Versions & Configuration

- **Game versions** has a tab each for key bindings, graphics & performance, backups, language, disk space and comparing with the game.
- Changes go to a backup first; **Write to game** puts them into the game files.

### Wine & DXVK

- Download and switch runners, manage DXVK and use the prefix tools on **Wine & DXVK**.
- Problems? **Help & diagnostics** has the system check, shader cache and repair.

The full user handbook is at [penguincitizen.de](https://penguincitizen.de/en/handbook/index.html).

## Documentation

The Rust backend is fully documented. You can generate and browse the API documentation locally:

```bash
cargo doc --no-deps --open
```

## Contributing

Contributions are welcome! Please read our [Contributing Guide](CONTRIBUTING.md) for details on the development setup and code style. This project follows the [Contributor Covenant Code of Conduct](CODE_OF_CONDUCT.md).

## Credits

- [LUG Helper](https://github.com/starcitizen-lug/lug-helper) - Star Citizen LUG Helper script
- [luftwerft.com](https://luftwerft.com) - SC Launcher Configurator
- [Star Citizen LUG Wiki](https://wiki.starcitizen-lug.org/) - Community knowledge base

Star Citizen is a registered trademark of Cloud Imperium Games Corporation. Penguin Citizen is not affiliated with or endorsed by Cloud Imperium Games.

## License

This project is licensed under the [GNU General Public License v3.0](LICENSE).

Copyright (C) 2024-2026 TomRhodan <tomrhodan@gmail.com>
