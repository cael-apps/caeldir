use crate::config::AppConfig;
use crate::{APP_VERSION, META};
use cael_core::themes::{
    list_themes, load_custom_css, neutralize_style_close, resolve_theme_css, ThemeInfo,
};
use cael_core::util::strip_bidi_controls;
use cael_shell::appearance::{effective_theme_str, ThemeMode};
use cael_shell::csp::{build_csp, generate_nonce, safe_json_for_script_tag, CspOptions};
use cael_shell::webview::custom_protocol_origin;
use cael_ui::{
    render_html_root_attrs, render_shared_overlays_html, render_skip_link_html,
    render_sr_announcer_html,
};
use serde::Serialize;

#[derive(Serialize)]
struct BootPayload<'a> {
    app_name: &'static str,
    version: &'static str,
    description: &'static str,
    repo_url: String,
    license_url: String,
    is_windows: bool,
    config: &'a AppConfig,
    effective_theme: &'static str,
    themes: Vec<ThemeInfo>,
    recent_display: Vec<RecentDisplayItem>,
    initial_folder: Option<String>,
    config_path_display: String,
    themes_dir_display: String,
    custom_css_display: String,
    is_registered: bool,
}

#[derive(Serialize)]
struct RecentDisplayItem {
    path: String,
    display: String,
}

pub fn render_theme_style_payload(color_theme: &str) -> String {
    let theme_css = neutralize_style_close(&resolve_theme_css(&META, color_theme));
    let custom_css = neutralize_style_close(&load_custom_css(&META));
    if custom_css.trim().is_empty() {
        theme_css
    } else {
        format!("{theme_css}\n/* custom.css */\n{custom_css}")
    }
}

