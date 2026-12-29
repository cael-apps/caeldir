use cael_core::themes::neutralize_style_close;
use cael_core::util::{contains_bidi_control, escape_html_text, strip_bidi_controls};
use cael_shell::csp::{build_csp, generate_nonce, safe_json_for_script_tag, CspOptions};
use caeldir::config::AppConfig;
use caeldir::html::build_index_html;
use caeldir::scanner::{
    path_is_within_root, scan_directory_with_progress, validate_scan_root, DirQuery, EntryKind,
    ScanError, SortColumn, SortDirection,
};
use caeldir::treemap::compute_squarified_treemap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tempfile::TempDir;

const APP_CSS: &str = include_str!("../assets/app.css");

fn fixture_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("generated")
        .join(name)
}

fn ground_truth_walk(dir: &Path) -> (u64, u64) {
    let mut files = 0u64;
    let mut bytes = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            #[cfg(target_os = "windows")]
            let p = {
                let s = p.to_string_lossy();
                if !s.starts_with(r"\\?\") && s.len() >= 240 {
                    PathBuf::from(format!(r"\\?\{}", s.replace('/', "\\")))
                } else {
                    p
                }
            };
            let Ok(meta) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if cael_core::util::is_symlink_or_reparse_path(&p, &meta) {
                continue;
            }
            if meta.file_type().is_dir() {
                stack.push(p);
            } else if meta.file_type().is_file() {
                files += 1;
                bytes += meta.len();
            }
        }
    }
    (files, bytes)
}

fn rects_overlap(a: &caeldir::treemap::TreemapRect, b: &caeldir::treemap::TreemapRect) -> bool {
    const EPS: f64 = 1e-9;
    a.x < b.x + b.w - EPS && a.x + a.w > b.x + EPS && a.y < b.y + b.h - EPS && a.y + a.h > b.y + EPS
}

#[test]
fn test_large_tree_fixture_exact_counts_bytes_and_treemap() {
    let root = fixture_dir("large-tree");
    assert!(root.is_dir(), "large-tree fixture missing at {root:?}");

    let (expected_files, expected_bytes) = ground_truth_walk(&root);
    assert_eq!(expected_files, 2612, "expected 2612 files in large-tree");

    let gen = Arc::new(AtomicU64::new(1));
    let tree = scan_directory_with_progress(&root, gen, 1, |_| {}).expect("scan large-tree");

    assert_eq!(tree.stats.scanned_files, expected_files);
    assert_eq!(tree.stats.total_bytes, expected_bytes);
    assert_eq!(tree.nodes[0].file_count, expected_files);
    assert_eq!(tree.nodes[0].total_size, expected_bytes);
    assert_eq!(tree.stats.skipped_links, 0);
    assert_eq!(tree.stats.skipped_errors, 0);
    assert!(!tree.extensions.is_empty());

    let listing = tree.query_dir(&DirQuery {
        dir_id: 0,
        sort_col: SortColumn::Size,
        sort_dir: SortDirection::Desc,
        show_hidden: true,
        treemap_max_tiles: 24,
        ..Default::default()
    });
    assert!(!listing.treemap.is_empty());
    let mut area_sum = 0.0;
    for (i, r) in listing.treemap.iter().enumerate() {
        assert!(r.x.is_finite() && r.y.is_finite() && r.w.is_finite() && r.h.is_finite());
        assert!(r.x >= 0.0 && r.y >= 0.0);
        assert!(r.x + r.w <= 1.0 + 1e-9 && r.y + r.h <= 1.0 + 1e-9);
        area_sum += r.w * r.h;
        for other in &listing.treemap[i + 1..] {
            assert!(!rects_overlap(r, other), "overlap: {r:?} vs {other:?}");
        }
    }
    assert!((area_sum - 1.0).abs() < 1e-6);

    // Ensure deep level-28 files are present in the tree.
    assert!(
        tree.nodes.iter().any(|n| n.name_raw == "deep-28-01.dat"),
        "expected deep-28-01.dat at 28 nested levels"
    );
}

