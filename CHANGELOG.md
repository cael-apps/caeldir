# Changelog

All notable changes to CaelDIR will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.6.0] - 2026-12-29

### Changed
- **Standardized Toolbar Slots (`cael-kit v0.10.0`):** Updated `cael-core`, `cael-shell`, and `cael-ui` to `cael-kit v0.10.0` and migrated the toolbar to structured `standardActions` (`reload`, `sidebar`, `find`) and `secondaryActions` slots, moving the **Up** (`↑`) button after **Filter** and a `.tb-sep` divider.
- **Stable Theme Toggle Button (`cael-kit v0.10.0`):** Adopted the centered fixed-width (`84px`) `#btn-theme` button so cycling Light/Dark/System themes no longer shifts adjacent zoom controls.
- **UI Conformance Suite:** Updated `scripts/ci/cael_ui_conformance.py` and `ui-test/run_ui_test.py` with `assert_standard_toolbar` checks. Bumped app version to `0.6.0`.

### Added
- **Automated `cael-kit` Sync Workflow:** Added `.github/workflows/sync-cael-kit.yml` to receive `cael-kit-release` dispatches (and manual `workflow_dispatch`) via the shared `cael-apps/.github` reusable workflow.

## [0.5.0] - 2026-12-28

### Added
- **Configurable Light & Dark Accent Colors (`cael-kit v0.9.0`):** Updated `cael-core`, `cael-shell`, and `cael-ui` to `cael-kit v0.9.0` and standardized on the canonical **Light Accent** and **Dark Accent** swatch rows under **Preferences → Appearance** (`Theme Default`, 8 WCAG 2.1 AA–tuned presets, custom color picker + `#rrggbb` hex input, live preview, and non-blocking low-contrast warning) with 66-locale `common.prefs.accent.*` labels. Overrides `--accent`, `--accent-fg`, and `--bg-active` per theme mode before `custom.css` with strict server-side hex/preset sanitization. Bumped app version to `0.5.0`.

## [0.4.0] - 2026-12-28

### Changed
- **Standardized External Link Confirmation Dialog (Option A, `cael-kit v0.8.0`):** Updated `cael-core`, `cael-shell`, and `cael-ui` to `cael-kit v0.8.0` so external links in the About dialog show the exact BiDi-stripped destination URL with **Open in Browser**, **Copy Link** (with confirmation toast), and **Cancel**, plus URL hover tooltips on About links. Bumped app version to `0.4.0`.

## [0.3.0] - 2026-12-27

### Added
- **66-Locale Baseline (`cael-kit v0.7.0`):** Expanded built-in localization from 47 to **66 embedded locales** (**59 full base catalogs + 7 sparse regional deltas**, excluding `ru` and `he`), adding `bn`, `ur` (RTL), `fil`, `ms`, `ta`, `te`, `mr`, `gu`, `pa`, `sr`, `sl`, `lv`, `sq`, `ka`, `az`, `kk`, `is`, `eu`, and `gl`. Bumped app version to `0.3.0` and updated `cael-core`, `cael-shell`, and `cael-ui` to `cael-kit v0.7.0` (including updated CLDR plural rules, `tl` → `fil` alias, and 128 drop-in file cap).

### Fixed
- **Preferences Language Selector Sorting (`cael-kit v0.6.2`):** Bumped `cael-core`, `cael-shell`, and `cael-ui` to `cael-kit v0.6.2` so `#pref-language-select` options are sorted alphabetically after `System default` via `Intl.Collator`.

### Changed
- **UI Conformance Suite:** Updated `scripts/ci/check_locales.py`, `scripts/ci/cael_ui_conformance.py`, and `ui-test/run_ui_test.py` for 66 locales, `ur` RTL mirroring, and alphabetical Preferences category and language option ordering across `ar`, `ur`, and `de-CH` live switches.

## [0.2.1] - 2026-12-27

### Added
- **Tier 2 Playwright UI Conformance Suite (`scripts/ci/cael_ui_conformance.py`, `examples/emit_ui_shell.rs`, `ui-test/`):** Emits the real Rust-rendered HTML shell and verifies 47 locales, RTL/LTR isolation, CLDR plurals, 12 themes, Atkinson/custom font switching, treemap/table smoke flows, BiDi-safe warnings, focus traps, `forced-colors`, and `prefers-reduced-motion` in a deduplicated Forgejo `ui` job.
- **Manual Winget Publishing Workflow (`.github/workflows/winget.yml`):** Added `workflow_dispatch`-only Winget release workflow so pushing release tags never auto-submits Winget PRs.

### Fixed
- **Modal Focus Trap (`cael-kit v0.6.1`):** Updated `cael-core`, `cael-shell`, and `cael-ui` to `cael-kit v0.6.1` so `Tab`/`Shift+Tab` stay trapped inside `#palette-modal` and modals containing `tabindex="-1"` buttons.

