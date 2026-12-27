use crate::scanner::{DirListing, ScanError, ScanStats, SortColumn, SortDirection};
use cael_core::fonts::{SystemFonts, UserFontsPayload};
use cael_core::i18n::I18nBootPayload;
use cael_core::metrics::MemoryMetrics;
use cael_core::updater::UpdateCheckResult;
use cael_shell::csp::safe_json_for_script_tag;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MAX_IPC_MESSAGE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum IpcRequest {
    Ready,
    ChooseFolder,
    OpenFolder {
        path: String,
    },
    Rescan,
    CancelScan,
    QueryDir {
        query_id: u64,
        scan_gen: u64,
        dir_id: u32,
        #[serde(default)]
        sort_col: SortColumn,
        #[serde(default)]
        sort_dir: SortDirection,
        #[serde(default)]
        filter_text: String,
        #[serde(default)]
        filter_ext: Option<String>,
        #[serde(default)]
        min_size: Option<u64>,
        #[serde(default)]
        expanded_ids: Vec<u32>,
        #[serde(default)]
        offset: usize,
        #[serde(default)]
        limit: usize,
    },
    RevealItem {
        scan_gen: u64,
        node_id: u32,
    },
    CopyPath {
        scan_gen: u64,
        node_id: u32,
    },
    SetPref {
        key: String,
        value: serde_json::Value,
    },
    OpenThemesDir,
    OpenCustomCss,
    ReloadThemes,
    ExportTheme,
    ListFonts,
    ReloadFonts,
    OpenFontsFolder,
    SetLanguage {
        language: String,
    },
    ReloadLocales,
    OpenLocalesFolder,
    ExportLocaleTemplate {
        mode: String,
    },
    ToggleAlwaysOnTop,
    ToggleFullscreen,
    CheckUpdates,
    OpenExternal {
        url: String,
    },
    RequestRamMetrics,
    ClearRecent,
    DialogResponse {
        id: u64,
        choice: String,
    },
    Exit,
}

pub fn parse_ipc_request(raw: &str) -> Option<IpcRequest> {
    if raw.len() > MAX_IPC_MESSAGE_BYTES {
        return None;
    }
    serde_json::from_str::<IpcRequest>(raw).ok()
}

#[derive(Debug)]
pub enum AppEvent {
    Ipc(IpcRequest),
    OpenExternalFolder(Option<PathBuf>),
    ScanProgress {
        scan_gen: u64,
        stats: ScanStats,
    },
    ScanComplete {
        scan_gen: u64,
        result: Result<Box<crate::scanner::DirTree>, ScanError>,
    },
    UpdateChecked(UpdateCheckResult),
    FontsListed(SystemFonts),
    SystemThemeChanged,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage<'a> {
    ScanStarted {
        scan_gen: u64,
        root_display: String,
    },
    ScanProgress {
        scan_gen: u64,
        stats: ScanStats,
    },
    ScanComplete {
        scan_gen: u64,
        root_path: String,
        root_display: String,
        stats: ScanStats,
        extensions: &'a [crate::scanner::ExtensionStat],
        listing: DirListing,
    },
    ScanCancelled {
        scan_gen: u64,
    },
    ScanError {
        scan_gen: u64,
        headline: String,
        detail: String,
    },
    DirListing {
        query_id: u64,
        scan_gen: u64,
        listing: DirListing,
    },
    PathToCopy {
        path: String,
    },
    ThemeApplied {
        effective_theme: &'static str,
        theme_mode: &'static str,
        color_theme: &'a str,
        boost_contrast: bool,
        backdrop_blur: bool,
        css: &'a str,
    },
    ThemesReloaded {
        themes: Vec<cael_core::themes::ThemeInfo>,
        theme_warnings: Vec<cael_core::themes::ThemeWarning>,
        css: &'a str,
    },
    FontsListed {
        fonts: SystemFonts,
    },
    UserFontsUpdated {
        user_fonts: UserFontsPayload,
    },
    RecentUpdated {
        items: Vec<RecentItemMsg>,
    },
    ConfigUpdated {
        config: &'a crate::config::AppConfig,
    },
    I18nUpdated {
        i18n: I18nBootPayload,
    },
    UpdateResult {
        result: &'a UpdateCheckResult,
    },
    RamMetrics {
        metrics: MemoryMetrics,
    },
    Dialog {
        spec: cael_shell::dialog::AppDialogSpec,
    },
    Toast {
        message: String,
    },
}

#[derive(Debug, Serialize)]
pub struct RecentItemMsg {
    pub path: String,
    pub display: String,
}

pub fn build_push_script(msg: &ServerMessage<'_>) -> String {
    let payload = safe_json_for_script_tag(msg);
    format!("window.__caelReceive && window.__caelReceive({payload});")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_ipc_rejects_oversized_and_malformed() {
        let huge = format!(
            "{{\"action\":\"open_folder\",\"path\":\"{}\"}}",
            "a".repeat(MAX_IPC_MESSAGE_BYTES + 10)
        );
        assert!(parse_ipc_request(&huge).is_none());
        assert!(parse_ipc_request("not json").is_none());
        assert!(parse_ipc_request(r#"{"action":"unknown_op"}"#).is_none());
        assert!(matches!(
            parse_ipc_request(r#"{"action":"ready"}"#),
            Some(IpcRequest::Ready)
        ));
    }

    #[test]
    fn test_parse_i18n_ipc_requests() {
        match parse_ipc_request(r#"{"action":"set_language","language":"ar"}"#) {
            Some(IpcRequest::SetLanguage { language }) => assert_eq!(language, "ar"),
            other => panic!("expected SetLanguage, got {other:?}"),
        }
        assert!(matches!(
            parse_ipc_request(r#"{"action":"reload_locales"}"#),
            Some(IpcRequest::ReloadLocales)
        ));
        assert!(matches!(
            parse_ipc_request(r#"{"action":"open_locales_folder"}"#),
            Some(IpcRequest::OpenLocalesFolder)
        ));
        match parse_ipc_request(r#"{"action":"export_locale_template","mode":"english"}"#) {
            Some(IpcRequest::ExportLocaleTemplate { mode }) => assert_eq!(mode, "english"),
            other => panic!("expected ExportLocaleTemplate, got {other:?}"),
        }
    }

    #[test]
    fn test_parse_font_ipc_requests() {
        assert!(matches!(
            parse_ipc_request(r#"{"action":"list_fonts"}"#),
            Some(IpcRequest::ListFonts)
        ));
        assert!(matches!(
            parse_ipc_request(r#"{"action":"reload_fonts"}"#),
            Some(IpcRequest::ReloadFonts)
        ));
        assert!(matches!(
            parse_ipc_request(r#"{"action":"open_fonts_folder"}"#),
            Some(IpcRequest::OpenFontsFolder)
        ));
        assert!(matches!(
            parse_ipc_request(r#"{"action":"export_theme"}"#),
            Some(IpcRequest::ExportTheme)
        ));
    }
}