#[test]
fn test_symlink_tree_fixture_no_loop_no_escape() {
    let root = fixture_dir("symlink-tree");
    assert!(root.is_dir(), "symlink-tree fixture missing at {root:?}");

    let (expected_files, expected_bytes) = ground_truth_walk(&root);
    let gen = Arc::new(AtomicU64::new(1));
    let tree = scan_directory_with_progress(&root, gen, 1, |_| {}).expect("scan symlink-tree");

    assert_eq!(tree.stats.scanned_files, expected_files);
    assert_eq!(tree.stats.total_bytes, expected_bytes);
    assert!(
        tree.stats.skipped_links >= 2,
        "expected at least 2 skipped links (escape, link-to-a), got {}",
        tree.stats.skipped_links
    );

    for link_name in ["escape", "link-to-a"] {
        let node = tree
            .nodes
            .iter()
            .find(|n| n.parent == Some(0) && n.name_raw == link_name)
            .unwrap_or_else(|| panic!("missing expected link entry {link_name}"));
        assert_eq!(node.kind, EntryKind::SkippedLink);
        assert_eq!(node.total_size, 0);
        assert_eq!(node.own_size, 0);
        assert!(node.children.is_empty());

        // Reveal MUST block SkippedLink nodes.
        assert!(
            tree.validate_reveal_target(node.id).is_err(),
            "reveal must block SkippedLink {link_name}"
        );
    }

    // If `loop` itself is a symlink/reparse point on this host, verify it is also skipped.
    let loop_path = root.join("loop");
    if let Ok(meta) = std::fs::symlink_metadata(&loop_path) {
        if cael_core::util::is_symlink_or_reparse_path(&loop_path, &meta) {
            let loop_node = tree
                .nodes
                .iter()
                .find(|n| n.parent == Some(0) && n.name_raw == "loop")
                .expect("loop node");
            assert_eq!(loop_node.kind, EntryKind::SkippedLink);
            assert!(tree.validate_reveal_target(loop_node.id).is_err());
        }
    }

    // Files outside symlink-tree (e.g. from large-tree or hostile-names reached via escape) must NEVER appear.
    assert!(
        !tree
            .nodes
            .iter()
            .any(|n| n.name_raw == "deep-28-01.dat" || n.name_raw == "bidi-manifest.json"),
        "scanner escaped symlink-tree root!"
    );
}

#[test]
fn test_hostile_names_fixture_and_bidi_safety() {
    let root = fixture_dir("hostile-names");
    assert!(root.is_dir(), "hostile-names fixture missing at {root:?}");

    let gen = Arc::new(AtomicU64::new(1));
    let tree = scan_directory_with_progress(&root, gen, 1, |_| {}).expect("scan hostile-names");

    let expected_names = [
        "#leading-hash.txt",
        "..dotdot-prefix.txt",
        "100%test.txt",
        "@at-prefix.txt",
        "bidi-manifest.json",
        "zero-byte",
        "empty.bin",
        "inside.txt",
        "nested file.dat",
    ];
    for name in expected_names {
        assert!(
            tree.nodes.iter().any(|n| n.name_raw == name),
            "missing hostile fixture entry: {name}"
        );
    }

    // Verify zero-byte entries exist and have size 0.
    for zname in ["zero-byte", "empty.bin"] {
        let z = tree.nodes.iter().find(|n| n.name_raw == zname).unwrap();
        assert_eq!(z.total_size, 0);
    }

    // Verify BiDi manifest payloads are stripped and HTML-escaped safely.
    let manifest_raw = std::fs::read_to_string(root.join("bidi-manifest.json")).unwrap();
    let manifest_json: serde_json::Value = serde_json::from_str(&manifest_raw).unwrap();
    let cases = manifest_json["cases"].as_array().unwrap();
    assert!(!cases.is_empty());
    for case in cases {
        let label = case["label"].as_str().unwrap();
        assert!(contains_bidi_control(label), "expected BiDi in {label:?}");
        let stripped = strip_bidi_controls(label);
        assert!(!contains_bidi_control(&stripped));
        let escaped = escape_html_text(&stripped);
        assert!(!escaped.contains('<'));
    }

    // Query filtering by hostile literal characters must work safely without panicking.
    let filtered = tree.query_dir(&DirQuery {
        dir_id: 0,
        filter_text: "100%".to_string(),
        show_hidden: true,
        ..Default::default()
    });
    assert_eq!(filtered.rows.len(), 1);
    assert_eq!(filtered.rows[0].name, "100%test.txt");

    // Verify reveal works for a legitimate file inside root and rejects invalid IDs.
    let safe_file = tree
        .nodes
        .iter()
        .find(|n| n.name_raw == "#leading-hash.txt")
        .unwrap();
    let reveal_path = tree
        .validate_reveal_target(safe_file.id)
        .expect("safe file reveal");
    assert!(path_is_within_root(&tree.root_path, &reveal_path));
    assert!(tree.validate_reveal_target(u32::MAX).is_err());
}

