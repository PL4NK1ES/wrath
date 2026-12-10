# W// WRATH — Unified Linux Game Launcher

**Wrath** is a fast, lightweight, open-source Linux game launcher built with **Tauri v2**, **Rust**, and **Svelte 5**. It unifies your **Steam**, **Epic Games**, and **local PC / DRM-free `.exe`** libraries onto an interactive 60 FPS starry constellation canvas.

## Features

- **60 FPS Constellation Canvas & Grid View:** Pan and zoom across your entire game library with a live radar minimap, or toggle to a classic responsive grid.
- **Multi-Store Library & Drive Auto-Discovery:** Syncs owned and installed titles from Steam (Web API + local `.acf` manifests), Epic Games (`legendary`), secondary drives (`/mnt`, `/media`, `/run/media`), and manually added `.exe` / `.AppImage` / native binaries.
- **Native Background Downloads & Speed Graph:** Passwordless Steam QR-code installs (`DepotDownloader`) and Epic Games installs (`legendary`) with real-time kernel network `MB/s` speed tracking, peak speed bar chart, live ETA countdown, and Pause / Resume / Cancel controls.
- **Game Detail Showcase Drawer:** Hero banners, game logos, descriptions, genres, playtime tracking, ProtonDB quick links, **GameMode** & **MangoHud** toggles, custom launch arguments, and **animated custom covers/heroes** (`.gif`, `.webp`, `.mp4`, `.webm`, `.png`, `.jpg`).
- **Steam Achievement Tracker with Rarity Tabs:** Live achievement progress bar, interactive icon spotlight, and difficulty filtering (**All**, **Easy**, **Medium**, **Hard**) powered by global unlock percentages.
- **2D HSV Color Studio & First-Run Wizard:** Customize Wrath's accent theme with automatic luminance text contrast, plus a 1-click CLI backend auto-installer for new users.

<details>
<summary>📸 Click to view preview screenshots</summary>
<br>

<img src="<img width="1920" height="1080" alt="Screenshot_20261209_191042" src="https://github.com/user-attachments/assets/684a0843-5c31-4cee-9497-4f2f040277d0" />" alt="Constellation Canvas" width="100%">
<img src="<img width="1920" height="1080" alt="Screenshot_20261209_191029" src="https://github.com/user-attachments/assets/2e09e852-a6c0-43b3-809c-28d9bc232c94" />" alt="2D Color Studio" width="100%">
<img src="<img width="1920" height="1080" alt="Screenshot_20261209_191008" src="https://github.com/user-attachments/assets/11f1c8b1-09ee-4e32-b0f1-3855e18d7876" />" alt="Downloads Center" width="100%">

</details>

## Keyboard Shortcuts

- **`/`** or **`Ctrl + F`** — Focus library search
- **`Esc`** — Close active modal or detail drawer
- **`F11`** — Toggle fullscreen

## Prerequisites (Linux)

- **Rust & Cargo** (`rustup`)
- **Bun** (or Node.js)
- **Tauri v2 Linux dependencies:** `webkit2gtk-4.1`, `gtk3`, `librsvg`, `libayatana-appindicator`
- **Game Backends (auto-installable inside Wrath's `SETTINGS -> Backends` tab):**
  - **`umu-run` (`umu-launcher`)** — **Required** for launching Windows games via Proton. *(Note: Plain `wine` is unsupported and will throw prefix/runtime errors.)*
  - `depotdownloader` (for native Steam downloads)
  - `legendary` (for Epic Games library & downloads)

## Build & Run from Source

```bash
# Install frontend dependencies
bun install

# Run in development mode
bunx --bun tauri dev

# Build standalone release binary
bunx --bun tauri build --no-bundle
```

The compiled release binary will be output to `src-tauri/target/release/unified-launcher`.

## License

Released under the [MIT License](LICENSE).

## Known Limitations & Contributions

- **Third-Party Launchers (Rockstar Games Launcher, EA App, Ubisoft Connect):** Titles that enforce secondary online entitlement checks (such as *Grand Theft Auto IV: The Complete Edition*) currently cannot run purely standalone without their third-party launcher or Steam runtime (`🧩 3rd-Party DRM` toggle). **Pull requests and contributions from the community to improve standalone compatibility for Rockstar/third-party DRM titles are greatly appreciated!**
