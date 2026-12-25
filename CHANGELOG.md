# Changelog

All notable changes to CaelDir will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-25

### Added
- Initial Wave 1 desktop application built on `cael-kit` (`v0.1.0`) using `tao`/`wry` with zero Node.js or Electron overhead.
- Parallel confined directory scanner with strict pre-open UNC/device/NTFS-ADS validation, non-traversal of symlinks and untrusted Windows reparse points, Windows long-path (`> MAX_PATH`) support, `AtomicU64` scan-generation cancellation, flat arena tree with iterative post-order aggregation, and per-extension breakdown.
- Pure-Rust `O(N)` squarified treemap layout with `"Other (K items)"` aggregation for small tails.
- Accessible zero-build vanilla JS/CSS UI with breadcrumb navigation, sortable directory table, synchronized treemap tiles, extensions sidebar, filter bar (`Ctrl+F`), command palette (`Ctrl+K`), preferences (`Ctrl+,`), About dialog with opt-in GitHub Releases update check, and opt-in RAM metrics.
- Reveal confinement blocking skipped links and any path escaping the scanned canonical root.
- Windows `rc.exe` icon and `VERSIONINFO` embedding, owner-only single-instance IPC, ephemeral WebView2 profile cleanup, and CSP nonce protection.
- Integration and hostile-input test suite covering `large-tree` (2,612 files / 28 levels), `symlink-tree`, `hostile-names`, BiDi stripping, reveal confinement, cancellation, config clamping, and zero hardcoded hex colors in `assets/app.css`.
