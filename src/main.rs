#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use cael_core::app_meta::AppMeta;
use cael_core::fonts::{list_system_fonts, sanitize_font_pref, UserFontStore};
use cael_core::i18n::{sanitize_config_language, write_exported_locale_atomic, Localizer};
use cael_core::metrics::sample_memory_metrics;
use cael_core::single_instance;
use cael_core::themes::{
    build_export_theme_css, invalidate_themes_cache, load_themes, render_theme_style_payload,
    sanitize_accent_pref, sanitize_theme_id, write_exported_theme_atomic,
};
use cael_core::updater::check_for_updates;
use cael_core::util::{
    has_ntfs_ads_colon, has_relative_symlink_component, is_symlink_or_reparse_path,
    is_unc_or_device_path_str, strip_bidi_controls, symlink_targets_unc,
};
use cael_core::windows_assoc;
use cael_shell::appearance::{apply_window_appearance, effective_theme_str, ThemeMode};
use cael_shell::config_store::{load_from, DebouncedConfigWriter};
use cael_shell::dialog::{AppDialogSpec, PendingDialogGuard};
use cael_shell::protocol::{build_asset_response, resolve_cael_asset};
#[cfg(target_os = "windows")]
use cael_shell::webview::build_webview2_browser_args;
use cael_shell::webview::{
    cleanup_stale_ephemeral_profiles, init_linux_webkit_env_pre_threads, prepare_web_context,
    WebViewLaunchOptions,
};
use cael_shell::window::{
    build_zero_flash_window, toggle_always_on_top, window_hwnd, ZeroFlashWindowOptions,
};
use caeldir::config::{
    AppConfig, MAX_TREEMAP_TILES, MAX_ZOOM_PERCENT, MIN_TREEMAP_TILES, MIN_ZOOM_PERCENT,
};
use caeldir::html::build_index_html;
use caeldir::i18n::{build_export_locale_json, load_runtime_i18n};
use caeldir::ipc::{
    build_push_script, parse_ipc_request, AppEvent, IpcRequest, RecentItemMsg, ServerMessage,
};
use caeldir::scanner::{
    scan_directory_with_progress, validate_scan_root, DirQuery, DirTree, ScanError, SortColumn,
    SortDirection,
};
use caeldir::{APP_VERSION, META};
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::Fullscreen;
use wry::http::{header, Response, StatusCode};
use wry::WebViewBuilder;

const ICON_64_RGBA: &[u8] = include_bytes!("../assets/icon_64.rgba");
const ICON_128_PNG: &[u8] = include_bytes!("../assets/icon-128.png");
const APP_CSS: &str = include_str!("../assets/app.css");
const APP_JS: &str = include_str!("../assets/app.js");

struct CliArgs {
    new_window: bool,
    initial_folder: Option<PathBuf>,
}

enum PendingDialogKind {
    ExternalLink(String),
}

fn print_help(localizer: &Localizer) {
    let description = localizer.t("caeldir.app.description");
    println!(
        "{}",
        localizer.t_fmt(
            "caeldir.cli.help",
            &[
                ("app", META.display_name),
                ("version", APP_VERSION),
                ("description", description),
                ("slug", META.slug),
            ],
        )
    );
}

fn parse_cli_args() -> Option<CliArgs> {
    let mut new_window = false;
    let mut initial_folder: Option<PathBuf> = None;
    for arg in std::env::args_os().skip(1) {
        let s = arg.to_string_lossy();
        match s.as_ref() {
            "-h" | "--help" => {
                let (loc, _) = load_runtime_i18n("system");
                print_help(&loc);
                std::process::exit(0);
            }
            "-V" | "--version" => {
                println!("{} {}", META.display_name, APP_VERSION);
                std::process::exit(0);
            }
            "--register" => {
                let (loc, _) = load_runtime_i18n("system");
                if let Err(e) = windows_assoc::register(&META) {
                    eprintln!(
                        "{}",
                        loc.t_fmt(
                            "caeldir.cli.register_failed",
                            &[("app", META.display_name), ("error", e.as_str())],
                        )
                    );
                    std::process::exit(1);
                }
                println!(
                    "{}",
                    loc.t_fmt("caeldir.cli.registered", &[("app", META.display_name)])
                );
                std::process::exit(0);
            }
            "--unregister" => {
                let (loc, _) = load_runtime_i18n("system");
                if let Err(e) = windows_assoc::unregister(&META) {
                    eprintln!(
                        "{}",
                        loc.t_fmt(
                            "caeldir.cli.unregister_failed",
                            &[("app", META.display_name), ("error", e.as_str())],
                        )
                    );
                    std::process::exit(1);
                }
                println!(
                    "{}",
                    loc.t_fmt("caeldir.cli.unregistered", &[("app", META.display_name)])
                );
                std::process::exit(0);
            }
            "--new-window" => {
                new_window = true;
            }
            other if other.starts_with('-') && initial_folder.is_none() => {
                let (loc, _) = load_runtime_i18n("system");
                eprintln!(
                    "{}",
                    loc.t_fmt("caeldir.cli.unknown_option", &[("option", other)])
                );
                std::process::exit(2);
            }
            _ => {
                if initial_folder.is_none() {
                    initial_folder = Some(PathBuf::from(arg));
                }
            }
        }
    }
    Some(CliArgs {
        new_window,
        initial_folder,
    })
}

fn scan_error_headline(localizer: &Localizer, err: &ScanError) -> String {
    let key = match err {
        ScanError::InvalidRoot(_) => "caeldir.scan.err_invalid_root",
        ScanError::NotADirectory(_) => "caeldir.scan.err_not_a_directory",
        ScanError::SymlinkRoot(_) => "caeldir.scan.err_symlink_root",
        ScanError::Io(_) => "caeldir.scan.err_io",
        ScanError::Cancelled => "caeldir.scan.err_cancelled",
    };
    localizer.t(key).to_string()
}

