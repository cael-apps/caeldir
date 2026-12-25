# CaelDir

**A fast, single-binary offline disk usage & directory tree analyzer for Windows and Linux written in Rust.**

> **Status:** Wave 0 repository preparation — baseline hygiene, icon assets, CI workflows, and synthetic test fixture generators are in place; application crate implementation arrives in Wave 1.

Inspect folder sizes, deeply nested directory trees, and disk usage distributions locally with zero Electron or Node.js runtime overhead.

## Highlights

- **Single Portable Binary:** Pure Rust backend (`cael-core`, `cael-shell`, `cael-ui` via `tao`/`wry`) using WebView2 on Windows and WebKitGTK 4.1 on Linux, with zero Node.js or Electron overhead.
- **100% Offline & Zero Telemetry:** No analytics, crash reporters, or automatic/startup network requests.
- **Safe Tree Traversal:** Designed for large, deeply nested directories, junctions, symlink loops, and hostile filenames without infinite recursion or accidental traversal across reparse boundaries.
- **Calm, Accessible Desktop UI:** Light, Dark, and OS-synced themes across 12 built-in WCAG 2.1 AA palettes, keyboard-first navigation, and full Forced Colors support.

## Security Model

Scanning arbitrary directories and downloaded archives treats filesystem metadata and names as untrusted input:

1. **UNC & Device Path Blocking:** UNC network shares (`\\server\share\...`, `//server/share/...`), raw device paths (`\\?\GLOBALROOT\...`, `\\.\...`), and NTFS Alternate Data Stream colons are blocked before filesystem canonicalization.
2. **Symlink & Reparse Boundary Confinement:** Directory walks detect and avoid following symlinks, NTFS junctions, and untrusted reparse points so symlink loops (`a -> b -> a`) and root-escape links (`escape -> ../..`) cannot cause infinite traversal or unintended reads outside the target root.
3. **BiDi & Output Escaping:** Filenames and diagnostic details strip Unicode bidirectional (BiDi) control characters and escape HTML/JS/CSS outputs before rendering.
4. **Strict CSP with Per-Render Nonce:** Every WebView render uses a fresh 128-bit cryptographic nonce (`default-src 'none'; script-src 'nonce-...'`).
5. **Owner-Only Single-Instance IPC:** Windows named pipes enforce `PIPE_REJECT_REMOTE_CLIENTS` and current-user SID checks; Linux Unix domain sockets live under `$XDG_RUNTIME_DIR` with `0600` permissions.

## Installation & Usage

### Windows

Portable binary (`caeldir-windows-x64.exe` / `caeldir-windows-arm64.exe`) and Winget package (once published):

```powershell
winget install Cael.CaelDir
```

```powershell
caeldir.exe C:\path\to\folder
```

### Linux

Packages (`.deb`, `.rpm`) and portable `.tar.gz` archives for `x64` and `arm64`:

```bash
caeldir /path/to/folder
```

### Data Locations

- Settings & recent paths: `%APPDATA%\Cael\CaelDir\config.toml` (Windows) / `~/.config/cael/caeldir/config.toml` (Linux)
- Custom themes & CSS overrides: `%APPDATA%\Cael\CaelDir\themes\*.css` and `custom.css` (Windows) / `~/.config/cael/caeldir/themes/*.css` and `custom.css` (Linux)
- WebView profile cache: `%LOCALAPPDATA%\Cael\CaelDir\WebView2` (Windows) / `~/.local/share/cael/caeldir/WebKit` (Linux)

## Building from Source

### Windows

**Requirements:** Windows 10/11 (`x86_64-pc-windows-msvc` or `aarch64-pc-windows-msvc`), stable Rust toolchain, Visual Studio 2022 C++ Build Tools (including `rc.exe`), and Microsoft Edge WebView2 Runtime.

```powershell
Set-Location C:\path\to\caeldir
powershell -ExecutionPolicy Bypass -File scripts\setup-local.ps1
powershell -ExecutionPolicy Bypass -File scripts\build-icon-source.ps1
powershell -ExecutionPolicy Bypass -File scripts\generate-icon.ps1 -EmitLinuxPng
powershell -ExecutionPolicy Bypass -File scripts\generate-fixtures.ps1
```

Once application sources are added (`Cargo.toml`):

```powershell
Set-Location C:\path\to\caeldir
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

## Privacy Policy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

- **Zero telemetry:** CaelDir collects no analytics, usage metrics, crash reports, or personal data. All preferences and local history remain on your device.
- **User-initiated network requests only:** Clicking **Check for Updates…** in the **About** dialog sends a single HTTPS request to the GitHub Releases API (`https://api.github.com/repos/cael-apps/caeldir/releases/latest`) to check the latest tag.

## Code Signing Policy

Official release binaries are built exclusively via GitHub Actions from [https://github.com/cael-apps/caeldir](https://github.com/cael-apps/caeldir) with SLSA build-provenance attestations.

### Team Roles

- **Committers and Reviewers:** Repository administrators of `cael-apps/caeldir` (`@vrabant`). All external pull requests are reviewed by a maintainer before merging.
- **Approvers:** Repository administrators of `cael-apps/caeldir` (`@vrabant`), responsible for approving release builds for signing.

All accounts with commit, review, or signing-approval privileges enforce two-factor authentication (2FA).

## License

MIT License — see [LICENSE](LICENSE).
