# Security Policy

## Supported Versions

| Version | Supported |
| --- | --- |
| Latest release | Yes |

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report vulnerabilities privately through GitHub Security Advisories:
https://github.com/cael-apps/caeldir/security/advisories/new

Include a clear description of the issue, reproduction steps (or a minimal directory structure), and the affected version.

## Security Architecture Summary

CaelDIR treats scanned filesystem trees, directory entries, symlinks, and filenames as untrusted input:
- UNC network shares (`\\server\share\...`, `//server/share/...`), raw device paths (`\\?\GLOBALROOT\...`, `\\.\...`), and NTFS Alternate Data Stream colons are blocked before filesystem canonicalization.
- Directory traversal never follows symlinks, junctions, or untrusted reparse points across scan boundaries, protecting against symlink loops and root-escape links.
- Filenames and error messages strip Unicode bidirectional (BiDi) control characters and escape HTML/JS/CSS outputs before rendering.
- Every WebView render uses a strict per-render Content Security Policy (`default-src 'none'; script-src 'nonce-...'`).
- Single-instance IPC restricts connections locally: Windows named pipes use `PIPE_REJECT_REMOTE_CLIENTS` and the current user's SID, while Linux Unix domain sockets are placed under `$XDG_RUNTIME_DIR` with `0600` permissions.
- Zero telemetry: no analytics, crash reporters, or automatic/startup network requests. Update checks are strictly opt-in and user-triggered.
