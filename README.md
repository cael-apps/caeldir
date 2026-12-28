# CaelDIR

**A fast, single-binary offline disk usage analyzer with interactive treemap, expandable folder tree, and extension breakdown for Windows and Linux written in Rust.**

Inspect folder sizes, deeply nested directory trees, and disk usage distributions locally with zero Electron or Node.js runtime overhead.

## Screenshots

| Light Mode | Dark Mode |
| --- | --- |
| ![CaelDIR Light](docs/screenshots/light.png) | ![CaelDIR Dark](docs/screenshots/dark.png) |

## Highlights

- **Single Portable Binary:** Pure Rust backend (`cael-core`, `cael-shell`, `cael-ui` via `tao`/`wry`) using WebView2 on Windows and WebKitGTK 4.1 on Linux, with zero Node.js or Electron overhead.
- **100% Offline & Zero Telemetry:** No analytics, crash reporters, or automatic/startup network requests.
- **Safe Tree Traversal:** Parallel confined scanner with strict `symlink_metadata` + Windows reparse-tag boundary enforcement so symlink loops (`a -> b -> a`), directory junctions, and root-escape links (`escape -> ../..`) are recorded as skipped links and never traversed.
- **Interactive Visualization & Breakdown:** Normalized squarified treemap synchronized with a sortable directory table, breadcrumb navigation, extension breakdown sidebar, and filter bar (name, extension, minimum size).
- **Calm, Accessible Desktop UI:** Light, Dark, and OS-synced themes across 12 built-in WCAG 2.1 AA palettes with hardened dual-directory drop-in `themes/*.css` support (**Open Themes Folder**, **Export Current Theme…**, **Reload Themes**), offline bundled **Atkinson Hyperlegible Next** & **Atkinson Hyperlegible Mono** variable fonts (SIL OFL 1.1) plus drop-in `fonts/`, locale-aware alphabetical **Preferences** categories & Language/Theme/Font pickers (`Intl.Collator`), keyboard-first navigation, Boost UI Contrast, and full Forced Colors support.
- **Built-In Localization & RTL Support:** Powered by `cael-kit` with 66 embedded locales (59 full base locales + 7 sparse regional deltas, excluding `ru` and `he`), RTL chrome mirroring (`ar`, `fa`, `ur`), OS locale auto-detection, live language switching without restarting, and drop-in user translation catalogs.

## Security Model

Scanning arbitrary directories and downloaded archives treats filesystem metadata and names as untrusted input:

1. **UNC & Device Path Blocking:** UNC network shares (`\\server\share\...`, `//server/share/...`), raw device paths (`\\?\GLOBALROOT\...`, `\\.\...`), and NTFS Alternate Data Stream colons are blocked before filesystem canonicalization.
2. **Symlink & Reparse Boundary Confinement:** Directory walks detect and avoid following symlinks, NTFS junctions, and untrusted reparse points so symlink loops and root-escape links cannot cause infinite traversal or unintended reads outside the target root. **Reveal in File Manager** re-validates containment inside the scanned canonical root and blocks skipped links.
3. **BiDi & Output Escaping:** Filenames and diagnostic details strip Unicode bidirectional (BiDi) control characters for display and render via `textContent` / escaped outputs.
4. **Strict CSP with Per-Render Nonce:** Every WebView render uses a fresh 128-bit cryptographic nonce (`default-src 'none'; script-src 'nonce-...'`).
5. **Owner-Only Single-Instance IPC:** Windows named pipes enforce `PIPE_REJECT_REMOTE_CLIENTS` and current-user SID checks; Linux Unix domain sockets live under `$XDG_RUNTIME_DIR` with `0600` permissions.

## Installation & Usage

### Windows

