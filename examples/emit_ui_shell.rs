use cael_core::fonts::UserFontsPayload;
use cael_core::i18n::{build_boot_payload, build_localizer, BUILTIN_COMMON_LOCALES};
use cael_core::themes::{ThemeInfo, BUILTIN_THEMES};
use cael_ui::get_asset;
use caeldir::config::AppConfig;
use caeldir::html::build_index_html;
use caeldir::i18n::BUILTIN_APP_LOCALES;
use caeldir::scanner::{BreadcrumbItem, DirListing, DirRow, EntryKind, ExtensionStat, ScanStats};
use caeldir::treemap::{compute_squarified_treemap, TreemapInput};
use caeldir::META;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("usage: emit_ui_shell <out_dir>")?,
    );
    fs::create_dir_all(out_dir.join("cael").join("fonts"))?;

    let empty = BTreeMap::new();
    let cfg = AppConfig::default();
    let user_fonts = UserFontsPayload::default();

    let (en_loc, en_payload) = (
        build_localizer(
            "en-US",
            "en-US",
            BUILTIN_APP_LOCALES,
            BUILTIN_COMMON_LOCALES,
            &empty,
            &empty,
        )
        .0,
        build_boot_payload(
            &META,
            "system",
            "en-US",
            BUILTIN_APP_LOCALES,
            BUILTIN_COMMON_LOCALES,
            &empty,
            &empty,
            Vec::new(),
        ),
    );
    let html = build_index_html(&cfg, false, None, false, &en_loc, en_payload, &user_fonts);
    fs::write(out_dir.join("index.html"), html)?;

    for path in [
        "/cael/base-tokens.css",
        "/cael/fonts.css",
        "/cael/chrome.css",
        "/cael/chrome.js",
        "/cael/i18n.js",
        "/cael/fonts/AtkinsonHyperlegibleNext-Variable.woff2",
        "/cael/fonts/AtkinsonHyperlegibleNext-Italic-Variable.woff2",
        "/cael/fonts/AtkinsonHyperlegibleMono-Variable.woff2",
        "/cael/fonts/AtkinsonHyperlegibleMono-Italic-Variable.woff2",
        "/cael/fonts/OFL.txt",
    ] {
        let asset = get_asset(path).ok_or_else(|| format!("missing asset {path}"))?;
        let rel = path.trim_start_matches('/');
        fs::write(out_dir.join(rel), asset.bytes)?;
    }

    fs::write(out_dir.join("app.css"), include_str!("../assets/app.css"))?;
    fs::write(out_dir.join("app.js"), include_str!("../assets/app.js"))?;
    fs::write(
        out_dir.join("icon-128.png"),
        include_bytes!("../assets/icon-128.png"),
    )?;

    let themes_json: Vec<serde_json::Value> = BUILTIN_THEMES
        .iter()
        .map(|(id, name, css)| {
            serde_json::json!({
                "id": id,
                "name": name,
                "is_user": false,
                "css": css,
            })
        })
        .collect();
    let _themes_meta: Vec<ThemeInfo> = BUILTIN_THEMES
        .iter()
        .map(|(id, name, _)| ThemeInfo {
            id: (*id).to_string(),
            name: (*name).to_string(),
            is_user: false,
        })
        .collect();
    fs::write(
        out_dir.join("themes.json"),
        serde_json::to_vec(&themes_json)?,
    )?;

    let mut all_locales = serde_json::Map::new();
    for entry in BUILTIN_APP_LOCALES {
        let payload = build_boot_payload(
            &META,
            entry.code,
            "en-US",
            BUILTIN_APP_LOCALES,
            BUILTIN_COMMON_LOCALES,
            &empty,
            &empty,
            Vec::new(),
        );
        all_locales.insert(entry.code.to_string(), serde_json::to_value(payload)?);
    }
    fs::write(
        out_dir.join("all_locales.json"),
        serde_json::to_vec(&all_locales)?,
    )?;

    let total_bytes: u64 = 12_400_000;
    let root_rows = vec![
        DirRow {
            id: 1,
            parent_id: Some(0),
            name: "assets".to_string(),
            has_bidi: false,
            kind: EntryKind::Dir,
            size: 8_000_000,
            percent: 64.5,
            file_count: 12,
            dir_count: 1,
            ext: String::new(),
            type_label: "Folder".to_string(),
            depth: 0,
            is_expanded: false,
            has_children: true,
        },
        DirRow {
            id: 2,
            parent_id: Some(0),
            name: "archive.zip".to_string(),
            has_bidi: false,
            kind: EntryKind::File,
            size: 3_200_000,
            percent: 25.8,
            file_count: 1,
            dir_count: 0,
            ext: "zip".to_string(),
            type_label: "ZIP".to_string(),
            depth: 0,
            is_expanded: false,
            has_children: false,
        },
        DirRow {
            id: 3,
            parent_id: Some(0),
            name: "report_txt.pdf".to_string(),
            has_bidi: true,
            kind: EntryKind::File,
            size: 1_200_000,
            percent: 9.7,
            file_count: 1,
            dir_count: 0,
            ext: "pdf".to_string(),
            type_label: "PDF".to_string(),
            depth: 0,
            is_expanded: false,
            has_children: false,
        },
        DirRow {
            id: 4,
            parent_id: Some(0),
            name: "external-link".to_string(),
            has_bidi: false,
            kind: EntryKind::SkippedLink,
            size: 0,
            percent: 0.0,
            file_count: 0,
            dir_count: 0,
            ext: String::new(),
            type_label: "Skipped link".to_string(),
            depth: 0,
            is_expanded: false,
            has_children: false,
        },
    ];
    let child_rows = vec![
        DirRow {
            id: 10,
            parent_id: Some(1),
            name: "banner.png".to_string(),
            has_bidi: false,
            kind: EntryKind::File,
            size: 5_000_000,
            percent: 40.3,
            file_count: 1,
            dir_count: 0,
            ext: "png".to_string(),
            type_label: "PNG".to_string(),
            depth: 1,
            is_expanded: false,
            has_children: false,
        },
        DirRow {
            id: 11,
            parent_id: Some(1),
            name: "notes.txt".to_string(),
            has_bidi: false,
            kind: EntryKind::File,
            size: 3_000_000,
            percent: 24.2,
            file_count: 1,
            dir_count: 0,
            ext: "txt".to_string(),
            type_label: "TXT".to_string(),
            depth: 1,
            is_expanded: false,
            has_children: false,
        },
    ];
    let tm_inputs = vec![
        TreemapInput {
            id: 1,
            label: "assets".to_string(),
            size: 8_000_000,
            is_dir: true,
            file_count: 12,
            has_bidi: false,
        },
        TreemapInput {
            id: 2,
            label: "archive.zip".to_string(),
            size: 3_200_000,
            is_dir: false,
            file_count: 1,
            has_bidi: false,
        },
        TreemapInput {
            id: 3,
            label: "report_txt.pdf".to_string(),
            size: 1_200_000,
            is_dir: false,
            file_count: 1,
            has_bidi: true,
        },
    ];
    let treemap = compute_squarified_treemap(&tm_inputs, 24);
    let listing = DirListing {
        dir_id: 0,
        parent_id: None,
        dir_path_display: "D:\\Samples\\demo".to_string(),
        dir_size: total_bytes,
        dir_file_count: 14,
        dir_dir_count: 2,
        breadcrumbs: vec![BreadcrumbItem {
            id: 0,
            name: "demo".to_string(),
            has_bidi: false,
        }],
        rows: root_rows,
        total_children: 4,
        filtered_children: 4,
        offset: 0,
        truncated: false,
        treemap,
    };
    let stats = ScanStats {
        scanned_files: 14,
        scanned_dirs: 2,
        total_bytes,
        skipped_links: 1,
        skipped_errors: 0,
        elapsed_ms: 42,
    };
    let extensions = vec![
        ExtensionStat {
            ext: "png".to_string(),
            label: ".png".to_string(),
            total_bytes: 5_000_000,
            file_count: 6,
        },
        ExtensionStat {
            ext: "zip".to_string(),
            label: ".zip".to_string(),
            total_bytes: 3_200_000,
            file_count: 1,
        },
        ExtensionStat {
            ext: "pdf".to_string(),
            label: ".pdf".to_string(),
            total_bytes: 1_200_000,
            file_count: 1,
        },
    ];

    let fixtures = serde_json::json!({
        "root_path": "D:\\Samples\\demo",
        "root_display": "D:\\Samples\\demo",
        "stats": stats,
        "extensions": extensions,
        "listing": listing,
        "child_rows": child_rows,
    });
    fs::write(
        out_dir.join("fixtures.json"),
        serde_json::to_vec(&fixtures)?,
    )?;

    Ok(())
}
