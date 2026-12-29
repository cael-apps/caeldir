(() => {
  "use strict";

  const ALL_LOCALES = window.__MOCK_LOCALES || {};
  const THEMES = Array.isArray(window.__MOCK_THEMES) ? window.__MOCK_THEMES : [];
  const FIXTURE = window.__MOCK_FIXTURE || {};

  const M = {
    calls: [],
    config: {
      theme_mode: "system",
      color_theme: "default",
      accent_light: "default",
      accent_dark: "default",
      ui_font: "default",
      mono_font: "default",
      boost_contrast: false,
      backdrop_blur: false,
      match_titlebar_color: true,
      mica_backdrop: false,
      gpu_acceleration: false,
      show_ram_metrics: false,
      always_on_top: false,
      show_hidden: false,
      treemap_max_tiles: 24,
      zoom_percent: 100,
      language: "system",
    },
    themes: THEMES.map((t) => ({ id: t.id, name: t.name, is_user: Boolean(t.is_user) })),
    themeWarnings: [],
    userFonts: { generation: 1, families: [], faces: [], warnings: [] },
    systemFonts: { all: ["Arial", "Georgia", "Segoe UI"], monospace: ["Consolas", "Courier New"] },
    systemDark: false,
  };
  window.__MOCK = M;

  function emit(msg) {
    setTimeout(() => {
      if (typeof window.__caelReceive === "function") {
        window.__caelReceive(msg);
      }
    }, 0);
  }

  function themeCssFor(id) {
    const found = THEMES.find((t) => t.id === id) || THEMES[0];
    return found && typeof found.css === "string" ? found.css : "";
  }

  function resolveEffective() {
    if (M.config.theme_mode === "dark") return "dark";
    if (M.config.theme_mode === "light") return "light";
    return M.systemDark ? "dark" : "light";
  }

  function localePayloadFor(lang) {
    const code = !lang || lang === "system" ? "en-US" : lang;
    const base = ALL_LOCALES[code] || ALL_LOCALES["en-US"];
    if (!base) return null;
    return { ...base, config_language: lang || "system" };
  }

  function buildListingForQuery(req) {
    const base = FIXTURE.listing;
    if (!base) return null;
    const expanded = new Set(Array.isArray(req.expanded_ids) ? req.expanded_ids : []);
    let rows = [];
    if (req.dir_id === 1) {
      rows = (FIXTURE.child_rows || []).map((r) => ({ ...r, depth: 0 }));
    } else {
      for (const r of base.rows || []) {
        const isExp = expanded.has(r.id);
        rows.push({ ...r, is_expanded: isExp });
        if (r.id === 1 && isExp) {
          for (const ch of FIXTURE.child_rows || []) rows.push({ ...ch });
        }
      }
    }
    const text = String(req.filter_text || "")
      .trim()
      .toLowerCase();
    if (text) rows = rows.filter((r) => r.name.toLowerCase().includes(text));
    if (req.filter_ext) {
      rows = rows.filter((r) =>
        req.filter_ext === "__none__" ? !r.ext : r.ext === req.filter_ext,
      );
    }
    const sortCol = req.sort_col || "size";
    const sortDir = req.sort_dir === "asc" ? 1 : -1;
    rows = rows.slice().sort((a, b) => {
      if (a.depth !== b.depth) return a.parent_id === b.id ? 1 : b.parent_id === a.id ? -1 : 0;
      if (sortCol === "name") return a.name.localeCompare(b.name) * sortDir;
      if (sortCol === "files") return (a.file_count - b.file_count) * sortDir;
      return (a.size - b.size) * sortDir;
    });
    return {
      ...base,
      dir_id: req.dir_id || 0,
      parent_id: req.dir_id === 1 ? 0 : null,
      breadcrumbs:
        req.dir_id === 1
          ? [
              { id: 0, name: "demo", has_bidi: false },
              { id: 1, name: "assets", has_bidi: false },
            ]
          : base.breadcrumbs,
      rows,
      filtered_children: rows.length,
      offset: 0,
      truncated: false,
    };
  }

  M.emitScanComplete = () => {
    emit({
      type: "scan_complete",
      scan_gen: 1,
      root_path: FIXTURE.root_path,
      root_display: FIXTURE.root_display,
      stats: FIXTURE.stats,
      extensions: FIXTURE.extensions,
      listing: FIXTURE.listing,
    });
  };
  M.emitDirect = emit;

  window.ipc = {
    postMessage: (raw) => {
      let msg = null;
      try {
        msg = JSON.parse(raw);
      } catch (_err) {
        return;
      }
      if (!msg || typeof msg.action !== "string") return;
      M.calls.push(msg);

      switch (msg.action) {
        case "query_dir": {
          const listing = buildListingForQuery(msg);
          if (listing) {
            emit({ type: "dir_listing", query_id: msg.query_id, scan_gen: msg.scan_gen, listing });
          }
          break;
        }
        case "set_language": {
          M.config.language = msg.language || "system";
          const i18n = localePayloadFor(M.config.language);
          if (i18n) emit({ type: "i18n_updated", i18n });
          break;
        }
        case "set_pref": {
          const k = msg.key;
          const v = msg.value;
          M.config[k] = v;
          emit({ type: "config_updated", config: { ...M.config } });
          if (
            k === "theme_mode" ||
            k === "color_theme" ||
            k === "boost_contrast" ||
            k === "backdrop_blur"
          ) {
            emit({
              type: "theme_applied",
              effective_theme: resolveEffective(),
              theme_mode: M.config.theme_mode,
              color_theme: M.config.color_theme,
              boost_contrast: M.config.boost_contrast,
              backdrop_blur: M.config.backdrop_blur,
              css: themeCssFor(M.config.color_theme),
            });
          }
          break;
        }
        case "reload_themes": {
          emit({
            type: "themes_reloaded",
            themes: M.themes.map((t) => ({ ...t })),
            theme_warnings: M.themeWarnings.map((w) => ({ ...w })),
            css: themeCssFor(M.config.color_theme),
          });
          break;
        }
        case "export_theme": {
          emit({ type: "toast", message: "Theme exported to default-custom.css." });
          break;
        }
        case "list_fonts": {
          emit({ type: "fonts_listed", fonts: M.systemFonts });
          break;
        }
        case "reload_fonts": {
          emit({ type: "user_fonts_updated", user_fonts: M.userFonts });
          break;
        }
        case "check_updates": {
          emit({
            type: "update_result",
            result: {
              status: "up_to_date",
              message: "You are up to date (v0.4.0).",
              retry_after_secs: 30,
            },
          });
          break;
        }
        default:
          break;
      }
    },
  };
})();