Download `caeldir-windows-x64.exe` (or `caeldir-windows-arm64.exe`) from [GitHub Releases](https://github.com/cael-apps/caeldir/releases) and run directly, or install via Winget (once published):

```powershell
winget install Cael.CaelDIR
```

```powershell
caeldir.exe C:\path\to\folder
```

### Linux

Download packages or portable archives for `x64` and `arm64` from [GitHub Releases](https://github.com/cael-apps/caeldir/releases):

- **Debian / Ubuntu (`.deb`):** `sudo apt install ./caeldir-linux-x64.deb` (or `arm64`)
- **Fedora / RHEL / openSUSE (`.rpm`):** `sudo dnf install ./caeldir-linux-x64.rpm` (or `arm64`)
- **Portable archive (`.tar.gz`):** Ensure GTK 3, WebKitGTK 4.1, and Fontconfig are installed (`sudo apt install libgtk-3-0 libwebkit2gtk-4.1-0 fontconfig`), extract `caeldir-linux-x64.tar.gz` (or `caeldir-linux-arm64.tar.gz`), and run:

```bash
caeldir /path/to/folder
```

### CLI Options

- `-h`, `--help` — Print help and exit
- `-V`, `--version` — Print version and exit
- `--new-window` — Open a separate window instead of forwarding to an existing instance
- `--register` / `--unregister` — Register or remove the desktop application entry

### Localization & Custom Translations

CaelDIR embeds **66 built-in locales** (**59 full base locales + 7 sparse regional deltas**, explicitly excluding `ru` and `he`):

- **Americas & English:** `en-US` (base), `en-GB` (delta), `en-CA` (delta → `en-US`), `en-AU` (delta → `en-GB`), `es-ES`, `es-419` (delta), `fr-FR`, `fr-CA` (delta), `de-DE`, `de-CH` (delta), `pt-BR`, `pt-PT` (delta), `ht`
- **Europe:** `uk`, `pl`, `nl`, `it`, `fi`, `sv`, `nb`, `da`, `cs`, `tr`, `el`, `hu`, `ro`, `ca`, `sk`, `bg`, `hr`, `sr`, `sl`, `lt`, `lv`, `et`, `sq`, `is`, `eu`, `gl`
- **Middle East & Caucasus (RTL noted):** `ar` (RTL), `fa` (RTL), `ka`, `az`
- **Africa:** `sw`, `af`, `am`, `ha`, `yo`
- **Asia (RTL noted):** `ja`, `ko`, `zh-CN`, `zh-TW`, `hi`, `bn`, `ur` (RTL), `ta`, `te`, `mr`, `gu`, `pa`, `kk`, `id`, `ms`, `fil`, `vi`, `th`

Open **Preferences → Language** (`Ctrl+,`; **Preferences** sidebar categories and Language/Color Theme/Font pickers are sorted alphabetically for the active locale via `Intl.Collator`) to switch languages live without restarting (or leave **System Default** active to follow your OS locale), inspect any catalog load warnings, reload drop-in files, open your locales folder, or export a JSON template (`caeldir-en-US.json` or the active locale) as a starting point for a custom translation.

Place custom `<tag>.json` catalogs (named by canonical BCP 47 tag, e.g. `fr.json`) in either drop-in folder:

- **App-specific:** `%APPDATA%\Cael\CaelDIR\locales\` (Windows) / `~/.config/cael/caeldir/locales/` (Linux)
- **Shared publisher (all CaelApps):** `%APPDATA%\Cael\locales\` (Windows) / `~/.config/cael/locales/` (Linux)

All non-English built-in catalogs were initially AI-translated — native-speaker corrections are welcome via issues, pull requests, or local drop-in overrides; see [`locales/README.md`](locales/README.md).

### Data Locations

- Settings & recent paths: `%APPDATA%\Cael\CaelDIR\config.toml` (Windows) / `~/.config/cael/caeldir/config.toml` (Linux)
- Custom themes & CSS overrides: `%APPDATA%\Cael\CaelDIR\themes\*.css`, shared `%APPDATA%\Cael\themes\*.css`, and `custom.css` (Windows) / `~/.config/cael/caeldir/themes/*.css`, shared `~/.config/cael/themes/*.css`, and `custom.css` (Linux)
- Drop-in custom fonts (`.woff2`, `.ttf`, `.otf`): `%APPDATA%\Cael\CaelDIR\fonts\` and shared `%APPDATA%\Cael\fonts\` (Windows) / `~/.config/cael/caeldir/fonts/` and shared `~/.config/cael/fonts/` (Linux)
- Drop-in locale catalogs: `%APPDATA%\Cael\CaelDIR\locales\*.json` and shared `%APPDATA%\Cael\locales\*.json` (Windows) / `~/.config/cael/caeldir/locales/*.json` and shared `~/.config/cael/locales/*.json` (Linux)
- WebView profile cache: `%LOCALAPPDATA%\Cael\CaelDIR\WebView2` (Windows) / `~/.local/share/cael/caeldir/WebKit` (Linux)

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+O` | Choose Folder… |
| `Ctrl+R` / `F5` | Rescan active folder |
| `Ctrl+F` | Toggle and focus Filter bar |
| `Backspace` / `Alt+Up` | Go to parent folder |
| `Ctrl+K` | Command Palette (`>` commands, `@` themes, `#` extensions) |
| `Ctrl+,` | Preferences |
| `Ctrl+Shift+T` | Cycle theme mode (System / Light / Dark) |
| `Ctrl+Shift+P` | Toggle Always on Top |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Zoom In / Zoom Out / Reset Zoom |
| `F11` | Toggle Fullscreen |
| `F6` / `Shift+F6` | Cycle focus across panes |
| `Shift+F10` / `ContextMenu` | Open item context menu (Open, Copy Path, Reveal) |

## Building from Source

### Windows

**Requirements:** Windows 10/11 (`x86_64-pc-windows-msvc` or `aarch64-pc-windows-msvc`), stable Rust toolchain, Visual Studio 2022 C++ Build Tools (including `rc.exe`), and Microsoft Edge WebView2 Runtime.

```powershell
Set-Location C:\path\to\caeldir
powershell -ExecutionPolicy Bypass -File scripts\setup-local.ps1
powershell -ExecutionPolicy Bypass -File scripts\generate-fixtures.ps1
cargo test
cargo build --release
```

### Linux

**Requirements:** Stable Rust toolchain plus GTK 3, WebKitGTK 4.1, libsoup 3, pkg-config, and Fontconfig:

```bash
cd /path/to/caeldir
sudo apt update && sudo apt install -y libgtk-3-dev libwebkit2gtk-4.1-dev libsoup-3.0-dev pkg-config fontconfig
cargo test
cargo build --release
```

### Keeping `target/` Tidy

Run `python scripts/tidy_builds.py` after the last commit of a ticket or task to keep only the newest 4 dev builds and incremental caches and the newest 1 release build per package (`--look` previews, `--test` runs the self-tests). Do not run it while a build is active on Linux.

## Privacy Policy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

- **Zero telemetry:** CaelDIR collects no analytics, usage metrics, crash reports, or personal data. All preferences and local history remain on your device.
- **User-initiated network requests only:** Clicking **Check for Updates…** in the **About** dialog sends a single HTTPS request to the GitHub Releases API (`https://api.github.com/repos/cael-apps/caeldir/releases/latest`) to check the latest tag.

## Code Signing Policy

Official release binaries are built exclusively via GitHub Actions from [https://github.com/cael-apps/caeldir](https://github.com/cael-apps/caeldir) with SLSA build-provenance attestations.

### Team Roles

- **Committers and Reviewers:** Repository administrators of `cael-apps/caeldir` (`@vrabant`). All external pull requests are reviewed by a maintainer before merging.
- **Approvers:** Repository administrators of `cael-apps/caeldir` (`@vrabant`), responsible for approving release builds for signing.

All accounts with commit, review, or signing-approval privileges enforce two-factor authentication (2FA).

## License

MIT License — see [LICENSE](LICENSE). Third-party font and crate attributions — see [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