### Added
- **Hardened Dual-Dir Theme Drop-Ins (`cael-kit v0.6.0`):** Added shared publisher `%APPDATA%\Cael\themes\*.css` / `~/.config/cael/themes/*.css` support (app-specific overrides shared), pre-open symlink/UNC/ADS/size/UTF-8 hardening, **Export Current Theme…**, and inline BiDi-stripped theme warning diagnostics in **Preferences → Appearance**.
- **Shared Atkinson Font System (`cael-kit v0.5.0`):** Switched default UI typography to **Atkinson Hyperlegible Next** and monospace typography to **Atkinson Hyperlegible Mono** (bundled offline variable `.woff2`, SIL OFL 1.1) with OS native fallback scripts immediately behind Atkinson. Added **UI Font** and **Monospace Font** pickers (lazy OS font enumeration), **Open Fonts Folder**, **Reload Fonts**, and basename-only BiDi-stripped load warnings in **Preferences → Appearance**, backed by hardened drop-in `fonts/` folders served via opaque `/cael/user-fonts/<id>` routes (`X-Content-Type-Options: nosniff`, `Cache-Control: no-store`). Added `THIRD_PARTY_LICENSES.md` and SIL OFL 1.1 attribution in **About**.
- **47-Locale Full Pack:** Expanded built-in localization from the 5-locale seed to **47 embedded locales** (**40 full base locales + 7 sparse regional deltas**: `en-GB`, `en-CA`, `en-AU`, `es-419`, `fr-CA`, `de-CH`, `pt-PT`; explicitly excluding `ru` and `he`), including Persian (`fa`) RTL chrome mirroring, African (`sw`, `af`, `am`, `ha`, `yo`), and Asian (`ja`, `ko`, `zh-CN`, `zh-TW`, `hi`, `id`, `vi`, `th`) packs, and bumped `cael-core`, `cael-shell`, and `cael-ui` to `cael-kit` `v0.4.0`.
- Localization support powered by `cael-kit` (`cael-core::i18n` and `cael-ui` `i18n.js`), embedding gzip-compressed catalogs at build time with lazy decompression.
- **Preferences → Language** (`Ctrl+,`) with OS locale auto-detection (`language = "system"` in `config.toml`), live language switching and RTL layout updates without restarting, **Reload Locales**, **Open Locales Folder**, and clean JSON template export (`caeldir-en-US.json` or the active locale).
- Drop-in user locale catalog loading from `%APPDATA%\Cael\CaelDIR\locales\` / `~/.config/cael/caeldir/locales/` and the shared publisher folder `%APPDATA%\Cael\locales\` / `~/.config/cael/locales/`, with strict UTF-8, JSON, BiDi, HTML, and size/count sanitization.
- Localized CLI `--help`, `--register`/`--unregister`, and unknown-option error output, plus in-app notice/confirmation dialogs.
- `scripts/ci/check_locales.py` catalog validation (`--self-test` and `--strict locales`) wired into GitHub Actions and Forgejo CI.

### Changed
- Upgraded `cael-core`, `cael-shell`, and `cael-ui` dependencies to `cael-kit` `v0.3.3` (toolbar/tab bar localization, alphabetical Preferences ordering, globe icon on **Preferences → Language**, auto-formatted plural counts, RTL popovers, `.sb-metrics` LTR isolation, and localized `Default` / `High Contrast` theme names via `CaelUI.themeDisplayName` / `CaelUI.orderThemes`).
- Localized `Default` and `High Contrast` theme names in Preferences and the Command Palette (keeping named palette themes and custom user `.css` themes verbatim), with `default` pinned first and remaining themes sorted via `Intl.Collator`.
- Fixed double-flipped RTL disclosure chevrons and isolated byte-size tokens (`KB`/`MB`/`GB`) in LTR across the table, extensions panel, treemap summary, and status bar.

## [0.1.0] - 2026-12-25

### Added
- Initial **CaelDIR** release built on `cael-kit` `v0.2.2`: single-binary offline disk usage analyzer with interactive treemap, expandable folder tree, and extension breakdown for Windows (`x64`/`ARM64`) and Linux (`x64`/`ARM64`).
- Parallel confined directory scanner with strict pre-open UNC/device/NTFS-ADS validation, non-traversal of symlinks and untrusted Windows reparse points, Windows long-path (`> MAX_PATH`) support, `AtomicU64` scan-generation cancellation, flat arena tree with iterative post-order aggregation, and per-extension breakdown.
- Pure-Rust `O(N)` squarified treemap layout with `"Other (K items)"` aggregation for small tails.
- Expandable hierarchical tree view in the directory results table backed by iterative DFS projection (`DirQuery.expanded_ids`, capped at 10,000, never expanding `SkippedLink` entries) with `24×24` SVG chevron disclosures, keyboard navigation (`ArrowRight`, `ArrowLeft`, `Enter`, `Space`), **Collapse All Folders**, and immediate clear of previous scan results upon starting a new scan.
- Accessible zero-build vanilla JS/CSS UI with breadcrumb navigation, CaelMark-standardized toolbar/menus (`File`, `Edit`, `View`, `Commands`, `About`), zoom controls (`50%`–`250%`), theme mode toggle, Always-on-Top pushpin, standardized status bar, synchronized treemap tiles, extensions sidebar, filter bar (`Ctrl+F`), Command Palette (`Ctrl+K`), Preferences (`Ctrl+,`), standardized About modal with linked `MIT License`, opt-in throttled **Check for Updates…** (in-flight guard + 5 min success / 60 s error cache + 30 s UI cooldown), and opt-in RAM metrics.
- Reveal confinement blocking skipped links and any path escaping the scanned canonical root, Windows `rc.exe` icon and `VERSIONINFO` embedding, owner-only single-instance IPC, ephemeral WebView2 profile cleanup, and CSP nonce protection.
- Bold folder-only Emerald Teal icon assets, Linux `.desktop`/`.deb`/`.rpm` packaging metadata, GitHub Actions release workflow with SLSA attestations, and integration/hostile-input test suite covering `large-tree` (2,612 files / 28 levels), `symlink-tree`, `hostile-names`, BiDi stripping, reveal confinement, cancellation, config clamping, and zero hardcoded hex colors in `assets/app.css`.