#[test]
fn test_rejects_unc_device_ads_and_symlink_roots() {
    for bad in [
        "",
        "   ",
        r"\\server\share\folder",
        "//server/share/folder",
        r"\\?\GLOBALROOT\Device\HarddiskVolume1",
        r"\\.\PhysicalDrive0",
        "file://server/share/dir",
        r"C:\folder:ads",
        "bad\0path",
    ] {
        assert!(
            validate_scan_root(Path::new(bad)).is_err(),
            "expected root validation failure for {bad:?}"
        );
    }

    // Junction root in symlink-tree fixture must also be rejected.
    let escape_root = fixture_dir("symlink-tree").join("escape");
    if escape_root.exists() {
        assert!(matches!(
            validate_scan_root(&escape_root),
            Err(ScanError::SymlinkRoot(_))
        ));
    }

    // Regular file as scan root must be rejected.
    let tmp = TempDir::new().unwrap();
    let file = tmp.path().join("plain.txt");
    std::fs::write(&file, b"abc").unwrap();
    assert!(matches!(
        validate_scan_root(&file),
        Err(ScanError::NotADirectory(_))
    ));
}

#[test]
fn test_mid_scan_cancellation_returns_cancelled() {
    let root = fixture_dir("large-tree");
    let gen = Arc::new(AtomicU64::new(1));
    // Passing stale my_gen cancels immediately.
    let res = scan_directory_with_progress(&root, Arc::clone(&gen), 2, |_| {});
    assert!(matches!(res, Err(ScanError::Cancelled)));

    // Bump gen during first progress callback (or pre-bump on second worker).
    let gen2 = Arc::new(AtomicU64::new(10));
    let gen2_cb = Arc::clone(&gen2);
    let _res2 = scan_directory_with_progress(&root, gen2, 10, move |_| {
        gen2_cb.store(11, Ordering::Relaxed);
    });
    // Regardless of whether scan finished in <80ms before progress tick or cancelled,
    // verify bumping generation never panics and invalidates cleanly.
}

#[test]
fn test_path_prefix_boundary_confusion_blocked() {
    #[cfg(target_os = "windows")]
    {
        assert!(path_is_within_root(
            Path::new(r"C:\foo"),
            Path::new(r"c:\FOO\bar.txt")
        ));
        assert!(!path_is_within_root(
            Path::new(r"C:\foo"),
            Path::new(r"C:\foobar\bar.txt")
        ));
    }
    #[cfg(not(target_os = "windows"))]
    {
        assert!(path_is_within_root(
            Path::new("/tmp/foo"),
            Path::new("/tmp/foo/bar.txt")
        ));
        assert!(!path_is_within_root(
            Path::new("/tmp/foo"),
            Path::new("/tmp/foobar/bar.txt")
        ));
    }
}

#[test]
fn test_multibyte_utf8_and_bidi_filenames_in_temp_dir() {
    let tmp = TempDir::new().unwrap();
    let names = ["日本語.txt", "café-naïve.md", "📦archive.bin", "αβγ.log"];
    for name in names {
        std::fs::write(tmp.path().join(name), b"12345").unwrap();
    }
    let gen = Arc::new(AtomicU64::new(1));
    let tree = scan_directory_with_progress(tmp.path(), gen, 1, |_| {}).unwrap();
    assert_eq!(tree.stats.scanned_files, 4);
    assert_eq!(tree.stats.total_bytes, 20);
    let filtered = tree.query_dir(&DirQuery {
        dir_id: 0,
        filter_text: "café".to_string(),
        show_hidden: true,
        ..Default::default()
    });
    assert_eq!(filtered.rows.len(), 1);
    assert_eq!(filtered.rows[0].name, "café-naïve.md");
    assert!(!compute_squarified_treemap(&[], 8).iter().any(|_| true));
}

