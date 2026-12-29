use cael_core::fonts::{sanitize_font_pref, FONT_VALUE_DEFAULT};
use cael_core::i18n::sanitize_config_language;
use cael_core::themes::{sanitize_accent_pref, sanitize_theme_id, ACCENT_VALUE_DEFAULT};
use cael_core::util::{has_ntfs_ads_colon, is_unc_or_device_path_str, paths_equal};
use cael_shell::appearance::ThemeMode;
use cael_shell::config_store::ClampableConfig;
use cael_shell::window::WindowGeometry;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const MAX_RECENT_DIRS: usize = 10;
pub const MIN_TREEMAP_TILES: usize = 8;
pub const MAX_TREEMAP_TILES: usize = 64;
pub const DEFAULT_TREEMAP_TILES: usize = 24;
pub const MIN_ZOOM_PERCENT: u32 = 50;
pub const MAX_ZOOM_PERCENT: u32 = 250;
pub const DEFAULT_ZOOM_PERCENT: u32 = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme_mode: ThemeMode,
    pub color_theme: String,
    pub accent_light: String,
    pub accent_dark: String,
    pub language: String,
    pub ui_font: String,
    pub mono_font: String,
    pub boost_contrast: bool,
    pub backdrop_blur: bool,
    pub match_titlebar_color: bool,
    pub mica_backdrop: bool,
    pub gpu_acceleration: bool,
    pub show_ram_metrics: bool,
    pub always_on_top: bool,
    pub show_hidden: bool,
    pub treemap_max_tiles: usize,
    pub zoom_percent: u32,
    pub recent_dirs: Vec<String>,
    pub window: WindowGeometry,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::System,
            color_theme: "default".to_string(),
            accent_light: ACCENT_VALUE_DEFAULT.to_string(),
            accent_dark: ACCENT_VALUE_DEFAULT.to_string(),
            language: "system".to_string(),
            ui_font: FONT_VALUE_DEFAULT.to_string(),
            mono_font: FONT_VALUE_DEFAULT.to_string(),
            boost_contrast: false,
            backdrop_blur: false,
            match_titlebar_color: true,
            mica_backdrop: false,
            gpu_acceleration: false,
            show_ram_metrics: false,
            always_on_top: false,
            show_hidden: true,
            treemap_max_tiles: DEFAULT_TREEMAP_TILES,
            zoom_percent: DEFAULT_ZOOM_PERCENT,
            recent_dirs: Vec::new(),
            window: WindowGeometry::default(),
        }
    }
}

impl ClampableConfig for AppConfig {
    fn clamp(&mut self) {
        self.window.clamp();
        self.color_theme = sanitize_theme_id(&self.color_theme);
        self.accent_light = sanitize_accent_pref(&self.accent_light);
        self.accent_dark = sanitize_accent_pref(&self.accent_dark);
        self.language = sanitize_config_language(&self.language);
        self.ui_font = sanitize_font_pref(&self.ui_font);
        self.mono_font = sanitize_font_pref(&self.mono_font);
        self.treemap_max_tiles = self
            .treemap_max_tiles
            .clamp(MIN_TREEMAP_TILES, MAX_TREEMAP_TILES);
        self.zoom_percent = self.zoom_percent.clamp(MIN_ZOOM_PERCENT, MAX_ZOOM_PERCENT);
        let mut cleaned = Vec::with_capacity(self.recent_dirs.len().min(MAX_RECENT_DIRS));
        for raw in self.recent_dirs.drain(..) {
            if !is_allowed_recent_entry(&raw) {
                continue;
            }
            let p = Path::new(&raw);
            if cleaned
                .iter()
                .any(|existing: &String| paths_equal(Path::new(existing), p))
            {
                continue;
            }
            cleaned.push(raw);
            if cleaned.len() >= MAX_RECENT_DIRS {
                break;
            }
        }
        self.recent_dirs = cleaned;
    }
}

impl AppConfig {
    pub fn record_recent_dir(&mut self, path: &str) {
        if !is_allowed_recent_entry(path) {
            return;
        }
        let target = Path::new(path);
        self.recent_dirs
            .retain(|existing| !paths_equal(Path::new(existing), target));
        self.recent_dirs.insert(0, path.to_string());
        if self.recent_dirs.len() > MAX_RECENT_DIRS {
            self.recent_dirs.truncate(MAX_RECENT_DIRS);
        }
    }
}