fn ensure_safe_dir_with_base(base: Option<&Path>, dir: &Path) -> Result<(), String> {
    let raw = dir.to_string_lossy();
    if is_unc_or_device_path_str(&raw) || has_ntfs_ads_colon(dir) || symlink_targets_unc(dir) {
        return Err("Invalid directory path".to_string());
    }
    if let Some(b) = base {
        if has_relative_symlink_component(b, dir) {
            return Err("Invalid directory path".to_string());
        }
    }
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if is_symlink_or_reparse_path(dir, &meta) || !meta.file_type().is_dir() {
                return Err("Invalid directory path".to_string());
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir_all(dir).map_err(|err| err.to_string())?;
            if symlink_targets_unc(dir) {
                return Err("Invalid directory path".to_string());
            }
            if let Some(b) = base {
                if has_relative_symlink_component(b, dir) {
                    return Err("Invalid directory path".to_string());
                }
            }
            let meta = std::fs::symlink_metadata(dir).map_err(|err| err.to_string())?;
            if is_symlink_or_reparse_path(dir, &meta) || !meta.file_type().is_dir() {
                return Err("Invalid directory path".to_string());
            }
            Ok(())
        }
        Err(e) => Err(e.to_string()),
    }
}

fn ensure_safe_dir(dir: &Path) -> Result<(), String> {
    // `META.locales_dir()` is `<config_dir>/<publisher>/<app>/locales`; walk up three levels
    // so every existing app-owned component (`Cael`/`cael`, `CaelDIR`/`caeldir`, `locales`)
    // is checked without rejecting legitimate OS-level symlinks above `config_dir`.
    let base = dir.parent().and_then(Path::parent).and_then(Path::parent);
    ensure_safe_dir_with_base(base, dir)
}

fn is_allowed_protocol_navigation(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    if cfg!(target_os = "windows") {
        lower == "http://caeldir.localhost" || lower.starts_with("http://caeldir.localhost/")
    } else {
        lower == "caeldir://localhost" || lower.starts_with("caeldir://localhost/")
    }
}

fn push_msg(webview: &wry::WebView, msg: &ServerMessage<'_>) {
    let script = build_push_script(msg);
    let _ = webview.evaluate_script(&script);
}

fn recent_items_msg(cfg: &AppConfig) -> Vec<RecentItemMsg> {
    cfg.recent_dirs
        .iter()
        .map(|p| RecentItemMsg {
            path: p.clone(),
            display: strip_bidi_controls(p),
        })
        .collect()
}

fn theme_mode_str(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::System => "system",
        ThemeMode::Light => "light",
        ThemeMode::Dark => "dark",
    }
}

fn build_http_response(
    status: StatusCode,
    mime: &str,
    body: Vec<u8>,
) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .body(Cow::Owned(body))
        .unwrap_or_else(|_| {
            Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(Cow::Borrowed(&b"Internal error"[..]))
                .expect("fallback response")
        })
}

fn sanitize_title_fragment(raw: &str) -> String {
    strip_bidi_controls(raw)
        .chars()
        .filter(|c| !c.is_control() && !matches!(*c, '\u{2028}' | '\u{2029}'))
        .collect()
}

fn format_window_title(folder_name: Option<&str>) -> String {
    match folder_name
        .map(sanitize_title_fragment)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        Some(name) => format!("{} - {name}", META.display_name),
        None => META.display_name.to_string(),
    }
}

fn folder_basename_display(path: &Path) -> String {
    path.file_name()
        .map(|n| sanitize_title_fragment(&n.to_string_lossy()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| sanitize_title_fragment(&path.to_string_lossy()))
}

fn save_window_geometry(
    window: &tao::window::Window,
    base: &cael_shell::window::WindowGeometry,
    cfg_writer: &DebouncedConfigWriter<AppConfig>,
) {
    let is_max = window.is_maximized();
    let inner = window.inner_size().to_logical::<u32>(window.scale_factor());
    let pos = window.outer_position().ok();
    let mut geom = base.clone();
    geom.maximized = is_max;
    if !is_max {
        geom.width = Some(inner.width);
        geom.height = Some(inner.height);
        if let Some(p) = pos {
            geom.x = Some(p.x);
            geom.y = Some(p.y);
        }
    }
    geom.clamp();
    cfg_writer.schedule(move |c| {
        c.window = geom;
    });
}

#[allow(clippy::too_many_arguments)]
fn start_scan(
    path: PathBuf,
    scan_gen_counter: &Arc<AtomicU64>,
    proxy: &EventLoopProxy<AppEvent>,
    webview: &wry::WebView,
    window: &tao::window::Window,
    cfg: &mut AppConfig,
    cfg_writer: &DebouncedConfigWriter<AppConfig>,
    localizer: &Localizer,
    last_requested_root: &mut Option<PathBuf>,
    active_tree: &mut Option<Arc<DirTree>>,
    active_tree_gen: &mut u64,
) {
    let my_gen = scan_gen_counter.fetch_add(1, Ordering::AcqRel) + 1;
    *active_tree = None;
    *active_tree_gen = 0;
    match validate_scan_root(&path) {
        Ok(canon) => {
            let root_str = canon.to_string_lossy().into_owned();
            let root_display = strip_bidi_controls(&root_str);
            let folder_name = folder_basename_display(&canon);
            *last_requested_root = Some(canon.clone());
            cfg.record_recent_dir(&root_str);
            let recents_copy = cfg.recent_dirs.clone();
            cfg_writer.schedule(move |c| {
                c.recent_dirs = recents_copy;
            });
            window.set_title(&format_window_title(Some(&folder_name)));
            push_msg(
                webview,
                &ServerMessage::RecentUpdated {
                    items: recent_items_msg(cfg),
                },
            );
            push_msg(
                webview,
                &ServerMessage::ScanStarted {
                    scan_gen: my_gen,
                    root_display,
                },
            );

            let gen_ref = Arc::clone(scan_gen_counter);
            let p_progress = proxy.clone();
            let p_done = proxy.clone();
            let _ = std::thread::Builder::new()
                .name(format!("caeldir-scan-driver-{my_gen}"))
                .spawn(move || {
                    let result =
                        scan_directory_with_progress(&canon, gen_ref, my_gen, move |stats| {
                            let _ = p_progress.send_event(AppEvent::ScanProgress {
                                scan_gen: my_gen,
                                stats,
                            });
                        });
                    let _ = p_done.send_event(AppEvent::ScanComplete {
                        scan_gen: my_gen,
                        result: result.map(Box::new),
                    });
                });
        }
        Err(err) => {
            push_msg(
                webview,
                &ServerMessage::ScanError {
                    scan_gen: my_gen,
                    headline: scan_error_headline(localizer, &err),
                    detail: err.detail(),
                },
            );
        }
    }
}

fn ensure_file_exists_with_comment(path: &Path, header: &str) {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, header);
    }
}

