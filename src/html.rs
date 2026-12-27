use crate::config::AppConfig;
use crate::{APP_VERSION, META};
use cael_core::fonts::UserFontsPayload;
use cael_core::i18n::{strip_unsafe_bidi_controls, I18nBootPayload, Localizer};
use cael_core::themes::{
    load_custom_css, load_themes, neutralize_style_close, resolve_theme_css, ThemeInfo,
    ThemeWarning,
};
use cael_core::util::{escape_html_text, strip_bidi_controls};
use cael_shell::appearance::{effective_theme_str, ThemeMode};
use cael_shell::csp::{build_csp, generate_nonce, safe_json_for_script_tag, CspOptions};
use cael_shell::webview::custom_protocol_origin;
use cael_ui::{
    render_html_root_attrs_with_locale, render_shared_overlays_html_i18n, render_skip_link_html,
    render_sr_announcer_html,
};
use serde::Serialize;

#[derive(Serialize)]
struct BootPayload<'a> {
    app_name: &'static str,
    version: &'static str,
    description: &'a str,
    repo_url: String,
    license_url: String,
    is_windows: bool,
    config: &'a AppConfig,
    effective_theme: &'static str,
    themes: Vec<ThemeInfo>,
    theme_warnings: Vec<ThemeWarning>,
    recent_display: Vec<RecentDisplayItem>,
    initial_folder: Option<String>,
    config_path_display: String,
    themes_dir_display: String,
    custom_css_display: String,
    is_registered: bool,
    i18n: I18nBootPayload,
    user_fonts: &'a UserFontsPayload,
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
    localizer: &Localizer,
    i18n_payload: I18nBootPayload,
    user_fonts: &UserFontsPayload,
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
    let root_attrs = render_html_root_attrs_with_locale(
        localizer.active_locale(),
        localizer.dir().as_str(),
        effective_theme,
        mode_str,
        cfg.boost_contrast,
        cfg.backdrop_blur,
    );
    let style_css = render_theme_style_payload(&cfg.color_theme);
    let skip_label = strip_unsafe_bidi_controls(localizer.t("caeldir.a11y.skip_to_contents"));
    let skip_link = render_skip_link_html("#dir-table-wrap", &skip_label);
    let sr_announcer = render_sr_announcer_html();
    let ctx_menu_label = strip_unsafe_bidi_controls(localizer.t("common.a11y.context_menu"));
    let palette_label = strip_unsafe_bidi_controls(localizer.t("common.a11y.command_palette"));
    let overlays = render_shared_overlays_html_i18n(&ctx_menu_label, &palette_label);

    let t = |key: &str| escape_html_text(&strip_unsafe_bidi_controls(localizer.t(key)));

    let toolbar_aria = t("caeldir.a11y.toolbar");
    let breadcrumb_aria = t("caeldir.a11y.breadcrumb");
    let scan_scanning = t("caeldir.scan.scanning");
    let scan_progress_aria = t("caeldir.a11y.scan_progress");
    let cancel_label = t("common.dialog.cancel");
    let filter_region_aria = t("caeldir.a11y.filter_region");
    let filter_text_label = t("caeldir.filter.text_label");
    let filter_text_placeholder = t("caeldir.filter.text_placeholder");
    let filter_ext_label = t("caeldir.filter.ext_label");
    let filter_all_types = t("caeldir.filter.all_types");
    let filter_min_size_label = t("caeldir.filter.min_size_label");
    let filter_any_size = t("caeldir.filter.any_size");
    let filter_min_1kb = t("caeldir.filter.min_1kb");
    let filter_min_1mb = t("caeldir.filter.min_1mb");
    let filter_min_10mb = t("caeldir.filter.min_10mb");
    let filter_min_100mb = t("caeldir.filter.min_100mb");
    let filter_min_1gb = t("caeldir.filter.min_1gb");
    let filter_clear = t("caeldir.filter.clear");
    let welcome_aria = t("caeldir.a11y.welcome");
    let empty_subtitle = t("caeldir.empty.subtitle");
    let empty_choose_folder = t("caeldir.empty.choose_folder");
    let empty_recent_folders = t("caeldir.empty.recent_folders");
    let empty_clear = t("caeldir.empty.clear");
    let empty_shortcuts_label = t("caeldir.empty.shortcuts_label");
    let empty_shortcut_open = t("caeldir.empty.shortcut_open");
    let empty_shortcut_commands = t("caeldir.empty.shortcut_commands");
    let empty_shortcut_filter = t("caeldir.empty.shortcut_filter");
    let empty_shortcut_prefs = t("caeldir.empty.shortcut_prefs");
    let scanning_folder_aria = t("caeldir.a11y.scanning_folder");
    let folder_scan_progress_aria = t("caeldir.a11y.folder_scan_progress");
    let analysis_region_aria = t("caeldir.a11y.analysis_region");
    let treemap_title = t("caeldir.treemap.title");
    let treemap_region_aria = t("caeldir.a11y.treemap_region");
    let table_caption_default = t("caeldir.table.caption_default");
    let sortable_desc = t("caeldir.a11y.sortable");
    let col_name = t("caeldir.table.col_name");
    let col_size = t("caeldir.table.col_size");
    let col_percent = t("caeldir.table.col_percent");
    let col_files = t("caeldir.table.col_files");
    let col_type = t("caeldir.table.col_type");
    let table_empty_filter = t("caeldir.table.empty_filter");
    let table_show_more = t("caeldir.table.show_more");
    let extensions_region_aria = t("caeldir.a11y.extensions_region");
    let ext_title = t("caeldir.ext.title");

    let repo_url = META.repo_url();
    let license_url = "https://opensource.org/license/mit".to_string();
    let recent_display = cfg
        .recent_dirs
        .iter()
        .map(|p| RecentDisplayItem {
            path: p.clone(),
            display: strip_bidi_controls(p),
        })
        .collect();
    let theme_catalog = load_themes(&META);
    let boot = BootPayload {
        app_name: META.display_name,
        version: APP_VERSION,
        description: localizer.t("caeldir.app.description"),
        repo_url,
        license_url,
        is_windows: cfg!(target_os = "windows"),
        config: cfg,
        effective_theme,
        themes: theme_catalog.themes,
        theme_warnings: theme_catalog.warnings,
        recent_display,
        initial_folder: initial_folder.map(strip_bidi_controls),
        config_path_display: strip_bidi_controls(&META.config_toml_path().to_string_lossy()),
        themes_dir_display: strip_bidi_controls(&META.themes_dir().to_string_lossy()),
        custom_css_display: strip_bidi_controls(&META.custom_css_path().to_string_lossy()),
        is_registered,
        i18n: i18n_payload,
        user_fonts,
    };
    let safe_boot_json = safe_json_for_script_tag(&boot);

    format!(
        r#"<!DOCTYPE html>
<html {root_attrs}>
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="{csp}">
<title>CaelDIR</title>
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
  <header id="toolbar" role="toolbar" aria-label="{toolbar_aria}" data-i18n-aria-label="caeldir.a11y.toolbar"></header>

  <nav id="breadcrumb-bar" class="breadcrumb-bar hidden" aria-label="{breadcrumb_aria}" data-i18n-aria-label="caeldir.a11y.breadcrumb"></nav>

  <div id="scan-banner" class="scan-banner hidden" role="status" aria-live="polite">
    <div class="scan-banner-info">
      <span id="scan-banner-label">{scan_scanning}</span>
      <span id="scan-banner-stats" class="sb-mono"></span>
    </div>
    <progress id="scan-progress" aria-label="{scan_progress_aria}" data-i18n-aria-label="caeldir.a11y.scan_progress"></progress>
    <button class="about-btn" id="btn-cancel-scan" type="button" data-i18n="common.dialog.cancel">{cancel_label}</button>
  </div>

  <div id="filter-bar" class="filter-bar hidden" role="search" aria-label="{filter_region_aria}" data-i18n-aria-label="caeldir.a11y.filter_region">
    <label class="sr-only" for="filter-text" data-i18n="caeldir.filter.text_label">{filter_text_label}</label>
    <input id="filter-text" type="search" placeholder="{filter_text_placeholder}" data-i18n-placeholder="caeldir.filter.text_placeholder" autocomplete="off" spellcheck="false">
    <label class="sr-only" for="filter-ext" data-i18n="caeldir.filter.ext_label">{filter_ext_label}</label>
    <select id="filter-ext">
      <option value="" data-i18n="caeldir.filter.all_types">{filter_all_types}</option>
    </select>
    <label class="sr-only" for="filter-min-size" data-i18n="caeldir.filter.min_size_label">{filter_min_size_label}</label>
    <select id="filter-min-size">
      <option value="0" data-i18n="caeldir.filter.any_size">{filter_any_size}</option>
      <option value="1024" data-i18n="caeldir.filter.min_1kb">{filter_min_1kb}</option>
      <option value="1048576" data-i18n="caeldir.filter.min_1mb">{filter_min_1mb}</option>
      <option value="10485760" data-i18n="caeldir.filter.min_10mb">{filter_min_10mb}</option>
      <option value="104857600" data-i18n="caeldir.filter.min_100mb">{filter_min_100mb}</option>
      <option value="1073741824" data-i18n="caeldir.filter.min_1gb">{filter_min_1gb}</option>
    </select>
    <button class="link-btn" id="btn-filter-clear" type="button" data-i18n="caeldir.filter.clear">{filter_clear}</button>
  </div>

  <div id="workspace" class="workspace">
    <main id="main-pane" class="main-pane" tabindex="-1">
      <section id="empty-state" class="empty-state" aria-label="{welcome_aria}" data-i18n-aria-label="caeldir.a11y.welcome">
        <div class="empty-card">
          <img class="empty-icon" src="/icon-128.png" alt="">
          <h1>CaelDIR</h1>
          <p class="empty-subtitle" data-i18n="caeldir.empty.subtitle">{empty_subtitle}</p>
          <div class="empty-actions">
            <button class="about-btn about-btn-primary" id="btn-empty-open" type="button" data-i18n="caeldir.empty.choose_folder">{empty_choose_folder}</button>
          </div>
          <div id="recent-dirs-section" class="recent-section hidden">
            <div class="recent-header">
              <h2 data-i18n="caeldir.empty.recent_folders">{empty_recent_folders}</h2>
              <button class="link-btn" id="btn-clear-recent" type="button" data-i18n="caeldir.empty.clear">{empty_clear}</button>
            </div>
            <ul id="recent-dirs-list" class="recent-list"></ul>
          </div>
          <p class="empty-hint"><span data-i18n="caeldir.empty.shortcuts_label">{empty_shortcuts_label}</span> <kbd>Ctrl+O</kbd> <span data-i18n="caeldir.empty.shortcut_open">{empty_shortcut_open}</span> · <kbd>Ctrl+K</kbd> <span data-i18n="caeldir.empty.shortcut_commands">{empty_shortcut_commands}</span> · <kbd>Ctrl+F</kbd> <span data-i18n="caeldir.empty.shortcut_filter">{empty_shortcut_filter}</span> · <kbd>Ctrl+,</kbd> <span data-i18n="caeldir.empty.shortcut_prefs">{empty_shortcut_prefs}</span></p>
        </div>
      </section>

      <section id="scanning-state" class="scanning-state hidden" aria-label="{scanning_folder_aria}" data-i18n-aria-label="caeldir.a11y.scanning_folder">
        <div class="scanning-card">
          <p id="scanning-state-label" class="scanning-title">{scan_scanning}</p>
          <p id="scanning-state-stats" class="scanning-stats sb-mono"></p>
          <progress id="scanning-state-progress" aria-label="{folder_scan_progress_aria}" data-i18n-aria-label="caeldir.a11y.folder_scan_progress"></progress>
          <div class="scanning-actions">
            <button class="about-btn" id="btn-cancel-scan-empty" type="button" data-i18n="common.dialog.cancel">{cancel_label}</button>
          </div>
        </div>
      </section>

      <section id="analyzer-view" class="analyzer-view hidden" aria-label="{analysis_region_aria}" data-i18n-aria-label="caeldir.a11y.analysis_region">
        <div id="treemap-section" class="treemap-section">
          <div class="section-bar">
            <span class="section-title" data-i18n="caeldir.treemap.title">{treemap_title}</span>
            <span id="treemap-summary" class="section-meta sb-mono"></span>
          </div>
          <div id="treemap" class="treemap" role="region" aria-label="{treemap_region_aria}" data-i18n-aria-label="caeldir.a11y.treemap_region"></div>
        </div>

        <div id="dir-table-wrap" class="dir-table-wrap" tabindex="-1">
          <table id="dir-table" class="dir-table">
            <caption id="dir-table-caption" class="sr-only">{table_caption_default}</caption>
            <thead>
              <tr>
                <th scope="col" class="col-name"><button type="button" class="sort-btn" data-sort="name" aria-description="{sortable_desc}"><span data-i18n="caeldir.table.col_name">{col_name}</span><span class="sort-glyph" aria-hidden="true"></span></button></th>
                <th scope="col" class="col-size" aria-sort="descending"><button type="button" class="sort-btn" data-sort="size" aria-description="{sortable_desc}"><span data-i18n="caeldir.table.col_size">{col_size}</span><span class="sort-glyph" aria-hidden="true"></span></button></th>
                <th scope="col" class="col-pct"><button type="button" class="sort-btn" data-sort="percent" aria-description="{sortable_desc}"><span data-i18n="caeldir.table.col_percent">{col_percent}</span><span class="sort-glyph" aria-hidden="true"></span></button></th>
                <th scope="col" class="col-files"><button type="button" class="sort-btn" data-sort="files" aria-description="{sortable_desc}"><span data-i18n="caeldir.table.col_files">{col_files}</span><span class="sort-glyph" aria-hidden="true"></span></button></th>
                <th scope="col" class="col-type"><button type="button" class="sort-btn" data-sort="type" aria-description="{sortable_desc}"><span data-i18n="caeldir.table.col_type">{col_type}</span><span class="sort-glyph" aria-hidden="true"></span></button></th>
              </tr>
            </thead>
            <tbody id="dir-table-body"></tbody>
          </table>
          <div id="table-empty-msg" class="table-empty-msg hidden" data-i18n="caeldir.table.empty_filter">{table_empty_filter}</div>
          <div id="table-truncated-bar" class="table-truncated-bar hidden">
            <span id="table-truncated-label"></span>
            <button class="about-btn" id="btn-show-more" type="button" data-i18n="caeldir.table.show_more">{table_show_more}</button>
          </div>
        </div>
      </section>
    </main>

    <aside id="extensions-pane" class="extensions-pane hidden" aria-label="{extensions_region_aria}" data-i18n-aria-label="caeldir.a11y.extensions_region" tabindex="-1">
      <div class="section-bar">
        <span class="section-title" data-i18n="caeldir.ext.title">{ext_title}</span>
        <button class="link-btn hidden" id="btn-clear-ext" type="button" data-i18n="caeldir.filter.clear">{filter_clear}</button>
      </div>
      <div id="extensions-list" class="extensions-list"></div>
    </aside>
  </div>

  <footer id="status-bar" role="contentinfo"></footer>

  {overlays}
</div>
<script nonce="{nonce}" src="/cael/i18n.js"></script>
<script nonce="{nonce}" src="/cael/chrome.js"></script>
<script nonce="{nonce}" src="/app.js"></script>
</body>
</html>"#
    )
}
