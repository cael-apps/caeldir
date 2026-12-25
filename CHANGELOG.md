# Changelog

All notable changes to CaelDIR will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed
- Upgraded `cael-kit` dependency pin to `v0.2.0` and standardized display name to **CaelDIR** (`Cael.CaelDIR`, window title `CaelDIR - <foldername>`).
- Standardized toolbar, menus (`File`, `Edit`, `View`, `Commands`, `About`), zoom controls (`50%`–`250%`), theme mode toggle, always-on-top pin button, and status bar using shared `cael-ui` chrome helpers.
- Simplified application icon to a bold folder-only Emerald Teal silhouette.
- Cleared previous scan results, treemap, breadcrumbs, extensions, and expanded tree state immediately upon starting a new scan.

### Added
- Expandable hierarchical tree view in the directory results table backed by iterative DFS projection (`DirQuery.expanded_ids`, capped at 10,000, never expanding `SkippedLink` entries) with keyboard navigation (`ArrowRight`, `ArrowLeft`, `Enter`, `Space`) and **Collapse All Folders**.

## [0.1.0] - 2026-12-25

### Added
- Initial Wave 1 desktop application built on `cael-kit` (`v0.1.0`) using `tao`/`wry` with zero Node.js or Electron overhead.
- Parallel confined directory scanner with strict pre-open UNC/device/NTFS-ADS validation, non-traversal of symlinks and untrusted Windows reparse points, Windows long-path (`> MAX_PATH`) support, `AtomicU64` scan-generation cancellation, flat arena tree with iterative post-order aggregation, and per-extension breakdown.
- Pure-Rust `O(N)` squarified treemap layout with `"Other (K items)"` aggregation for small tails.
- Accessible zero-build vanilla JS/CSS UI with breadcrumb navigation, sortable directory table, synchronized treemap tiles, extensions sidebar, filter bar (`Ctrl+F`), command palette (`Ctrl+K`), preferences (`Ctrl+,`), About dialog with opt-in GitHub Releases update check, and opt-in RAM metrics.
- Reveal confinement blocking skipped links and any path escaping the scanned canonical root.
- Windows `rc.exe` icon and `VERSIONINFO` embedding, owner-only single-instance IPC, ephemeral WebView2 profile cleanup, and CSP nonce protection.
- Integration and hostile-input test suite covering `large-tree` (2,612 files / 28 levels), `symlink-tree`, `hostile-names`, BiDi stripping, reveal confinement, cancellation, config clamping, and zero hardcoded hex colors in `assets/app.css`.