fn is_allowed_recent_entry(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || raw.contains('\0') {
        return false;
    }
    if is_unc_or_device_path_str(trimmed) {
        return false;
    }
    if has_ntfs_ads_colon(Path::new(trimmed)) {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_clamp_bounds_and_sanitization() {
        let valid_a = if cfg!(target_os = "windows") {
            r"C:\alpha"
        } else {
            "/tmp/alpha"
        };
        let valid_dup = if cfg!(target_os = "windows") {
            r"c:\ALPHA"
        } else {
            "/tmp/alpha"
        };
        let mut cfg = AppConfig {
            color_theme: "  ../../Nord!!  ".to_string(),
            treemap_max_tiles: 999,
            zoom_percent: 999,
            recent_dirs: vec![
                r"\\server\share\evil".to_string(),
                r"\\.\PhysicalDrive0".to_string(),
                "bad\0path".to_string(),
                "   ".to_string(),
                "C:\\valid\\dir:ads".to_string(),
                valid_a.to_string(),
                valid_dup.to_string(),
            ],
            window: WindowGeometry {
                width: Some(10),
                height: Some(99_999),
                x: Some(-50_000),
                y: Some(50_000),
                maximized: false,
            },
            ..Default::default()
        };
        cfg.clamp();
        assert_eq!(cfg.color_theme, "nord");
        assert_eq!(cfg.treemap_max_tiles, MAX_TREEMAP_TILES);
        assert_eq!(cfg.zoom_percent, MAX_ZOOM_PERCENT);
        cfg.zoom_percent = 10;
        cfg.clamp();
        assert_eq!(cfg.zoom_percent, MIN_ZOOM_PERCENT);
        assert_eq!(cfg.window.width, Some(480));
        assert_eq!(cfg.window.height, Some(4320));
        assert_eq!(cfg.window.x, Some(-16000));
        assert_eq!(cfg.window.y, Some(16000));
        assert_eq!(cfg.recent_dirs.len(), 1);
    }

    #[test]
    fn test_record_recent_dir_dedups_and_caps() {
        let mut cfg = AppConfig::default();
        for i in 0..15 {
            cfg.record_recent_dir(&format!("folder-{i}"));
        }
        assert_eq!(cfg.recent_dirs.len(), MAX_RECENT_DIRS);
        assert_eq!(cfg.recent_dirs[0], "folder-14");
        cfg.record_recent_dir("folder-10");
        assert_eq!(cfg.recent_dirs[0], "folder-10");
        assert_eq!(cfg.recent_dirs.len(), MAX_RECENT_DIRS);
        cfg.record_recent_dir(r"\\evil\share");
        assert_eq!(cfg.recent_dirs[0], "folder-10");
    }

    #[test]
    fn test_language_default_and_clamp() {
        let mut cfg: AppConfig = serde_json::from_str("{}").expect("deserialize empty config");
        assert_eq!(cfg.language, "system");

        cfg.language = "../en-US".to_string();
        cfg.clamp();
        assert_eq!(cfg.language, "system");

        cfg.language = "NO".to_string();
        cfg.clamp();
        assert_eq!(cfg.language, "nb");
    }

    #[test]
    fn test_font_prefs_default_and_clamp() {
        let mut cfg: AppConfig = serde_json::from_str("{}").expect("deserialize empty config");
        assert_eq!(cfg.ui_font, "default");
        assert_eq!(cfg.mono_font, "default");

        cfg.ui_font = "System".to_string();
        cfg.mono_font = "Cascadia Mono".to_string();
        cfg.clamp();
        assert_eq!(cfg.ui_font, "system");
        assert_eq!(cfg.mono_font, "Cascadia Mono");

        cfg.ui_font = "Evil; background:url(x)".to_string();
        cfg.mono_font = "Bad<script>".to_string();
        cfg.clamp();
        assert_eq!(cfg.ui_font, "default");
        assert_eq!(cfg.mono_font, "default");

        cfg.ui_font = "a".repeat(120);
        cfg.mono_font = "Roboto\u{202E}Mono".to_string();
        cfg.clamp();
        assert_eq!(cfg.ui_font, "default");
        assert_eq!(cfg.mono_font, "RobotoMono");
    }

    #[test]
    fn test_accent_prefs_default_and_clamp() {
        let mut cfg: AppConfig = serde_json::from_str("{}").expect("deserialize empty config");
        assert_eq!(cfg.accent_light, "default");
        assert_eq!(cfg.accent_dark, "default");

        cfg.accent_light = "Emerald".to_string();
        cfg.accent_dark = "#ABC".to_string();
        cfg.clamp();
        assert_eq!(cfg.accent_light, "emerald");
        assert_eq!(cfg.accent_dark, "#aabbcc");

        cfg.accent_light = "#1CC68C".to_string();
        cfg.accent_dark = "violet".to_string();
        cfg.clamp();
        assert_eq!(cfg.accent_light, "#1cc68c");
        assert_eq!(cfg.accent_dark, "violet");

        cfg.accent_light = "#ff0000; background:url(x)".to_string();
        cfg.accent_dark = "</style><script>alert(1)</script>".to_string();
        cfg.clamp();
        assert_eq!(cfg.accent_light, "default");
        assert_eq!(cfg.accent_dark, "default");
    }
}
