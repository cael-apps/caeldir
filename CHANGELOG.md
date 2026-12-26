# Changelog

All notable changes to CaelDIR will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-25

### Added
- Initial **CaelDIR** release built on `cael-kit` `v0.2.2`: single-binary offline disk usage analyzer with interactive treemap, expandable folder tree, and extension breakdown for Windows (`x64`/`ARM64`) and Linux (`x64`/`ARM64`).
- Parallel confined directory scanner with strict pre-open UNC/device/NTFS-ADS validation, non-traversal of symlinks and untrusted Windows reparse points, Windows long-path (`> MAX_PATH`) support, `AtomicU64` scan-generation cancellation, flat arena tree with iterative post-order aggregation, and per-extension breakdown.
- Pure-Rust `O(N)` squarified treemap layout with `"Other (K items)"` aggregation for small tails.
- Expandable hierarchical tree view in the directory results table backed by iterative DFS projection (`DirQuery.expanded_ids`, capped at 10,000, never expanding `SkippedLink` entries) with `24×24` SVG chevron disclosures, keyboard navigation (`ArrowRight`, `ArrowLeft`, `Enter`, `Space`), **Collapse All Folders**, and immediate clear of previous scan results upon starting a new scan.
- Accessible zero-build vanilla JS/CSS UI with breadcrumb navigation, CaelMark-standardized toolbar/menus (`File`, `Edit`, `View`, `Commands`, `About`), zoom controls (`50%`–`250%`), theme mode toggle, Always-on-Top pushpin, standardized status bar, synchronized treemap tiles, extensions sidebar, filter bar (`Ctrl+F`), Command Palette (`Ctrl+K`), Preferences (`Ctrl+,`), standardized About modal with linked `MIT License`, opt-in throttled **Check for Updates…** (in-flight guard + 5 min success / 60 s error cache + 30 s UI cooldown), and opt-in RAM metrics.
- Reveal confinement blocking skipped links and any path escaping the scanned canonical root, Windows `rc.exe` icon and `VERSIONINFO` embedding, owner-only single-instance IPC, ephemeral WebView2 profile cleanup, and CSP nonce protection.
- Bold folder-only Emerald Teal icon assets, Linux `.desktop`/`.deb`/`.rpm` packaging metadata, GitHub Actions release workflow with SLSA attestations, and integration/hostile-input test suite covering `large-tree` (2,612 files / 28 levels), `symlink-tree`, `hostile-names`, BiDi stripping, reveal confinement, cancellation, config clamping, and zero hardcoded hex colors in `assets/app.css`.