fn main() {
    let Some(cli) = parse_cli_args() else {
        return;
    };

    let cfg_path = META.config_toml_path();
    let mut cfg: AppConfig = load_from(&cfg_path);

    // Must run BEFORE spawning any background threads or initializing GTK/EventLoop on Linux.
    init_linux_webkit_env_pre_threads(cfg.gpu_acceleration);

    let pipe_name = single_instance::default_pipe_name(&META);
    if !cli.new_window
        && single_instance::try_forward_to_existing(&pipe_name, cli.initial_folder.as_deref())
    {
        return;
    }

    cleanup_stale_ephemeral_profiles(&META);

    let event_loop = EventLoopBuilder::<AppEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    if !cli.new_window {
        let ipc_proxy = proxy.clone();
        single_instance::start_listener(&META, pipe_name, move |path| {
            let _ = ipc_proxy.send_event(AppEvent::OpenExternalFolder(path));
        });
    }

    let window = build_zero_flash_window(
        &event_loop,
        &ZeroFlashWindowOptions {
            title: META.display_name,
            default_size: (1160, 760),
            geometry: &cfg.window,
            always_on_top: cfg.always_on_top,
            icon_rgba64: Some(ICON_64_RGBA),
        },
    )
    .expect("create main window");

    let hwnd = window_hwnd(&window);
    let system_dark = windows_assoc::is_system_dark_mode();
    let bg_rgb = apply_window_appearance(
        hwnd,
        &META,
        cfg.theme_mode,
        &cfg.color_theme,
        system_dark,
        cfg.match_titlebar_color,
        cfg.mica_backdrop,
    );

    let launch_opts = WebViewLaunchOptions {
        ephemeral: true,
        gpu_acceleration: cfg.gpu_acceleration,
        devtools: cfg!(debug_assertions),
    };
    let (mut web_context, mut ephemeral_guard) = prepare_web_context(&META, &launch_opts);

    let initial_cfg_snapshot = cfg.clone();
    let (mut localizer, _initial_i18n_payload) = load_runtime_i18n(&cfg.language);
    let shared_language = Arc::new(Mutex::new(cfg.language.clone()));
    let proto_language = Arc::clone(&shared_language);
    let user_fonts = Arc::new(UserFontStore::new());
    user_fonts.reload(&META.fonts_dir(), &AppMeta::shared_fonts_dir());
    let proto_user_fonts = Arc::clone(&user_fonts);
    let initial_folder_arg = cli.initial_folder.clone();
    let is_registered_boot = windows_assoc::is_registered(&META);
    let ipc_proxy = proxy.clone();

    #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
    let mut builder = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_background_color((bg_rgb.0, bg_rgb.1, bg_rgb.2, 255))
        .with_devtools(launch_opts.devtools)
        .with_custom_protocol(META.slug.to_string(), move |_id, request| {
            let path = request.uri().path();
            if let Some(asset) = resolve_cael_asset(path, Some(&proto_user_fonts)) {
                return build_asset_response(200, asset.mime, asset.bytes);
            }
            match path {
                "/" | "/index.html" => {
                    let initial_disp = initial_folder_arg
                        .as_deref()
                        .map(|p| p.to_string_lossy().into_owned());
                    let current_lang = proto_language
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_else(|_| initial_cfg_snapshot.language.clone());
                    let (proto_loc, proto_i18n) = load_runtime_i18n(&current_lang);
                    let mut cfg_snapshot = initial_cfg_snapshot.clone();
                    cfg_snapshot.language = current_lang;
                    let user_fonts_snap = proto_user_fonts.snapshot();
                    let html = build_index_html(
                        &cfg_snapshot,
                        windows_assoc::is_system_dark_mode(),
                        initial_disp.as_deref(),
                        is_registered_boot,
                        &proto_loc,
                        proto_i18n,
                        &user_fonts_snap,
                    );
                    build_http_response(
                        StatusCode::OK,
                        "text/html; charset=utf-8",
                        html.into_bytes(),
                    )
                }
                "/app.css" => build_http_response(
                    StatusCode::OK,
                    "text/css; charset=utf-8",
                    APP_CSS.as_bytes().to_vec(),
                ),
                "/app.js" => build_http_response(
                    StatusCode::OK,
                    "application/javascript; charset=utf-8",
                    APP_JS.as_bytes().to_vec(),
                ),
                "/icon-128.png" => {
                    build_http_response(StatusCode::OK, "image/png", ICON_128_PNG.to_vec())
                }
                _ => build_http_response(
                    StatusCode::NOT_FOUND,
                    "text/plain; charset=utf-8",
                    b"Not found".to_vec(),
                ),
            }
        })
        .with_ipc_handler(move |req| {
            let uri_str = req.uri().to_string();
            if is_allowed_protocol_navigation(&uri_str) {
                if let Some(parsed) = parse_ipc_request(req.body()) {
                    let _ = ipc_proxy.send_event(AppEvent::Ipc(parsed));
                }
            }
        })
        .with_incognito(launch_opts.ephemeral)
        .with_drag_drop_handler(|_| false)
        .with_navigation_handler(|url| is_allowed_protocol_navigation(&url))
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny);

    #[cfg(target_os = "windows")]
    {
        use wry::WebViewBuilderExtWindows;
        let browser_args = build_webview2_browser_args(cfg.gpu_acceleration);
        builder = builder
            .with_additional_browser_args(&browser_args)
            .with_browser_accelerator_keys(false)
            .with_default_context_menus(false)
            .with_theme(cael_shell::appearance::to_wry_theme(cfg.theme_mode));
    }

    let start_url = if cfg!(target_os = "windows") {
        "http://caeldir.localhost/"
    } else {
        "caeldir://localhost/"
    };
    let webview = builder
        .with_url(start_url)
        .build(&window)
        .expect("build webview");

    #[cfg(target_os = "windows")]
    cael_shell::webview::tune_webview2_runtime(&webview);

    let cfg_writer = DebouncedConfigWriter::<AppConfig>::new(cfg_path);
    let scan_gen_counter = Arc::new(AtomicU64::new(0));
    let mut active_tree: Option<Arc<DirTree>> = None;
    let mut active_tree_gen: u64 = 0;
    let mut last_requested_root: Option<PathBuf> = cli.initial_folder.clone();
    let mut pending_dialogs = PendingDialogGuard::<PendingDialogKind>::new();
    let mut nav_version: u64 = 1;
    let mut webview_opt = Some(webview);
    let mut web_context_opt = Some(web_context);
    let mut window_shown = false;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::NewEvents(StartCause::Init) => {
                if !window_shown {
                    window.set_visible(true);
                    window_shown = true;
                }
            }
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => {
                    save_window_geometry(&window, &cfg.window, &cfg_writer);
                    *control_flow = ControlFlow::Exit;
                }
                WindowEvent::ThemeChanged(_) => {
                    let _ = proxy.send_event(AppEvent::SystemThemeChanged);
                }
                _ => {}
            },
            Event::UserEvent(app_event) => {
                let Some(ref wv) = webview_opt else {
                    return;
                };
                match app_event {
                    AppEvent::SystemThemeChanged => {
                        if cfg.theme_mode == ThemeMode::System {
                            let sys_dark = windows_assoc::is_system_dark_mode();
                            let _ = apply_window_appearance(
                                hwnd,
                                &META,
                                cfg.theme_mode,
                                &cfg.color_theme,
                                sys_dark,
                                cfg.match_titlebar_color,
                                cfg.mica_backdrop,
                            );
                            let css = render_theme_style_payload(
                                &META,
                                &cfg.color_theme,
                                &cfg.accent_light,
                                &cfg.accent_dark,
                            );
                            push_msg(
                                wv,
                                &ServerMessage::ThemeApplied {
                                    effective_theme: effective_theme_str(cfg.theme_mode, sys_dark),
                                    theme_mode: theme_mode_str(cfg.theme_mode),
                                    color_theme: &cfg.color_theme,
                                    boost_contrast: cfg.boost_contrast,
                                    backdrop_blur: cfg.backdrop_blur,
                                    css: &css,
                                },
                            );
                        }
                    }
                    AppEvent::OpenExternalFolder(path_opt) => {
                        window.set_minimized(false);
                        window.set_focus();
                        if let Some(p) = path_opt {
                            nav_version = nav_version.wrapping_add(1);
                            pending_dialogs.clear();
                            start_scan(
                                p,
                                &scan_gen_counter,
                                &proxy,
                                wv,
                                &window,
                                &mut cfg,
                                &cfg_writer,
                                &localizer,
                                &mut last_requested_root,
                                &mut active_tree,
                                &mut active_tree_gen,
                            );
                        }
                    }
                    AppEvent::ScanProgress { scan_gen, stats } => {
                        if scan_gen == scan_gen_counter.load(Ordering::Acquire) {
                            push_msg(wv, &ServerMessage::ScanProgress { scan_gen, stats });
                        }
                    }
                    AppEvent::ScanComplete { scan_gen, result } => {
                        if scan_gen != scan_gen_counter.load(Ordering::Acquire) {
                            return;
                        }
                        match result {
                            Ok(boxed_tree) => {
                                let tree = Arc::from(*boxed_tree);
                                let listing = tree.query_dir(&DirQuery {
                                    dir_id: 0,
                                    sort_col: SortColumn::Size,
                                    sort_dir: SortDirection::Desc,
                                    show_hidden: cfg.show_hidden,
                                    treemap_max_tiles: cfg.treemap_max_tiles,
                                    ..Default::default()
                                });
                                let root_path = tree.root_path.to_string_lossy().into_owned();
                                let root_display = tree.root_display.clone();
                                let folder_name = tree
                                    .nodes
                                    .first()
                                    .map(|n| n.name_display.as_str())
                                    .filter(|s| !s.is_empty());
                                let stats = tree.stats;
                                active_tree_gen = scan_gen;
                                window.set_title(&format_window_title(folder_name));
                                push_msg(
                                    wv,
                                    &ServerMessage::ScanComplete {
                                        scan_gen,
                                        root_path,
                                        root_display,
                                        stats,
                                        extensions: &tree.extensions,
                                        listing,
                                    },
                                );
                                active_tree = Some(tree);
                            }
                            Err(caeldir::scanner::ScanError::Cancelled) => {
                                window.set_title(&format_window_title(None));
                                push_msg(wv, &ServerMessage::ScanCancelled { scan_gen });
                            }
                            Err(err) => {
                                window.set_title(&format_window_title(None));
                                push_msg(
                                    wv,
                                    &ServerMessage::ScanError {
                                        scan_gen,
                                        headline: scan_error_headline(&localizer, &err),
                                        detail: err.detail(),
                                    },
                                );
                            }
                        }
                    }
                    AppEvent::UpdateChecked(result) => {
                        push_msg(wv, &ServerMessage::UpdateResult { result: &result });
                    }
                    AppEvent::FontsListed(fonts) => {
                        push_msg(wv, &ServerMessage::FontsListed { fonts });
                    }
                    AppEvent::Ipc(req) => match req {
                        IpcRequest::Ready => {
                            if let Some(folder) = cli.initial_folder.clone() {
                                if active_tree.is_none() {
                                    start_scan(
                                        folder,
                                        &scan_gen_counter,
                                        &proxy,
                                        wv,
                                        &window,
                                        &mut cfg,
                                        &cfg_writer,
                                        &localizer,
                                        &mut last_requested_root,
                                        &mut active_tree,
                                        &mut active_tree_gen,
                                    );
                                }
                            }
                        }
                        IpcRequest::ChooseFolder => {
                            if let Some(folder) = rfd::FileDialog::new()
                                .set_title(localizer.t("caeldir.dialog.choose_folder_title"))
                                .pick_folder()
                            {
                                nav_version = nav_version.wrapping_add(1);
                                pending_dialogs.clear();
                                start_scan(
                                    folder,
                                    &scan_gen_counter,
                                    &proxy,
                                    wv,
                                    &window,
                                    &mut cfg,
                                    &cfg_writer,
                                    &localizer,
                                    &mut last_requested_root,
                                    &mut active_tree,
                                    &mut active_tree_gen,
                                );
                            }
                        }
                        IpcRequest::OpenFolder { path } => {
                            nav_version = nav_version.wrapping_add(1);
                            pending_dialogs.clear();
                            start_scan(
                                PathBuf::from(path),
                                &scan_gen_counter,
                                &proxy,
                                wv,
                                &window,
                                &mut cfg,
                                &cfg_writer,
                                &localizer,
                                &mut last_requested_root,
                                &mut active_tree,
                                &mut active_tree_gen,
                            );
                        }
                        IpcRequest::Rescan => {
                            if let Some(root) = last_requested_root.clone() {
                                start_scan(
                                    root,
                                    &scan_gen_counter,
                                    &proxy,
                                    wv,
                                    &window,
                                    &mut cfg,
                                    &cfg_writer,
                                    &localizer,
                                    &mut last_requested_root,
                                    &mut active_tree,
                                    &mut active_tree_gen,
                                );
                            }
                        }
                        IpcRequest::CancelScan => {
                            let cancelled_gen = scan_gen_counter.fetch_add(1, Ordering::AcqRel);
                            active_tree = None;
                            active_tree_gen = 0;
                            window.set_title(&format_window_title(None));
                            push_msg(
                                wv,
                                &ServerMessage::ScanCancelled {
                                    scan_gen: cancelled_gen,
                                },
                            );
                        }
                        IpcRequest::QueryDir {
                            query_id,
                            scan_gen,
                            dir_id,
                            sort_col,
                            sort_dir,
                            filter_text,
                            filter_ext,
                            min_size,
                            expanded_ids,
                            offset,
                            limit,
                        } => {
                            if scan_gen != active_tree_gen {
                                return;
                            }
                            if let Some(ref tree) = active_tree {
                                let listing = tree.query_dir(&DirQuery {
                                    dir_id,
                                    sort_col,
                                    sort_dir,
                                    filter_text,
                                    filter_ext,
                                    min_size,
                                    show_hidden: cfg.show_hidden,
                                    treemap_max_tiles: cfg.treemap_max_tiles,
                                    expanded_ids,
                                    offset,
                                    limit,
                                });
                                push_msg(
                                    wv,
                                    &ServerMessage::DirListing {
                                        query_id,
                                        scan_gen,
                                        listing,
                                    },
                                );
                            }
                        }
                        IpcRequest::RevealItem { scan_gen, node_id } => {
                            if scan_gen != active_tree_gen {
                                return;
                            }
                            if let Some(ref tree) = active_tree {
                                match tree.validate_reveal_target(node_id) {
                                    Ok(canon) => {
                                        if let Err(e) = windows_assoc::reveal_in_explorer(&canon) {
                                            push_msg(
                                                wv,
                                                &ServerMessage::Dialog {
                                                    spec: AppDialogSpec::notice_i18n(
                                                        &localizer,
                                                        "warning",
                                                        localizer.t(
                                                            "caeldir.dialog.reveal_failed_title",
                                                        ),
                                                        e,
                                                        None,
                                                    ),
                                                },
                                            );
                                        }
                                    }
                                    Err(msg) => {
                                        push_msg(
                                            wv,
                                            &ServerMessage::Dialog {
                                                spec: AppDialogSpec::notice_i18n(
                                                    &localizer,
                                                    "warning",
                                                    localizer
                                                        .t("caeldir.dialog.reveal_blocked_title"),
                                                    msg,
                                                    None,
                                                ),
                                            },
                                        );
                                    }
                                }
                            }
                        }
                        IpcRequest::CopyPath { scan_gen, node_id } => {
                            if scan_gen != active_tree_gen {
                                return;
                            }
                            if let Some(ref tree) = active_tree {
                                if let Some(path) = tree.node_path(node_id) {
                                    push_msg(
                                        wv,
                                        &ServerMessage::PathToCopy {
                                            path: path.to_string_lossy().into_owned(),
                                        },
                                    );
                                }
                            }
                        }
                        IpcRequest::SetPref { key, value } => {
                            let mut reapply_theme = false;
                            match key.as_str() {
                                "theme_mode" => {
                                    if let Some(s) = value.as_str() {
                                        cfg.theme_mode = match s {
                                            "light" => ThemeMode::Light,
                                            "dark" => ThemeMode::Dark,
                                            _ => ThemeMode::System,
                                        };
                                        reapply_theme = true;
                                    }
                                }
                                "color_theme" => {
                                    if let Some(s) = value.as_str() {
                                        cfg.color_theme = sanitize_theme_id(s);
                                        reapply_theme = true;
                                    }
                                }
                                "accent_light" => {
                                    if let Some(s) = value.as_str() {
                                        cfg.accent_light = sanitize_accent_pref(s);
                                        reapply_theme = true;
                                    }
                                }
                                "accent_dark" => {
                                    if let Some(s) = value.as_str() {
                                        cfg.accent_dark = sanitize_accent_pref(s);
                                        reapply_theme = true;
                                    }
                                }
                                "ui_font" => {
                                    if let Some(s) = value.as_str() {
                                        cfg.ui_font = sanitize_font_pref(s);
                                    }
                                }
                                "mono_font" => {
                                    if let Some(s) = value.as_str() {
                                        cfg.mono_font = sanitize_font_pref(s);
                                    }
                                }
                                "boost_contrast" => {
                                    if let Some(b) = value.as_bool() {
                                        cfg.boost_contrast = b;
                                        reapply_theme = true;
                                    }
                                }
                                "backdrop_blur" => {
                                    if let Some(b) = value.as_bool() {
                                        cfg.backdrop_blur = b;
                                        reapply_theme = true;
                                    }
                                }
                                "match_titlebar_color" => {
                                    if let Some(b) = value.as_bool() {
                                        cfg.match_titlebar_color = b;
                                        reapply_theme = true;
                                    }
                                }
                                "mica_backdrop" => {
                                    if let Some(b) = value.as_bool() {
                                        cfg.mica_backdrop = b;
                                        reapply_theme = true;
                                    }
                                }
                                "gpu_acceleration" => {
                                    if let Some(b) = value.as_bool() {
                                        cfg.gpu_acceleration = b;
                                    }
                                }
                                "show_ram_metrics" => {
                                    if let Some(b) = value.as_bool() {
                                        cfg.show_ram_metrics = b;
                                    }
                                }
                                "always_on_top" => {
                                    if let Some(b) = value.as_bool() {
                                        cfg.always_on_top = b;
                                        window.set_always_on_top(b);
                                    }
                                }
                                "show_hidden" => {
                                    if let Some(b) = value.as_bool() {
                                        cfg.show_hidden = b;
                                    }
                                }
                                "treemap_max_tiles" => {
                                    if let Some(n) = value.as_u64() {
                                        cfg.treemap_max_tiles = (n as usize)
                                            .clamp(MIN_TREEMAP_TILES, MAX_TREEMAP_TILES);
                                    }
                                }
                                "zoom_percent" => {
                                    if let Some(n) = value.as_u64() {
                                        cfg.zoom_percent =
                                            (n as u32).clamp(MIN_ZOOM_PERCENT, MAX_ZOOM_PERCENT);
                                    }
                                }
                                _ => {}
                            }
                            let snapshot = cfg.clone();
                            cfg_writer.schedule(move |c| {
                                c.theme_mode = snapshot.theme_mode;
                                c.color_theme = snapshot.color_theme;
                                c.accent_light = snapshot.accent_light;
                                c.accent_dark = snapshot.accent_dark;
                                c.ui_font = snapshot.ui_font;
                                c.mono_font = snapshot.mono_font;
                                c.boost_contrast = snapshot.boost_contrast;
                                c.backdrop_blur = snapshot.backdrop_blur;
                                c.match_titlebar_color = snapshot.match_titlebar_color;
                                c.mica_backdrop = snapshot.mica_backdrop;
                                c.gpu_acceleration = snapshot.gpu_acceleration;
                                c.show_ram_metrics = snapshot.show_ram_metrics;
                                c.always_on_top = snapshot.always_on_top;
                                c.show_hidden = snapshot.show_hidden;
                                c.treemap_max_tiles = snapshot.treemap_max_tiles;
                                c.zoom_percent = snapshot.zoom_percent;
                            });
                            if reapply_theme {
                                let sys_dark = windows_assoc::is_system_dark_mode();
                                let _ = apply_window_appearance(
                                    hwnd,
                                    &META,
                                    cfg.theme_mode,
                                    &cfg.color_theme,
                                    sys_dark,
                                    cfg.match_titlebar_color,
                                    cfg.mica_backdrop,
                                );
                                let css = render_theme_style_payload(
                                    &META,
                                    &cfg.color_theme,
                                    &cfg.accent_light,
                                    &cfg.accent_dark,
                                );
                                push_msg(
                                    wv,
                                    &ServerMessage::ThemeApplied {
                                        effective_theme: effective_theme_str(
                                            cfg.theme_mode,
                                            sys_dark,
                                        ),
                                        theme_mode: theme_mode_str(cfg.theme_mode),
                                        color_theme: &cfg.color_theme,
                                        boost_contrast: cfg.boost_contrast,
                                        backdrop_blur: cfg.backdrop_blur,
                                        css: &css,
                                    },
                                );
                            }
                            push_msg(wv, &ServerMessage::ConfigUpdated { config: &cfg });
                        }
                        IpcRequest::OpenThemesDir => {
                            let dir = META.themes_dir();
                            let open_res = ensure_safe_dir(&dir)
                                .and_then(|()| windows_assoc::open_folder(&dir));
                            if let Err(err) = open_res {
                                push_msg(
                                    wv,
                                    &ServerMessage::Dialog {
                                        spec: AppDialogSpec::notice_i18n(
                                            &localizer,
                                            "warning",
                                            localizer.t("common.dialog.notice_title"),
                                            err,
                                            None,
                                        ),
                                    },
                                );
                            }
                        }
                        IpcRequest::OpenCustomCss => {
                            let path = META.custom_css_path();
                            ensure_file_exists_with_comment(
                                &path,
                                "/* CaelDIR custom CSS overrides */\n",
                            );
                            let _ = windows_assoc::reveal_in_explorer(&path);
                        }
                        IpcRequest::ReloadThemes => {
                            invalidate_themes_cache();
                            let catalog = load_themes(&META);
                            let css = render_theme_style_payload(
                                &META,
                                &cfg.color_theme,
                                &cfg.accent_light,
                                &cfg.accent_dark,
                            );
                            push_msg(
                                wv,
                                &ServerMessage::ThemesReloaded {
                                    themes: catalog.themes,
                                    theme_warnings: catalog.warnings,
                                    css: &css,
                                },
                            );
                            push_msg(
                                wv,
                                &ServerMessage::Toast {
                                    message: localizer.t("common.prefs.theme.reloaded").to_string(),
                                },
                            );
                        }
                        IpcRequest::ExportTheme => {
                            let (suggested, css) = build_export_theme_css(&META, &cfg.color_theme);
                            let dir = META.themes_dir();
                            let mut dialog = rfd::FileDialog::new()
                                .add_filter("CSS", &["css"])
                                .set_file_name(&suggested);
                            if ensure_safe_dir(&dir).is_ok() {
                                dialog = dialog.set_directory(&dir);
                            }
                            if let Some(target) = dialog.save_file() {
                                match write_exported_theme_atomic(&target, &css) {
                                    Ok(()) => {
                                        let fname = target
                                            .to_string_lossy()
                                            .rsplit(['/', '\\'])
                                            .next()
                                            .map(strip_bidi_controls)
                                            .unwrap_or_else(|| suggested.clone());
                                        push_msg(
                                            wv,
                                            &ServerMessage::Toast {
                                                message: localizer.t_fmt(
                                                    "common.prefs.theme.exported",
                                                    &[("file", fname.as_str())],
                                                ),
                                            },
                                        );
                                    }
                                    Err(err) => {
                                        push_msg(
                                            wv,
                                            &ServerMessage::Dialog {
                                                spec: AppDialogSpec::notice_i18n(
                                                    &localizer,
                                                    "warning",
                                                    localizer.t("common.dialog.notice_title"),
                                                    err,
                                                    None,
                                                ),
                                            },
                                        );
                                    }
                                }
                            }
                        }
                        IpcRequest::ListFonts => {
                            let p = proxy.clone();
                            let _ = std::thread::Builder::new()
                                .name("caeldir-fonts".to_string())
                                .spawn(move || {
                                    let fonts = list_system_fonts();
                                    let _ = p.send_event(AppEvent::FontsListed(fonts));
                                });
                        }
                        IpcRequest::ReloadFonts => {
                            let payload =
                                user_fonts.reload(&META.fonts_dir(), &AppMeta::shared_fonts_dir());
                            push_msg(
                                wv,
                                &ServerMessage::UserFontsUpdated {
                                    user_fonts: payload,
                                },
                            );
                            push_msg(
                                wv,
                                &ServerMessage::Toast {
                                    message: localizer.t("common.prefs.font.reloaded").to_string(),
                                },
                            );
                        }
                        IpcRequest::OpenFontsFolder => {
                            let dir = META.fonts_dir();
                            let open_res = cael_core::util::ensure_safe_dir(&dir)
                                .and_then(|()| windows_assoc::open_folder(&dir));
                            if let Err(err) = open_res {
                                push_msg(
                                    wv,
                                    &ServerMessage::Dialog {
                                        spec: AppDialogSpec::notice_i18n(
                                            &localizer,
                                            "warning",
                                            localizer.t("common.dialog.notice_title"),
                                            err,
                                            None,
                                        ),
                                    },
                                );
                            }
                        }
                        IpcRequest::SetLanguage { language } => {
                            let next_lang = sanitize_config_language(&language);
                            cfg.language = next_lang.clone();
                            if let Ok(mut guard) = shared_language.lock() {
                                *guard = next_lang.clone();
                            }
                            cfg_writer.schedule(move |c| {
                                c.language = next_lang;
                            });
                            let (new_localizer, i18n_payload) = load_runtime_i18n(&cfg.language);
                            let lang_label = i18n_payload
                                .available_locales
                                .iter()
                                .find(|s| s.code == i18n_payload.active_locale)
                                .map(|s| s.native_name.clone())
                                .unwrap_or_else(|| i18n_payload.active_locale.clone());
                            localizer = new_localizer;
                            push_msg(wv, &ServerMessage::ConfigUpdated { config: &cfg });
                            push_msg(wv, &ServerMessage::I18nUpdated { i18n: i18n_payload });
                            push_msg(
                                wv,
                                &ServerMessage::Toast {
                                    message: localizer.t_fmt(
                                        "common.prefs.language.changed",
                                        &[("language", lang_label.as_str())],
                                    ),
                                },
                            );
                        }
                        IpcRequest::ReloadLocales => {
                            let (new_localizer, i18n_payload) = load_runtime_i18n(&cfg.language);
                            localizer = new_localizer;
                            push_msg(wv, &ServerMessage::I18nUpdated { i18n: i18n_payload });
                            push_msg(
                                wv,
                                &ServerMessage::Toast {
                                    message: localizer
                                        .t("common.prefs.language.reloaded")
                                        .to_string(),
                                },
                            );
                        }
                        IpcRequest::OpenLocalesFolder => {
                            let dir = META.locales_dir();
                            let open_res = ensure_safe_dir(&dir)
                                .and_then(|()| windows_assoc::open_folder(&dir));
                            if let Err(err) = open_res {
                                push_msg(
                                    wv,
                                    &ServerMessage::Dialog {
                                        spec: AppDialogSpec::notice_i18n(
                                            &localizer,
                                            "warning",
                                            localizer.t("common.dialog.notice_title"),
                                            err,
                                            None,
                                        ),
                                    },
                                );
                            }
                        }
                        IpcRequest::ExportLocaleTemplate { mode } => {
                            match build_export_locale_json(&mode, &cfg.language) {
                                Ok((suggested, json)) => {
                                    let dir = META.locales_dir();
                                    let mut dialog = rfd::FileDialog::new()
                                        .add_filter("JSON", &["json"])
                                        .set_file_name(&suggested);
                                    if ensure_safe_dir(&dir).is_ok() {
                                        dialog = dialog.set_directory(&dir);
                                    }
                                    if let Some(target) = dialog.save_file() {
                                        match write_exported_locale_atomic(&target, &json) {
                                            Ok(()) => {
                                                push_msg(
                                                    wv,
                                                    &ServerMessage::Toast {
                                                        message: strip_bidi_controls(
                                                            &target.to_string_lossy(),
                                                        ),
                                                    },
                                                );
                                            }
                                            Err(err) => {
                                                push_msg(
                                                    wv,
                                                    &ServerMessage::Dialog {
                                                        spec: AppDialogSpec::notice_i18n(
                                                            &localizer,
                                                            "warning",
                                                            localizer
                                                                .t("common.dialog.notice_title"),
                                                            err.to_string(),
                                                            None,
                                                        ),
                                                    },
                                                );
                                            }
                                        }
                                    }
                                }
                                Err(err) => {
                                    push_msg(
                                        wv,
                                        &ServerMessage::Dialog {
                                            spec: AppDialogSpec::notice_i18n(
                                                &localizer,
                                                "warning",
                                                localizer.t("common.dialog.notice_title"),
                                                err,
                                                None,
                                            ),
                                        },
                                    );
                                }
                            }
                        }
                        IpcRequest::ToggleAlwaysOnTop => {
                            let mut cur = cfg.always_on_top;
                            let next = toggle_always_on_top(&window, &mut cur);
                            cfg.always_on_top = next;
                            cfg_writer.schedule(move |c| {
                                c.always_on_top = next;
                            });
                            push_msg(wv, &ServerMessage::ConfigUpdated { config: &cfg });
                        }
                        IpcRequest::ToggleFullscreen => {
                            if window.fullscreen().is_some() {
                                window.set_fullscreen(None);
                            } else {
                                window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                            }
                        }
                        IpcRequest::CheckUpdates => {
                            use std::sync::atomic::{AtomicBool, Ordering};
                            static UPDATE_CHECK_INFLIGHT: AtomicBool = AtomicBool::new(false);
                            struct Guard;
                            impl Drop for Guard {
                                fn drop(&mut self) {
                                    UPDATE_CHECK_INFLIGHT.store(false, Ordering::Release);
                                }
                            }
                            if !UPDATE_CHECK_INFLIGHT.swap(true, Ordering::AcqRel) {
                                let p = proxy.clone();
                                let spawned = std::thread::Builder::new()
                                    .name("caeldir-updater".to_string())
                                    .spawn(move || {
                                        let _guard = Guard;
                                        let res = check_for_updates(&META, APP_VERSION);
                                        let _ = p.send_event(AppEvent::UpdateChecked(res));
                                    });
                                if spawned.is_err() {
                                    UPDATE_CHECK_INFLIGHT.store(false, Ordering::Release);
                                }
                            }
                        }
                        IpcRequest::OpenExternal { url } => {
                            let trimmed = url.trim().to_string();
                            let lower = trimmed.to_ascii_lowercase();
                            if !(lower.starts_with("http://")
                                || lower.starts_with("https://")
                                || lower.starts_with("mailto:"))
                            {
                                return;
                            }
                            let id = pending_dialogs.alloc_id();
                            let spec =
                                AppDialogSpec::confirm_external_link_i18n(&localizer, id, &trimmed);
                            pending_dialogs.set(
                                id,
                                nav_version,
                                0,
                                PendingDialogKind::ExternalLink(trimmed),
                            );
                            push_msg(wv, &ServerMessage::Dialog { spec });
                        }
                        IpcRequest::DialogResponse { id, choice } => {
                            if let Some(PendingDialogKind::ExternalLink(url)) =
                                pending_dialogs.take_matching(id, nav_version, 0, |_| true)
                            {
                                if choice == "open" {
                                    let _ = windows_assoc::open_external_url(&url);
                                }
                            }
                        }
                        IpcRequest::RequestRamMetrics => {
                            if cfg.show_ram_metrics {
                                let metrics = sample_memory_metrics();
                                push_msg(wv, &ServerMessage::RamMetrics { metrics });
                            }
                        }
                        IpcRequest::ClearRecent => {
                            cfg.recent_dirs.clear();
                            cfg_writer.schedule(|c| {
                                c.recent_dirs.clear();
                            });
                            push_msg(wv, &ServerMessage::RecentUpdated { items: Vec::new() });
                        }
                        IpcRequest::Exit => {
                            save_window_geometry(&window, &cfg.window, &cfg_writer);
                            *control_flow = ControlFlow::Exit;
                        }
                    },
                }
            }
            Event::LoopDestroyed => {
                // Flush pending config saves first, then drop WebView & WebContext before
                // removing the per-process ephemeral WebView2 profile directory.
                cfg_writer.flush();
                drop(webview_opt.take());
                drop(web_context_opt.take());
                ephemeral_guard.cleanup_now();
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn try_create_dir_symlink(target: &Path, link: &Path) -> bool {
        std::os::unix::fs::symlink(target, link).is_ok()
    }

    #[cfg(windows)]
    fn try_create_dir_symlink(target: &Path, link: &Path) -> bool {
        match std::os::windows::fs::symlink_dir(target, link) {
            Ok(()) => true,
            Err(err) if err.raw_os_error() == Some(1314) => {
                eprintln!("Skipping symlink test on Windows without symlink privilege: {err}");
                false
            }
            Err(err) => {
                eprintln!("Skipping symlink test on Windows: {err}");
                false
            }
        }
    }

    #[test]
    fn ensure_safe_dir_rejects_unc_and_device_paths() {
        for bad in [
            r"\\server\share\Cael\CaelDIR\locales",
            r"\\?\UNC\server\share\Cael\CaelDIR\locales",
            r"//server/share/Cael/CaelDIR/locales",
            r"\\.\pipe\caeldir",
        ] {
            let p = Path::new(bad);
            assert!(
                ensure_safe_dir(p).is_err(),
                "expected UNC/device rejection for {bad}"
            );
        }
    }

    #[test]
    fn ensure_safe_dir_rejects_ntfs_ads_colon() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let ads = tmp
            .path()
            .join("Cael")
            .join("CaelDIR")
            .join("locales:stream");
        assert!(ensure_safe_dir(&ads).is_err());
        assert!(ensure_safe_dir(Path::new(r"C:\safe\Cael\CaelDIR\locales:ads")).is_err());
    }

    #[test]
    fn ensure_safe_dir_creates_and_accepts_regular_dir() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let target = tmp.path().join("Cael").join("CaelDIR").join("locales");
        assert!(ensure_safe_dir_with_base(Some(tmp.path()), &target).is_ok());
        assert!(target.is_dir());
        assert!(ensure_safe_dir_with_base(Some(tmp.path()), &target).is_ok());
    }

    #[test]
    fn ensure_safe_dir_rejects_regular_file() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let app_dir = tmp.path().join("Cael").join("CaelDIR");
        std::fs::create_dir_all(&app_dir).expect("create app dir");
        let file_path = app_dir.join("locales");
        std::fs::write(&file_path, b"not a directory").expect("write file");
        assert!(ensure_safe_dir_with_base(Some(tmp.path()), &file_path).is_err());
    }

    #[test]
    fn ensure_safe_dir_rejects_symlink_in_app_owned_tail() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let real_dir = tmp.path().join("outside");
        std::fs::create_dir_all(&real_dir).expect("create real dir");
        let pub_link = tmp.path().join("Cael");
        if !try_create_dir_symlink(&real_dir, &pub_link) {
            return;
        }
        let target = pub_link.join("CaelDIR").join("locales");
        assert!(ensure_safe_dir_with_base(Some(tmp.path()), &target).is_err());
        assert!(
            !real_dir.join("CaelDIR").exists(),
            "create_dir_all must not follow a symlinked publisher dir"
        );
    }

    #[test]
    fn ensure_safe_dir_rejects_symlink_leaf() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let real_dir = tmp.path().join("real_locales");
        std::fs::create_dir_all(&real_dir).expect("create real dir");
        let app_dir = tmp.path().join("Cael").join("CaelDIR");
        std::fs::create_dir_all(&app_dir).expect("create app dir");
        let leaf_link = app_dir.join("locales");
        if !try_create_dir_symlink(&real_dir, &leaf_link) {
            return;
        }
        assert!(ensure_safe_dir_with_base(Some(tmp.path()), &leaf_link).is_err());
    }
}