pub fn build_index_html(
    cfg: &AppConfig,
    system_dark: bool,
    initial_folder: Option<&str>,
    is_registered: bool,
) -> String {
    let nonce = generate_nonce();
    let app_origin = custom_protocol_origin(META.slug);
    let csp = build_csp(&CspOptions {
        nonce: &nonce,
        app_origin: &app_origin,
        extra_img_origins: &[],
        allow_remote_https_images: false,
        allow_data_images: true,
        allow_unsafe_inline_styles: true,
    });

    let effective_theme = effective_theme_str(cfg.theme_mode, system_dark);
    let mode_str = match cfg.theme_mode {
        ThemeMode::System => "system",
        ThemeMode::Light => "light",
        ThemeMode::Dark => "dark",
    };
    let root_attrs = render_html_root_attrs(
        effective_theme,
        mode_str,
        cfg.boost_contrast,
        cfg.backdrop_blur,
    );
    let style_css = render_theme_style_payload(&cfg.color_theme);
    let skip_link = render_skip_link_html("#dir-table-wrap", "Skip to directory contents");
    let sr_announcer = render_sr_announcer_html();
    let overlays = render_shared_overlays_html();

    let repo_url = META.repo_url();
    let license_url = format!("{repo_url}/blob/main/LICENSE");
    let recent_display = cfg
        .recent_dirs
        .iter()
        .map(|p| RecentDisplayItem {
            path: p.clone(),
            display: strip_bidi_controls(p),
        })
        .collect();
    let boot = BootPayload {
        app_name: META.display_name,
        version: APP_VERSION,
        description: META.description,
        repo_url,
        license_url,
        is_windows: cfg!(target_os = "windows"),
        config: cfg,
        effective_theme,
        themes: list_themes(&META),
        recent_display,
        initial_folder: initial_folder.map(strip_bidi_controls),
        config_path_display: strip_bidi_controls(&META.config_toml_path().to_string_lossy()),
        themes_dir_display: strip_bidi_controls(&META.themes_dir().to_string_lossy()),
        custom_css_display: strip_bidi_controls(&META.custom_css_path().to_string_lossy()),
        is_registered,
    };
    let safe_boot_json = safe_json_for_script_tag(&boot);

    format!(
        r#"<!DOCTYPE html>
<html {root_attrs}>
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="{csp}">
<title>CaelDir</title>
<link rel="stylesheet" href="/cael/base-tokens.css">
<link rel="stylesheet" href="/cael/chrome.css">
<link rel="stylesheet" href="/app.css">
<style id="cael-theme-style">{style_css}</style>
<script nonce="{nonce}">window.__BOOT__={safe_boot_json};</script>
</head>
<body>
<div id="app-root">
  {skip_link}
  {sr_announcer}
  <header id="toolbar" role="toolbar" aria-label="CaelDir toolbar">
    <div class="tb-group">
      <button class="tb-btn tb-primary-action" id="btn-open" type="button" title="Choose Folder (Ctrl+O)">
        <svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true" focusable="false"><path d="M1.75 1A1.75 1.75 0 0 0 0 2.75v10.5C0 14.216.784 15 1.75 15h12.5A1.75 1.75 0 0 0 16 13.25v-8.5A1.75 1.75 0 0 0 14.25 3H7.5a.25.25 0 0 1-.2-.1l-.9-1.2C6.07 1.26 5.55 1 5 1H1.75Z"/></svg>
        <span>Open Folder</span>
      </button>
      <button class="tb-btn" id="btn-rescan" type="button" title="Rescan (Ctrl+R / F5)" disabled>
        <svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true" focusable="false"><path d="M1.705 8.005a.75.75 0 0 1 .834.656 5.5 5.5 0 0 0 9.592 2.97l-1.204-1.204a.25.25 0 0 1 .177-.427h3.646a.25.25 0 0 1 .25.25v3.646a.25.25 0 0 1-.427.177l-1.38-1.38A7.002 7.002 0 0 1 1.05 8.84a.75.75 0 0 1 .656-.834ZM8 2.5a5.487 5.487 0 0 0-4.131 1.869l1.204 1.204A.25.25 0 0 1 4.896 6H1.25A.25.25 0 0 1 1 5.75V2.104a.25.25 0 0 1 .427-.177l1.38 1.38A7.002 7.002 0 0 1 14.95 7.16a.75.75 0 0 1-1.49.178A5.5 5.5 0 0 0 8 2.5Z"/></svg>
        <span>Rescan</span>
      </button>
      <button class="tb-btn" id="btn-up" type="button" title="Parent Folder (Backspace / Alt+Up)" disabled>
        <svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true" focusable="false"><path d="M3.22 7.78a.75.75 0 0 1 0-1.06l4.25-4.25a.75.75 0 0 1 1.06 0l4.25 4.25a.751.751 0 0 1-.018 1.042.751.751 0 0 1-1.042.018L8.75 4.81v7.44a.75.75 0 0 1-1.5 0V4.81L4.28 7.78a.75.75 0 0 1-1.06 0Z"/></svg>
        <span>Up</span>
      </button>
      <div class="tb-sep" aria-hidden="true"></div>
      <button class="tb-btn" id="btn-filter" type="button" title="Filter Items (Ctrl+F)" aria-expanded="false" aria-controls="filter-bar">Filter</button>
      <button class="tb-btn" id="btn-copy-path" type="button" title="Copy Selected Path" disabled>Copy Path</button>
      <button class="tb-btn" id="btn-reveal" type="button" title="Reveal in File Manager" disabled>Reveal</button>
    </div>
    <div class="tb-group">
      <button class="tb-btn" id="btn-palette" type="button" title="Command Palette (Ctrl+K)">Commands</button>
      <button class="tb-btn" id="btn-prefs" type="button" title="Preferences (Ctrl+,)">Preferences</button>
      <button class="tb-btn" id="btn-about" type="button" title="About CaelDir">About</button>
    </div>
  </header>

  <nav id="breadcrumb-bar" class="breadcrumb-bar hidden" aria-label="Directory path"></nav>

  <div id="scan-banner" class="scan-banner hidden" role="status" aria-live="polite">
    <div class="scan-banner-info">
      <span id="scan-banner-label">Scanning…</span>
      <span id="scan-banner-stats" class="sb-mono"></span>
    </div>
    <progress id="scan-progress" aria-label="Directory scan progress"></progress>
    <button class="about-btn" id="btn-cancel-scan" type="button">Cancel</button>
  </div>

  <div id="filter-bar" class="filter-bar hidden" role="search" aria-label="Filter directory entries">
    <label class="sr-only" for="filter-text">Filter by name or extension</label>
    <input id="filter-text" type="search" placeholder="Filter by name or extension…" autocomplete="off" spellcheck="false">
    <label class="sr-only" for="filter-ext">Extension filter</label>
    <select id="filter-ext">
      <option value="">All types</option>
    </select>
    <label class="sr-only" for="filter-min-size">Minimum size</label>
    <select id="filter-min-size">
      <option value="0">Any size</option>
      <option value="1024">≥ 1 KB</option>
      <option value="1048576">≥ 1 MB</option>
      <option value="10485760">≥ 10 MB</option>
      <option value="104857600">≥ 100 MB</option>
      <option value="1073741824">≥ 1 GB</option>
    </select>
    <button class="link-btn" id="btn-filter-clear" type="button">Clear</button>
  </div>

  <div id="workspace" class="workspace">
    <main id="main-pane" class="main-pane" tabindex="-1">
      <section id="empty-state" class="empty-state" aria-label="Welcome to CaelDir">
        <div class="empty-card">
          <img class="empty-icon" src="/icon-128.png" alt="">
          <h1>CaelDir</h1>
          <p class="empty-subtitle">Offline read-only disk usage &amp; directory tree analyzer.</p>
          <div class="empty-actions">
            <button class="about-btn about-btn-primary" id="btn-empty-open" type="button">Choose Folder…</button>
          </div>
          <div id="recent-dirs-section" class="recent-section hidden">
            <div class="recent-header">
              <h2>Recent Folders</h2>
              <button class="link-btn" id="btn-clear-recent" type="button">Clear</button>
            </div>
            <ul id="recent-dirs-list" class="recent-list"></ul>
          </div>
          <p class="empty-hint">Shortcuts: <kbd>Ctrl+O</kbd> open · <kbd>Ctrl+K</kbd> commands · <kbd>Ctrl+F</kbd> filter · <kbd>Ctrl+,</kbd> preferences</p>
        </div>
      </section>

      <section id="analyzer-view" class="analyzer-view hidden" aria-label="Disk usage analysis">
        <div class="treemap-section">
          <div class="section-bar">
            <span class="section-title">Size Map</span>
            <span id="treemap-summary" class="section-meta sb-mono"></span>
          </div>
          <div id="treemap" class="treemap" role="region" aria-label="Disk usage treemap"></div>
        </div>

        <div id="dir-table-wrap" class="dir-table-wrap" tabindex="-1">
          <table id="dir-table" class="dir-table">
            <caption id="dir-table-caption" class="sr-only">Directory contents</caption>
            <thead>
              <tr>
                <th scope="col" class="col-name"><button type="button" class="sort-btn" data-sort="name" aria-description="Sortable"><span>Name</span><span class="sort-glyph" aria-hidden="true"></span></button></th>
                <th scope="col" class="col-size" aria-sort="descending"><button type="button" class="sort-btn" data-sort="size" aria-description="Sortable"><span>Size</span><span class="sort-glyph" aria-hidden="true"></span></button></th>
                <th scope="col" class="col-pct"><button type="button" class="sort-btn" data-sort="percent" aria-description="Sortable"><span>% of Parent</span><span class="sort-glyph" aria-hidden="true"></span></button></th>
                <th scope="col" class="col-files"><button type="button" class="sort-btn" data-sort="files" aria-description="Sortable"><span>Files</span><span class="sort-glyph" aria-hidden="true"></span></button></th>
                <th scope="col" class="col-type"><button type="button" class="sort-btn" data-sort="type" aria-description="Sortable"><span>Type</span><span class="sort-glyph" aria-hidden="true"></span></button></th>
              </tr>
            </thead>
            <tbody id="dir-table-body"></tbody>
          </table>
          <div id="table-empty-msg" class="table-empty-msg hidden">No items match the current filter.</div>
          <div id="table-truncated-bar" class="table-truncated-bar hidden">
            <span id="table-truncated-label"></span>
            <button class="about-btn" id="btn-show-more" type="button">Show More</button>
          </div>
        </div>
      </section>
    </main>

    <aside id="extensions-pane" class="extensions-pane hidden" aria-label="File types by extension" tabindex="-1">
      <div class="section-bar">
        <span class="section-title">Extensions</span>
        <button class="link-btn hidden" id="btn-clear-ext" type="button">Clear</button>
      </div>
      <div id="extensions-list" class="extensions-list"></div>
    </aside>
  </div>

  <footer id="status-bar" role="contentinfo">
    <div class="sb-left-zone">
      <span id="sb-status" class="sb-item">Ready</span>
      <span class="sb-sep" aria-hidden="true"></span>
      <span id="sb-counts" class="sb-item sb-mono"></span>
      <span class="sb-sep hidden" id="sb-skipped-sep" aria-hidden="true"></span>
      <span id="sb-skipped" class="sb-item sb-mono hidden"></span>
    </div>
    <div class="sb-right-zone">
      <span id="sb-metrics" class="sb-item sb-metrics sb-mono hidden"></span>
      <span id="sb-elapsed" class="sb-item sb-mono"></span>
    </div>
  </footer>

  {overlays}
</div>
<script nonce="{nonce}" src="/cael/chrome.js"></script>
<script nonce="{nonce}" src="/app.js"></script>
</body>
</html>"#
    )
}