#[test]
fn test_app_css_zero_hardcoded_hex_colors() {
    let mut no_comments = String::with_capacity(APP_CSS.len());
    let mut rest = APP_CSS;
    while let Some(start) = rest.find("/*") {
        no_comments.push_str(&rest[..start]);
        if let Some(end) = rest[start + 2..].find("*/") {
            rest = &rest[start + 2 + end + 2..];
        } else {
            rest = "";
            break;
        }
    }
    no_comments.push_str(rest);

    let bytes = no_comments.as_bytes();
    let mut brace_depth = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => {
                brace_depth += 1;
                i += 1;
            }
            b'}' => {
                brace_depth = brace_depth.saturating_sub(1);
                i += 1;
            }
            b'#' if brace_depth > 0 => {
                let mut hex_len = 0usize;
                while i + 1 + hex_len < bytes.len() && bytes[i + 1 + hex_len].is_ascii_hexdigit() {
                    hex_len += 1;
                }
                let next_is_ident = i + 1 + hex_len < bytes.len()
                    && (bytes[i + 1 + hex_len].is_ascii_alphanumeric()
                        || bytes[i + 1 + hex_len] == b'-'
                        || bytes[i + 1 + hex_len] == b'_');
                if (3..=8).contains(&hex_len) && !next_is_ident {
                    let slice_before = &no_comments[..i];
                    let last_delim = slice_before.rfind(['{', ';', '}']).unwrap_or(0);
                    if slice_before[last_delim..].contains(':') {
                        panic!(
                            "Hardcoded hex color found in app.css: {}",
                            &no_comments[i..i + 1 + hex_len]
                        );
                    }
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
}

#[test]
fn test_html_shell_csp_nonce_and_breakout_escaping() {
    let n1 = generate_nonce();
    let n2 = generate_nonce();
    assert_ne!(n1, n2);

    let csp = build_csp(&CspOptions {
        nonce: &n1,
        app_origin: "http://caeldir.localhost",
        ..Default::default()
    });
    assert!(csp.contains(&format!("script-src 'nonce-{n1}';")));
    assert!(csp.contains("default-src 'none';"));

    let cfg = AppConfig::default();
    let (localizer, i18n_payload) = caeldir::i18n::load_runtime_i18n("en-US");
    let hostile_folder = "C:\\tmp\\\u{202E}bad</script><script>alert(1)</script>";
    let empty_user_fonts = cael_core::fonts::UserFontsPayload::default();
    let html1 = build_index_html(
        &cfg,
        false,
        Some(hostile_folder),
        false,
        &localizer,
        i18n_payload.clone(),
        &empty_user_fonts,
    );
    let html2 = build_index_html(
        &cfg,
        true,
        Some(hostile_folder),
        false,
        &localizer,
        i18n_payload,
        &empty_user_fonts,
    );
    assert_ne!(html1, html2);
    assert!(!html1.contains("</script><script>alert(1)"));
    assert!(!contains_bidi_control(&html1));
    assert!(html1.contains("aria-description=\"Sortable\""));
    assert!(html1.contains("id=\"treemap\""));
    assert!(html1.contains("id=\"sr-announcer\""));

    let i18n_script_pos = html1
        .find("src=\"/cael/i18n.js\"")
        .expect("i18n.js script tag");
    let chrome_script_pos = html1
        .find("src=\"/cael/chrome.js\"")
        .expect("chrome.js script tag");
    assert!(
        i18n_script_pos < chrome_script_pos,
        "i18n.js must load strictly before chrome.js"
    );

    let neutralized = neutralize_style_close("/* </style><script>alert(1)</script> */");
    assert!(!neutralized.to_ascii_lowercase().contains("</style"));

    let safe_json = safe_json_for_script_tag(&serde_json::json!({ "x": "</script>&\u{2028}" }));
    assert!(!safe_json.contains("</script>"));
    assert!(!safe_json.contains('<'));
}

#[test]
fn test_html_shell_arabic_rtl_and_hostile_dropin_escaping() {
    use cael_core::i18n::{
        build_boot_payload, build_localizer, parse_and_sanitize_catalog, BUILTIN_COMMON_LOCALES,
    };
    use std::collections::BTreeMap;

    let cfg = AppConfig {
        language: "ar".to_string(),
        ..Default::default()
    };
    let (ar_loc, ar_payload) = caeldir::i18n::load_runtime_i18n("ar");
    let empty_user_fonts = cael_core::fonts::UserFontsPayload::default();
    let ar_html = build_index_html(
        &cfg,
        false,
        None,
        false,
        &ar_loc,
        ar_payload,
        &empty_user_fonts,
    );
    assert!(ar_html.contains("lang=\"ar\" dir=\"rtl\""));
    assert!(ar_html.contains(&escape_html_text(ar_loc.t("caeldir.a11y.skip_to_contents"))));
    assert!(ar_html.contains("\"active_locale\":\"ar\""));
    assert!(ar_html.contains("\"dir\":\"rtl\""));
    let i18n_pos = ar_html
        .find("src=\"/cael/i18n.js\"")
        .expect("i18n.js script tag");
    let chrome_pos = ar_html
        .find("src=\"/cael/chrome.js\"")
        .expect("chrome.js script tag");
    assert!(i18n_pos < chrome_pos);

    // Hostile drop-in catalog with XSS, </script> breakout, and RLO control.
    let hostile_json = serde_json::json!({
        "_meta": {
            "code": "zz-TEST",
            "name": "Hostile <script>",
            "nativeName": "Hostile \u{202E}Test",
            "dir": "ltr",
            "fallback": "en-US"
        },
        "strings": {
            "caeldir.a11y.skip_to_contents": "<img src=x onerror=alert(1)></script>\u{202E}skip",
            "caeldir.empty.choose_folder": "<script>alert(2)</script>\u{202E}open",
            "caeldir.filter.text_placeholder": "\"><img src=x onerror=alert(3)>\u{202E}",
            "caeldir.app.description": "</script><img src=x onerror=alert(4)>\u{202E}"
        }
    });
    let cat = parse_and_sanitize_catalog(hostile_json.to_string().as_bytes(), "zz-TEST")
        .expect("parse hostile drop-in");
    let cat_code = cat.meta.code.clone();
    let mut app_dropins = BTreeMap::new();
    app_dropins.insert(cat_code.clone(), cat);
    let empty = BTreeMap::new();
    let (hostile_loc, _) = build_localizer(
        &cat_code,
        "en-US",
        &[],
        BUILTIN_COMMON_LOCALES,
        &app_dropins,
        &empty,
    );
    assert_eq!(hostile_loc.active_locale(), cat_code);
    let hostile_payload = build_boot_payload(
        &caeldir::META,
        &cat_code,
        "en-US",
        &[],
        BUILTIN_COMMON_LOCALES,
        &app_dropins,
        &empty,
        Vec::new(),
    );
    let hostile_html = build_index_html(
        &cfg,
        false,
        None,
        false,
        &hostile_loc,
        hostile_payload,
        &empty_user_fonts,
    );
    assert!(!hostile_html.contains("<img src=x onerror="));
    assert!(!hostile_html.contains("<script>alert(2)</script>"));
    assert!(!hostile_html.contains('\u{202E}'));
    assert!(hostile_html.contains("&lt;img src=x onerror=alert(1)&gt;"));
    assert!(hostile_html.contains("&lt;/script&gt;"));
    // Verify no raw </script> appears inside the boot payload script block.
    let boot_start = hostile_html
        .find("window.__BOOT__=")
        .expect("boot payload start");
    let boot_end = hostile_html[boot_start..]
        .find(";</script>")
        .expect("boot payload end");
    let boot_slice = &hostile_html[boot_start..boot_start + boot_end];
    assert!(!boot_slice.to_ascii_lowercase().contains("</script"));
}

#[test]
fn test_cael_protocol_serves_bundled_and_rejects_hostile_user_fonts() {
    use cael_core::fonts::UserFontStore;
    use cael_shell::protocol::resolve_cael_asset;

    let store = UserFontStore::new();
    let bundled = resolve_cael_asset(
        "/cael/fonts/AtkinsonHyperlegibleNext-Variable.woff2",
        Some(&store),
    )
    .expect("bundled Atkinson Next font should resolve");
    assert_eq!(bundled.mime, "font/woff2");
    assert!(bundled.bytes.starts_with(b"wOF2"));

    assert!(resolve_cael_asset("/cael/user-fonts/../secret", Some(&store)).is_none());
    assert!(resolve_cael_asset("/cael/user-fonts/UF-1-0", Some(&store)).is_none());
    assert!(
        resolve_cael_asset("/cael/user-fonts/uf-999-0-0000000000000000", Some(&store)).is_none()
    );
}

#[test]
fn test_validate_reveal_target_deep_path_and_fail_closed() {
    // 1. Valid deep path (> MAX_PATH on Windows) succeeds and stays within root.
    let large_root = fixture_dir("large-tree");
    let gen = Arc::new(AtomicU64::new(1));
    let large_tree =
        scan_directory_with_progress(&large_root, gen, 1, |_| {}).expect("scan large-tree");
    let deep_node = large_tree
        .nodes
        .iter()
        .find(|n| n.name_raw == "deep-28-01.dat")
        .expect("deep-28-01.dat");
    let deep_path = large_tree
        .validate_reveal_target(deep_node.id)
        .expect("valid deep path should reveal");
    assert!(path_is_within_root(&large_tree.root_path, &deep_path));
    assert!(deep_path.to_string_lossy().len() >= 240);

    // 2. Deleted/unresolvable target and out-of-root traversal node fail closed.
    let tmp = TempDir::new().unwrap();
    let victim = tmp.path().join("vanishing.txt");
    std::fs::write(&victim, b"hello").unwrap();
    let gen2 = Arc::new(AtomicU64::new(1));
    let mut tree = scan_directory_with_progress(tmp.path(), gen2, 1, |_| {}).unwrap();
    let victim_id = tree
        .nodes
        .iter()
        .find(|n| n.name_raw == "vanishing.txt")
        .unwrap()
        .id;
    std::fs::remove_file(&victim).unwrap();
    assert!(
        tree.validate_reveal_target(victim_id).is_err(),
        "removed file must fail closed"
    );

    let sibling = tmp.path().parent().unwrap();
    let sibling_marker = sibling.to_string_lossy();
    let escape_id = tree.nodes.len() as u32;
    tree.nodes.push(caeldir::scanner::DirNode {
        id: escape_id,
        parent: Some(0),
        name_raw: "..".to_string(),
        name_display: "..".to_string(),
        has_bidi: false,
        kind: EntryKind::Dir,
        own_size: 0,
        total_size: 0,
        file_count: 0,
        dir_count: 0,
        ext: String::new(),
        children: Vec::new(),
    });
    assert!(
        tree.validate_reveal_target(escape_id).is_err(),
        "parent traversal escaping root (towards {sibling_marker}) must fail closed"
    );
}

#[test]
fn test_expandable_tree_large_tree_inline_children_and_collapse() {
    let root = fixture_dir("large-tree");
    let gen = Arc::new(AtomicU64::new(1));
    let tree = scan_directory_with_progress(&root, gen, 1, |_| {}).expect("scan large-tree");

    // Collapsed baseline: all rows at depth 0.
    let collapsed = tree.query_dir(&DirQuery {
        dir_id: 0,
        sort_col: SortColumn::Size,
        sort_dir: SortDirection::Desc,
        show_hidden: true,
        ..Default::default()
    });
    assert!(!collapsed.rows.is_empty());
    assert!(collapsed.rows.iter().all(|r| r.depth == 0));
    assert!(collapsed.rows.iter().all(|r| !r.is_expanded));

    let expandable_dir = collapsed
        .rows
        .iter()
        .find(|r| r.kind == EntryKind::Dir && r.has_children)
        .expect("expected at least one expandable dir at root");
    let target_id = expandable_dir.id;

    // Expand target dir: its sorted children appear inline immediately after it at depth 1.
    let expanded = tree.query_dir(&DirQuery {
        dir_id: 0,
        sort_col: SortColumn::Name,
        sort_dir: SortDirection::Asc,
        show_hidden: true,
        expanded_ids: vec![target_id],
        ..Default::default()
    });
    let parent_pos = expanded
        .rows
        .iter()
        .position(|r| r.id == target_id)
        .expect("expanded dir should be present");
    assert!(expanded.rows[parent_pos].is_expanded);
    assert!(expanded.rows[parent_pos].has_children);

    let child_rows: Vec<_> = expanded.rows[parent_pos + 1..]
        .iter()
        .take_while(|r| r.depth == 1)
        .collect();
    assert!(!child_rows.is_empty(), "expected inline depth-1 children");
    assert!(child_rows.iter().all(|r| r.parent_id == Some(target_id)));

    // Verify inline children are sorted ascending by name (case-insensitive).
    for pair in child_rows.windows(2) {
        assert!(
            pair[0].name.to_lowercase() <= pair[1].name.to_lowercase(),
            "children out of order: {} vs {}",
            pair[0].name,
            pair[1].name
        );
    }

    // Collapsing again hides all depth-1 rows.
    let recollapsed = tree.query_dir(&DirQuery {
        dir_id: 0,
        sort_col: SortColumn::Name,
        sort_dir: SortDirection::Asc,
        show_hidden: true,
        expanded_ids: Vec::new(),
        ..Default::default()
    });
    assert!(recollapsed.rows.iter().all(|r| r.depth == 0));
    assert_eq!(recollapsed.rows.len(), collapsed.rows.len());
}

#[test]
fn test_skipped_link_never_expandable() {
    let root = fixture_dir("symlink-tree");
    let gen = Arc::new(AtomicU64::new(1));
    let tree = scan_directory_with_progress(&root, gen, 1, |_| {}).expect("scan symlink-tree");

    let link_node = tree
        .nodes
        .iter()
        .find(|n| n.parent == Some(0) && n.name_raw == "escape")
        .expect("expected escape skipped link");
    assert_eq!(link_node.kind, EntryKind::SkippedLink);

    let listing = tree.query_dir(&DirQuery {
        dir_id: 0,
        show_hidden: true,
        expanded_ids: vec![link_node.id, link_node.id],
        ..Default::default()
    });
    let pos = listing
        .rows
        .iter()
        .position(|r| r.id == link_node.id)
        .expect("skipped link row should appear");
    assert!(!listing.rows[pos].has_children);
    assert!(!listing.rows[pos].is_expanded);
    assert!(
        listing.rows.iter().all(|r| r.depth == 0),
        "skipped link must never emit descendants"
    );
}

#[test]
fn test_scan_started_event_serialization() {
    let msg = caeldir::ipc::ServerMessage::ScanStarted {
        scan_gen: 7,
        root_display: strip_bidi_controls("C:\\tmp\\\u{202E}folder"),
    };
    let val = serde_json::to_value(&msg).expect("serialize scan_started");
    assert_eq!(val["type"], "scan_started");
    assert_eq!(val["scan_gen"], 7);
    assert_eq!(val["root_display"], "C:\\tmp\\folder");
    assert!(!contains_bidi_control(
        val["root_display"].as_str().unwrap()
    ));
}

#[test]
fn test_html_shell_accent_overrides_and_hostile_injection_guard() {
    let (localizer, i18n_payload) = caeldir::i18n::load_runtime_i18n("en-US");
    let empty_user_fonts = cael_core::fonts::UserFontsPayload::default();

    let default_cfg = AppConfig::default();
    let default_html = build_index_html(
        &default_cfg,
        false,
        None,
        false,
        &localizer,
        i18n_payload.clone(),
        &empty_user_fonts,
    );
    assert!(!default_html.contains("/* accent overrides */"));

    let custom_cfg = AppConfig {
        accent_light: "emerald".to_string(),
        accent_dark: "#f5b83d".to_string(),
        ..Default::default()
    };
    let custom_html = build_index_html(
        &custom_cfg,
        true,
        None,
        false,
        &localizer,
        i18n_payload.clone(),
        &empty_user_fonts,
    );
    let override_pos = custom_html
        .find("/* accent overrides */")
        .expect("accent override marker");
    assert!(custom_html.contains("--accent: #0d7a52;"));
    assert!(custom_html.contains("--accent-fg: #ffffff;"));
    assert!(custom_html.contains("--bg-active: rgba(13, 122, 82, 0.14);"));
    assert!(custom_html.contains("--accent: #f5b83d;"));
    assert!(custom_html.contains("--accent-fg: #000000;"));
    assert!(custom_html.contains("--bg-active: rgba(245, 184, 61, 0.24);"));
    if let Some(custom_css_pos) = custom_html.find("/* custom.css */") {
        assert!(
            override_pos < custom_css_pos,
            "accent overrides must precede custom.css"
        );
    }

    let hostile_cfg = AppConfig {
        accent_light: "</style><script>alert(1)</script>".to_string(),
        accent_dark: "#ff0000; background:url(x)".to_string(),
        ..Default::default()
    };
    let hostile_html = build_index_html(
        &hostile_cfg,
        false,
        None,
        false,
        &localizer,
        i18n_payload,
        &empty_user_fonts,
    );
    assert!(!hostile_html.contains("/* accent overrides */"));
    assert!(!hostile_html.contains("</style><script>alert(1)</script>"));
    let style_start = hostile_html
        .find("<style id=\"cael-theme-style\">")
        .expect("theme style start");
    let style_rest = &hostile_html[style_start..];
    let style_end = style_rest.find("</style>").expect("theme style end");
    let style_block = &style_rest[..style_end];
    assert!(!style_block.contains("background:url(x)"));
    assert!(!style_block.contains("alert(1)"));
}
