(() => {
  "use strict";

  const boot = window.__BOOT__ || {};
  const UI = window.CaelUI;
  const I18n = window.CaelI18n;

  function tr(key, fallback, vars) {
    if (I18n && typeof I18n.t === "function") {
      const translated = I18n.t(key, vars);
      if (translated !== key || fallback === undefined) {
        return translated;
      }
    }
    if (typeof fallback === "string" && vars && typeof vars === "object") {
      return fallback.replace(/\{([A-Za-z0-9_]+)\}/g, (match, name) =>
        Object.hasOwn(vars, name) ? String(vars[name]) : match,
      );
    }
    return fallback !== undefined ? fallback : key;
  }

  if (I18n && typeof I18n.init === "function") {
    I18n.init(boot.i18n);
  }

  const state = {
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
      show_hidden: true,
      treemap_max_tiles: 24,
      zoom_percent: 100,
      ...(boot.config || {}),
    },
    themes: Array.isArray(boot.themes) ? boot.themes : [],
    recent: Array.isArray(boot.recent_display) ? boot.recent_display : [],
    effectiveTheme: boot.effective_theme || "light",
    scanGen: 0,
    queryId: 0,
    scanning: false,
    statusKey: "ready",
    statusText: "",
    scanProgressStats: null,
    lastRamBytes: null,
    metricsText: "",
    rootPath: null,
    rootDisplay: "",
    stats: null,
    extensions: [],
    listing: null,
    currentDirId: 0,
    selectedNodeId: null,
    hoveredNodeId: null,
    sortCol: "size",
    sortDir: "desc",
    filterText: "",
    filterExt: "",
    minSize: 0,
    filterBarOpen: false,
    showTreemap: true,
    showExtensions: true,
    expandedIds: new Set(),
    loadedRows: [],
    listingLimit: 1000,
    ramTimer: 0,
    filterDebounce: 0,
    isScrolling: false,
    scrollEndTimer: 0,
    scrollRaf: 0,
    pendingFocusNodeId: null,
    systemFonts: null,
    loadingSystemFonts: false,
    userFonts: boot.user_fonts || { generation: 0, families: [], faces: [], warnings: [] },
    themeWarnings: Array.isArray(boot.theme_warnings) ? boot.theme_warnings : [],
    activeFontPrefsApi: null,
    activeThemeActionsApi: null,
    activeAccentPrefsApi: null,
  };

  function postIpc(action, payload = {}) {
    if (window.ipc && typeof window.ipc.postMessage === "function") {
      window.ipc.postMessage(JSON.stringify({ action, ...payload }));
    }
  }

  function formatBytes(bytes) {
    if (I18n && typeof I18n.formatBytes === "function") {
      return I18n.formatBytes(bytes);
    }
    const n = Number(bytes) || 0;
    if (n < 1024) return `${n} B`;
    const units = ["KB", "MB", "GB", "TB", "PB"];
    let val = n / 1024;
    let idx = 0;
    while (val >= 1024 && idx < units.length - 1) {
      val /= 1024;
      idx++;
    }
    return val >= 100 ? `${val.toFixed(0)} ${units[idx]}` : `${val.toFixed(1)} ${units[idx]}`;
  }

  function formatInt(val) {
    const n = Number(val) || 0;
    if (I18n && typeof I18n.formatNumber === "function") {
      return I18n.formatNumber(n);
    }
    return String(Math.trunc(n));
  }

  function formatPercent(pct) {
    const n = Number(pct);
    const ratio = Number.isFinite(n) ? n / 100 : 0;
    if (I18n && typeof I18n.formatPercent === "function") {
      return I18n.formatPercent(ratio, {
        minimumFractionDigits: 1,
        maximumFractionDigits: 1,
      });
    }
    return `${(Number.isFinite(n) ? n : 0).toFixed(1)}%`;
  }

  function themeModeLabel(mode) {
    if (mode === "light") return tr("caeldir.menu.theme_light", "Light");
    if (mode === "dark") return tr("caeldir.menu.theme_dark", "Dark");
    return tr("caeldir.menu.theme_system", "System");
  }

  function formatScanStatsLine(stats) {
    if (!stats) return "";
    return tr("caeldir.scan.stats_line", "{files} · {folders} · {size}", {
      files: tr("caeldir.count.files", "{count} files", {
        count: Number(stats.scanned_files) || 0,
      }),
      folders: tr("caeldir.count.folders", "{count} folders", {
        count: Number(stats.scanned_dirs) || 0,
      }),
      size: formatBytes(stats.total_bytes),
    });
  }

  function renderScanProgressStats(stats) {
    const text = formatScanStatsLine(stats);
    const elStats = document.getElementById("scanning-state-stats");
    if (elStats) elStats.textContent = text;
    const bannerStats = document.getElementById("scan-banner-stats");
    if (bannerStats) bannerStats.textContent = text;
  }

  function applyDynamicDomI18n() {
    const sortableDesc = tr("caeldir.a11y.sortable", "Sortable");
    document.querySelectorAll("#dir-table .sort-btn").forEach((btn) => {
      btn.setAttribute("aria-description", sortableDesc);
    });
  }

  function renderFilterMinSizeOptions() {
    const sel = document.getElementById("filter-min-size");
    if (!sel) return;
    const prev = sel.value;
    Array.from(sel.options).forEach((opt) => {
      const val = Number(opt.value) || 0;
      if (val <= 0) {
        opt.textContent = tr("caeldir.filter.any_size", "Any size");
      } else {
        opt.textContent = `≥ ${formatBytes(val)}`;
      }
    });
    sel.value = prev;
  }

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }

  function clampZoom(val) {
    const n = Number(val);
    if (!Number.isFinite(n)) return 100;
    return Math.max(50, Math.min(250, Math.round(n)));
  }

  function applyZoomScale() {
    const pct = clampZoom(state.config.zoom_percent);
    state.config.zoom_percent = pct;
    document.documentElement.style.setProperty("--zoom-scale", String(pct / 100));
  }

  function setZoom(nextPct) {
    const pct = clampZoom(nextPct);
    state.config.zoom_percent = pct;
    applyZoomScale();
    postIpc("set_pref", { key: "zoom_percent", value: pct });
    renderToolbar();
    UI.announce(tr("caeldir.announce.zoom", "Zoom {percent}%", { percent: pct }));
  }

  function stepZoom(delta) {
    setZoom((state.config.zoom_percent || 100) + delta);
  }

  function resetZoom() {
    setZoom(100);
  }

  function applyThemePayload(msg) {
    const html = document.documentElement;
    if (msg.effective_theme) {
      state.effectiveTheme = msg.effective_theme;
      html.setAttribute("data-theme", msg.effective_theme);
    }
    if (msg.theme_mode) {
      html.setAttribute("data-theme-mode", msg.theme_mode);
      state.config.theme_mode = msg.theme_mode;
    }
    html.setAttribute("data-contrast", msg.boost_contrast ? "high" : "standard");
    html.setAttribute("data-backdrop-blur", msg.backdrop_blur ? "on" : "off");
    if (typeof msg.css === "string") {
      let styleEl = document.getElementById("cael-theme-style");
      if (!styleEl) {
        styleEl = document.createElement("style");
        styleEl.id = "cael-theme-style";
        document.head.appendChild(styleEl);
      }
      styleEl.textContent = msg.css;
      UI.clearAccentPreviewCss();
    }
    state.activeAccentPrefsApi?.sync({
      accentLight: state.config.accent_light,
      accentDark: state.config.accent_dark,
      effectiveTheme: state.effectiveTheme,
    });
    renderToolbar();
  }

  function syncRamTimer() {
    if (state.ramTimer) {
      clearInterval(state.ramTimer);
      state.ramTimer = 0;
    }
    if (state.config.show_ram_metrics) {
      postIpc("request_ram_metrics");
      state.ramTimer = setInterval(() => {
        postIpc("request_ram_metrics");
      }, 4000);
    } else {
      state.lastRamBytes = null;
      state.metricsText = "";
    }
    renderStatusBar();
  }

  function getSelectedRow() {
    if (state.selectedNodeId === null || !state.loadedRows.length) return null;
    return state.loadedRows.find((r) => r.id === state.selectedNodeId) || null;
  }

  function revealLabel() {
    return boot.is_windows
      ? tr("caeldir.menu.reveal_explorer", "Reveal Selected in Explorer")
      : tr("caeldir.menu.reveal_file_manager", "Reveal Selected in File Manager");
  }

  function resolveStatusText() {
    if (state.statusKey === "ready") return tr("common.status.ready", "Ready");
    if (state.statusKey === "scanning") return tr("caeldir.scan.scanning", "Scanning…");
    if (state.statusKey === "cancelled") return tr("caeldir.scan.cancelled", "Scan cancelled");
    if (state.statusKey === "blocked") return tr("caeldir.scan.blocked", "Scan blocked");
    return state.statusText;
  }

  function setStatusByKey(key) {
    state.statusKey = key;
    state.statusText = "";
    renderStatusBar();
  }

  function appendIsolatedSizeParts(container, sizeText, trailingText) {
    container.textContent = "";
    const sizeBdi = el("bdi", "cael-ltr-isolate", sizeText);
    sizeBdi.dir = "ltr";
    container.appendChild(sizeBdi);
    if (trailingText) {
      container.appendChild(document.createTextNode(` · ${trailingText}`));
    }
  }

  function renderStatusBar() {
    const barEl = document.getElementById("status-bar");
    if (!barEl) return;

    const statusText = resolveStatusText();
    state.metricsText =
      state.config.show_ram_metrics && state.lastRamBytes !== null
        ? tr("caeldir.status.ram_metrics", "RAM: {size}", {
            size: formatBytes(state.lastRamBytes),
          })
        : "";

    const leftItems = [];
    if (statusText) {
      leftItems.push({
        id: "sb-status",
        text: statusText,
        sepBefore: Boolean(state.config.show_ram_metrics && state.metricsText),
      });
    }
    if (state.stats) {
      const s = state.stats;
      const skipParts = [];
      if (s.skipped_links > 0) {
        skipParts.push(
          tr("caeldir.count.links_skipped", "{count} links skipped", {
            count: Number(s.skipped_links) || 0,
          }),
        );
      }
      if (s.skipped_errors > 0) {
        skipParts.push(
          tr("caeldir.count.errors", "{count} errors", {
            count: Number(s.skipped_errors) || 0,
          }),
        );
      }
      if (skipParts.length > 0) {
        leftItems.push({
          id: "sb-skipped",
          text: skipParts.join(" · "),
          mono: true,
          sepBefore: true,
        });
      }
    }

    const rightItems = [];
    if (state.stats) {
      const s = state.stats;
      const countsSpan = el("span", "sb-item sb-mono");
      countsSpan.id = "sb-counts";
      const filesText = tr("caeldir.count.files", "{count} files", {
        count: Number(s.scanned_files) || 0,
      });
      const foldersText = tr("caeldir.count.folders", "{count} folders", {
        count: Number(s.scanned_dirs) || 0,
      });
      countsSpan.appendChild(document.createTextNode(`${filesText} · ${foldersText} · `));
      const sizeBdi = el("bdi", "cael-ltr-isolate", formatBytes(s.total_bytes));
      sizeBdi.dir = "ltr";
      countsSpan.appendChild(sizeBdi);
      rightItems.push(countsSpan);
      if (s.elapsed_ms > 0) {
        rightItems.push({
          id: "sb-elapsed",
          text: tr("caeldir.status.elapsed_ms", "{ms} ms", {
            ms: formatInt(s.elapsed_ms),
          }),
          mono: true,
          sepBefore: true,
        });
      }
    }

    UI.renderStandardStatusBar(barEl, {
      showMetrics: Boolean(state.config.show_ram_metrics),
      metricsText: state.metricsText,
      leftItems,
      rightItems,
    });
  }

  function cycleThemeMode() {
    const order = ["system", "light", "dark"];
    const cur = String(state.config.theme_mode || "system");
    const next = order[(order.indexOf(cur) + 1) % order.length];
    state.config.theme_mode = next;
    postIpc("set_pref", { key: "theme_mode", value: next });
    renderToolbar();
    UI.announce(
      tr("caeldir.announce.theme_mode", "Theme mode: {mode}", {
        mode: themeModeLabel(next),
      }),
    );
  }

  function setThemeMode(mode) {
    state.config.theme_mode = mode;
    postIpc("set_pref", { key: "theme_mode", value: mode });
    renderToolbar();
  }

  function toggleTreemap() {
    state.showTreemap = !state.showTreemap;
    const sec = document.getElementById("treemap-section");
    if (sec) sec.classList.toggle("hidden", !state.showTreemap);
    renderToolbar();
  }

  function toggleExtensions() {
    state.showExtensions = !state.showExtensions;
    renderExtensions();
    renderToolbar();
  }

  function collapseAllFolders() {
    if (!state.expandedIds.size) return;
    state.expandedIds.clear();
    if (state.listing) {
      requestDirQuery(false);
    }
    renderToolbar();
    UI.announce(tr("caeldir.announce.all_collapsed", "All folders collapsed."));
  }

  function buildMenuItems(kind) {
    const hasTree = Boolean(state.listing);
    const selectedRow = getSelectedRow();
    const canReveal = Boolean(
      hasTree && (selectedRow ? selectedRow.kind !== "skipped_link" : true),
    );
    const canRescan = Boolean(state.rootPath || state.scanning);

    if (kind === "file") {
      const items = [
        {
          label: tr("caeldir.menu.open_folder_ellipsis", "Open Folder…"),
          shortcut: "Ctrl+O",
          shortcutAria: "Control+O",
          onClick: () => postIpc("choose_folder"),
        },
        {
          label: tr("caeldir.menu.rescan", "Rescan"),
          shortcut: "Ctrl+R",
          shortcutAria: "Control+R",
          disabled: !canRescan,
          onClick: () => {
            UI.spinIconButton(document.getElementById("btn-rescan"));
            postIpc("rescan");
          },
        },
        {
          label: revealLabel(),
          disabled: !canReveal,
          onClick: () => {
            const targetId =
              state.selectedNodeId !== null ? state.selectedNodeId : state.currentDirId;
            postIpc("reveal_item", { scan_gen: state.scanGen, node_id: targetId });
          },
        },
        { type: "divider" },
        { type: "section", label: tr("caeldir.menu.recent_folders", "Recent Folders") },
      ];

      if (state.recent.length > 0) {
        state.recent.forEach((entry) => {
          items.push({
            label: entry.display,
            title: entry.display,
            onClick: () => postIpc("open_folder", { path: entry.path }),
          });
        });
      } else {
        items.push({
          label: tr("caeldir.menu.no_recent_folders", "No recent folders"),
          disabled: true,
        });
      }
      items.push({
        label: tr("caeldir.menu.clear_recent", "Clear Recent Folders"),
        disabled: state.recent.length === 0,
        onClick: () => postIpc("clear_recent"),
      });
      items.push(
        { type: "divider" },
        {
          label: tr("caeldir.menu.preferences", "Preferences…"),
          shortcut: "Ctrl+,",
          shortcutAria: "Control+,",
          onClick: () => openPreferences(),
        },
        { type: "divider" },
        {
          label: tr("caeldir.menu.exit", "Exit"),
          shortcut: "Alt+F4",
          onClick: () => postIpc("exit"),
        },
      );
      return items;
    }

    if (kind === "edit") {
      return [
        {
          label: tr("caeldir.menu.copy_selected_path", "Copy Selected Path"),
          disabled: !hasTree,
          onClick: () => {
            const targetId =
              state.selectedNodeId !== null ? state.selectedNodeId : state.currentDirId;
            postIpc("copy_path", { scan_gen: state.scanGen, node_id: targetId });
          },
        },
        {
          label: tr("caeldir.menu.copy_root_path", "Copy Root Path"),
          disabled: !hasTree,
          onClick: () => {
            postIpc("copy_path", { scan_gen: state.scanGen, node_id: 0 });
          },
        },
        { type: "divider" },
        {
          label: tr("caeldir.menu.filter_ellipsis", "Filter…"),
          shortcut: "Ctrl+F",
          shortcutAria: "Control+F",
          onClick: () => toggleFilterBar(true),
        },
      ];
    }

    if (kind === "view") {
      const mode = String(state.config.theme_mode || "system");
      return [
        {
          label: tr("caeldir.menu.command_palette", "Command Palette…"),
          shortcut: "Ctrl+K",
          shortcutAria: "Control+K",
          onClick: () => openPalette(),
        },
        { type: "divider" },
        {
          label: tr("caeldir.menu.treemap", "Treemap"),
          role: "menuitemcheckbox",
          checked: state.showTreemap,
          onClick: () => toggleTreemap(),
        },
        {
          label: tr("caeldir.menu.extensions_panel", "Extensions Panel"),
          role: "menuitemcheckbox",
          checked: state.showExtensions,
          onClick: () => toggleExtensions(),
        },
        {
          label: tr("caeldir.menu.collapse_all", "Collapse All Folders"),
          disabled: state.expandedIds.size === 0,
          onClick: () => collapseAllFolders(),
        },
        { type: "divider" },
        {
          label: tr("caeldir.menu.zoom_in", "Zoom In"),
          shortcut: "Ctrl+=",
          shortcutAria: "Control+=",
          onClick: () => stepZoom(10),
        },
        {
          label: tr("caeldir.menu.zoom_out", "Zoom Out"),
          shortcut: "Ctrl+-",
          shortcutAria: "Control+-",
          onClick: () => stepZoom(-10),
        },
        {
          label: tr("caeldir.menu.reset_zoom", "Reset Zoom"),
          shortcut: "Ctrl+0",
          shortcutAria: "Control+0",
          onClick: () => resetZoom(),
        },
        { type: "divider" },
        { type: "section", label: tr("caeldir.menu.theme_mode", "Theme Mode") },
        {
          label: tr("caeldir.menu.theme_system", "System"),
          role: "menuitemradio",
          checked: mode === "system",
          onClick: () => setThemeMode("system"),
        },
        {
          label: tr("caeldir.menu.theme_light", "Light"),
          role: "menuitemradio",
          checked: mode === "light",
          onClick: () => setThemeMode("light"),
        },
        {
          label: tr("caeldir.menu.theme_dark", "Dark"),
          role: "menuitemradio",
          checked: mode === "dark",
          onClick: () => setThemeMode("dark"),
        },
        { type: "divider" },
        {
          label: tr("caeldir.menu.always_on_top", "Always on Top"),
          role: "menuitemcheckbox",
          checked: Boolean(state.config.always_on_top),
          shortcut: "Ctrl+Shift+P",
          onClick: () => postIpc("toggle_always_on_top"),
        },
        {
          label: tr("caeldir.menu.show_memory_metrics", "Show Memory Metrics"),
          role: "menuitemcheckbox",
          checked: Boolean(state.config.show_ram_metrics),
          onClick: () => {
            const next = !state.config.show_ram_metrics;
            state.config.show_ram_metrics = next;
            postIpc("set_pref", { key: "show_ram_metrics", value: next });
            syncRamTimer();
          },
        },
      ];
    }

    return [];
  }

  function openMenu(kind, anchorId, focusFirst = true) {
    const labels = {
      file: tr("caeldir.menu.file_aria", "File menu"),
      edit: tr("caeldir.menu.edit_aria", "Edit menu"),
      view: tr("caeldir.menu.view_aria", "View menu"),
    };
    UI.openMenuPopover({
      kind,
      anchorId,
      ariaLabel: labels[kind] || tr("caeldir.menu.file_aria", "File menu"),
      focusFirst,
      items: buildMenuItems(kind),
    });
  }

  function renderToolbar() {
    const toolbarEl = document.getElementById("toolbar");
    if (!toolbarEl) return;

    const hasTree = Boolean(state.listing);
    const hasParent = Boolean(state.listing && state.listing.parent_id !== null);
    const canRescan = Boolean(state.rootPath || state.scanning);

    const rightControls = [];
    if (hasTree) {
      rightControls.push({
        id: "btn-treemap",
        label: tr("caeldir.menu.treemap", "Treemap"),
        title: tr("caeldir.toolbar.toggle_treemap", "Toggle Treemap"),
        ariaLabel: tr("caeldir.toolbar.toggle_treemap", "Toggle Treemap"),
        ariaPressed: state.showTreemap,
        active: state.showTreemap,
        onClick: () => toggleTreemap(),
      });
    }

    UI.renderStandardToolbar(toolbarEl, {
      menus: [
        {
          id: "file",
          kind: "file",
          label: tr("caeldir.menu.file", "File"),
          title: tr("caeldir.menu.file_aria", "File menu"),
        },
        {
          id: "edit",
          kind: "edit",
          label: tr("caeldir.menu.edit", "Edit"),
          title: tr("caeldir.menu.edit_aria", "Edit menu"),
        },
        {
          id: "view",
          kind: "view",
          label: tr("caeldir.menu.view", "View"),
          title: tr("caeldir.menu.view_aria", "View menu"),
        },
      ],
      onOpenMenu: openMenu,
      onCommands: () => openPalette(),
      onAbout: () => openAbout(),
      standardActions: {
        reload: {
          id: "btn-rescan",
          icon: "reload",
          title: tr("caeldir.toolbar.rescan_title", "Rescan (Ctrl+R / F5)"),
          ariaLabel: tr("caeldir.toolbar.rescan_aria", "Rescan folder"),
          disabled: !canRescan,
          onClick: (e) => {
            UI.spinIconButton(e.currentTarget);
            postIpc("rescan");
          },
        },
        sidebar: {
          id: "btn-extensions",
          icon: "toc",
          title: tr("caeldir.toolbar.toggle_extensions", "Toggle Extensions Panel"),
          ariaLabel: tr("caeldir.toolbar.toggle_extensions", "Toggle Extensions Panel"),
          ariaPressed: state.showExtensions,
          active: state.showExtensions && state.extensions.length > 0,
          onClick: () => toggleExtensions(),
        },
        find: {
          id: "btn-filter",
          icon: "search",
          title: tr("caeldir.toolbar.filter_items_title", "Filter Items (Ctrl+F)"),
          ariaLabel: tr("caeldir.toolbar.filter_items_aria", "Filter items"),
          ariaExpanded: state.filterBarOpen,
          active: state.filterBarOpen,
          onClick: () => toggleFilterBar(),
        },
      },
      secondaryActions: [
        {
          id: "btn-up",
          icon: "up",
          title: tr("caeldir.toolbar.parent_folder_title", "Parent Folder (Backspace / Alt+Up)"),
          ariaLabel: tr("caeldir.toolbar.parent_folder_aria", "Parent folder"),
          disabled: !hasParent,
          onClick: () => {
            if (state.listing && state.listing.parent_id !== null) {
              navigateToDir(state.listing.parent_id);
            }
          },
        },
      ],
      rightControls,
      zoom: {
        percent: clampZoom(state.config.zoom_percent),
        onOut: () => stepZoom(-10),
        onReset: () => resetZoom(),
        onIn: () => stepZoom(10),
      },
      theme: {
        mode: String(state.config.theme_mode || "system"),
        onCycle: () => cycleThemeMode(),
      },
      pin: {
        active: Boolean(state.config.always_on_top),
        onToggle: () => postIpc("toggle_always_on_top"),
      },
    });
  }

  function renderRecentDirs() {
    const sec = document.getElementById("recent-dirs-section");
    const list = document.getElementById("recent-dirs-list");
    if (!sec || !list) return;
    list.textContent = "";
    if (!state.recent.length) {
      sec.classList.add("hidden");
      return;
    }
    sec.classList.remove("hidden");
    state.recent.forEach((item) => {
      const li = document.createElement("li");
      const btn = el("button", "recent-item-btn");
      btn.type = "button";
      btn.title = item.display;
      const bdi = el("bdi", "cael-ltr-isolate", item.display);
      bdi.dir = "ltr";
      btn.appendChild(bdi);
      btn.addEventListener("click", () => {
        postIpc("open_folder", { path: item.path });
      });
      li.appendChild(btn);
      list.appendChild(li);
    });
  }

  function extDisplayLabel(stat) {
    if (!stat) return "";
    if (stat.ext === "" || stat.label === "(no ext)") {
      return tr("caeldir.ext.none", "(no ext)");
    }
    return stat.label;
  }

  function rowTypeLabel(row) {
    if (!row) return "";
    if (row.kind === "dir") return tr("caeldir.type.folder", "Folder");
    if (row.kind === "skipped_link") return tr("caeldir.type.skipped_link", "Skipped link");
    if (row.kind === "file" && !row.ext) return tr("caeldir.type.file", "File");
    return row.type_label;
  }

  function treemapTileLabel(tile) {
    if (tile.kind === "other" || tile.id === null) {
      const count = Number(tile.other_count);
      if (Number.isFinite(count) && count > 0) {
        return tr("caeldir.treemap.other_tile", "Other ({count} items)", { count });
      }
    }
    return tile.label;
  }

  function renderBreadcrumbs(listing) {
    const bar = document.getElementById("breadcrumb-bar");
    if (!bar) return;
    bar.textContent = "";
    if (!listing || !Array.isArray(listing.breadcrumbs) || !listing.breadcrumbs.length) {
      bar.classList.add("hidden");
      return;
    }
    bar.classList.remove("hidden");
    listing.breadcrumbs.forEach((crumb, idx) => {
      if (idx > 0) {
        const sep = el("span", "crumb-sep cael-icon-directional", "›");
        sep.setAttribute("aria-hidden", "true");
        bar.appendChild(sep);
      }
      const isLast = idx === listing.breadcrumbs.length - 1;
      const btn = el("button", "crumb-btn");
      btn.type = "button";
      const bdi = el("bdi", "cael-ltr-isolate", crumb.name);
      bdi.dir = "ltr";
      btn.appendChild(bdi);
      if (isLast) {
        btn.setAttribute("aria-current", "location");
      }
      btn.title = crumb.name;
      btn.addEventListener("click", () => {
        if (crumb.id !== state.currentDirId) {
          navigateToDir(crumb.id);
        }
      });
      bar.appendChild(btn);
    });
    const isRtl = (I18n && typeof I18n.getDir === "function" ? I18n.getDir() : "ltr") === "rtl";
    if (isRtl) {
      const lastCrumb = bar.querySelector(".crumb-btn:last-of-type");
      if (lastCrumb && typeof lastCrumb.scrollIntoView === "function") {
        lastCrumb.scrollIntoView({ inline: "end", block: "nearest" });
      }
    } else {
      bar.scrollLeft = bar.scrollWidth;
    }
  }

  function renderExtensions() {
    const aside = document.getElementById("extensions-pane");
    const list = document.getElementById("extensions-list");
    const extSelect = document.getElementById("filter-ext");
    const clearBtn = document.getElementById("btn-clear-ext");

    if (extSelect) {
      const prev = state.filterExt;
      extSelect.textContent = "";
      const allOpt = document.createElement("option");
      allOpt.value = "";
      allOpt.textContent = tr("caeldir.filter.all_types", "All types");
      extSelect.appendChild(allOpt);
      state.extensions.slice(0, 120).forEach((stat) => {
        const opt = document.createElement("option");
        opt.value = stat.ext === "" ? "__none__" : stat.ext;
        opt.textContent = tr("caeldir.ext.option_label", "{label} ({count})", {
          label: extDisplayLabel(stat),
          count: formatInt(stat.file_count),
        });
        extSelect.appendChild(opt);
      });
      extSelect.value = prev;
    }

    if (!aside || !list) return;

    if (!state.extensions.length || !state.showExtensions) {
      aside.classList.add("hidden");
      if (!state.extensions.length) list.textContent = "";
      return;
    }
    aside.classList.remove("hidden");
    if (clearBtn) clearBtn.classList.toggle("hidden", !state.filterExt);

    const totalBytes = state.stats ? Math.max(1, state.stats.total_bytes) : 1;
    list.textContent = "";
    state.extensions.slice(0, 80).forEach((stat) => {
      const value = stat.ext === "" ? "__none__" : stat.ext;
      const btn = el("button", "ext-item");
      btn.type = "button";
      if (state.filterExt === value) {
        btn.classList.add("is-active");
        btn.setAttribute("aria-pressed", "true");
      } else {
        btn.setAttribute("aria-pressed", "false");
      }

      const label = extDisplayLabel(stat);
      const top = el("div", "ext-row-top");
      const nameEl = el("bdi", stat.ext === "" ? "ext-name" : "ext-name cael-ltr-isolate", label);
      nameEl.dir = stat.ext === "" ? "auto" : "ltr";
      top.appendChild(nameEl);
      const extBytesEl = el("bdi", "ext-bytes cael-ltr-isolate", formatBytes(stat.total_bytes));
      extBytesEl.dir = "ltr";
      top.appendChild(extBytesEl);
      btn.appendChild(top);

      const sub = el("div", "ext-row-sub");
      const track = el("div", "ext-mini-track");
      const fill = el("div", "ext-mini-fill");
      const pct = Math.min(100, Math.max(0, (stat.total_bytes / totalBytes) * 100));
      fill.style.width = `${pct.toFixed(1)}%`;
      track.appendChild(fill);
      sub.appendChild(track);
      sub.appendChild(el("span", "", formatInt(stat.file_count)));
      btn.appendChild(sub);

      btn.addEventListener("click", () => {
        state.filterExt = state.filterExt === value ? "" : value;
        if (extSelect) extSelect.value = state.filterExt;
        requestDirQuery(false);
        renderExtensions();
        UI.announce(
          state.filterExt
            ? tr("caeldir.ext.filter_announce", "Filtering by {label} files.", {
                label,
              })
            : tr("caeldir.ext.filter_cleared", "Extension filter cleared."),
        );
      });
      list.appendChild(btn);
    });
  }

  function syncHoverHighlight(nodeId) {
    state.hoveredNodeId = nodeId;
    document
      .querySelectorAll(".tm-tile.is-hovered, .dir-table tbody tr.is-hovered")
      .forEach((n) => {
        n.classList.remove("is-hovered");
      });
    if (nodeId === null) return;
    document.querySelectorAll(`[data-node-id="${nodeId}"]`).forEach((n) => {
      n.classList.add("is-hovered");
    });
  }

  function selectNode(nodeId) {
    state.selectedNodeId = nodeId;
    document
      .querySelectorAll(".tm-tile.is-selected, .dir-table tbody tr.is-selected")
      .forEach((n) => {
        n.classList.remove("is-selected");
        if (n.tagName === "TR") n.setAttribute("aria-selected", "false");
      });
    if (nodeId !== null) {
      document.querySelectorAll(`[data-node-id="${nodeId}"]`).forEach((n) => {
        n.classList.add("is-selected");
        if (n.tagName === "TR") n.setAttribute("aria-selected", "true");
      });
    }
  }

  function renderTreemap(listing) {
    const sec = document.getElementById("treemap-section");
    if (sec) sec.classList.toggle("hidden", !state.showTreemap);
    const container = document.getElementById("treemap");
    const summary = document.getElementById("treemap-summary");
    if (!container) return;
    container.textContent = "";
    const tiles = listing && Array.isArray(listing.treemap) ? listing.treemap : [];
    if (summary) {
      if (listing) {
        appendIsolatedSizeParts(
          summary,
          formatBytes(listing.dir_size),
          tr("caeldir.count.tiles", "{count} tiles", { count: tiles.length }),
        );
      } else {
        summary.textContent = "";
      }
    }
    if (!tiles.length) {
      container.appendChild(
        el("div", "tm-empty", tr("caeldir.treemap.empty", "No non-empty items in this view.")),
      );
      return;
    }

    tiles.forEach((tile, idx) => {
      const isOther = tile.kind === "other" || tile.id === null;
      const node = document.createElement(isOther ? "div" : "button");
      node.className = "tm-tile";
      if (!isOther) {
        node.type = "button";
        node.setAttribute("data-node-id", String(tile.id));
        if (state.selectedNodeId === tile.id) node.classList.add("is-selected");
      }
      node.setAttribute("data-kind", tile.kind);
      node.setAttribute("data-tone", String(idx % 6));
      node.style.left = `${(tile.x * 100).toFixed(4)}%`;
      node.style.top = `${(tile.y * 100).toFixed(4)}%`;
      node.style.width = `${(tile.w * 100).toFixed(4)}%`;
      node.style.height = `${(tile.h * 100).toFixed(4)}%`;

      const tileLabel = treemapTileLabel(tile);
      const sizeText = formatBytes(tile.size);
      const pctText = formatPercent(tile.percent);
      const desc = `${tileLabel} — ${sizeText} (${pctText})`;
      node.title = desc;
      if (!isOther) {
        node.setAttribute("aria-label", desc);
      }

      if (tile.w >= 0.06 && tile.h >= 0.14) {
        node.appendChild(el("span", "tm-label", tileLabel));
      }
      if (tile.w >= 0.09 && tile.h >= 0.28) {
        node.appendChild(el("span", "tm-meta", `${sizeText} · ${pctText}`));
      }

      if (!isOther) {
        node.addEventListener("pointerenter", () => syncHoverHighlight(tile.id));
        node.addEventListener("pointerleave", () => syncHoverHighlight(null));
        node.addEventListener("click", () => {
          selectNode(tile.id);
          if (tile.kind === "dir") {
            navigateToDir(tile.id);
          }
        });
        node.addEventListener("contextmenu", (e) => {
          e.preventDefault();
          selectNode(tile.id);
          showItemContextMenu(e.clientX, e.clientY, tile.id, tile.kind === "dir", false);
        });
      }
      container.appendChild(node);
    });
  }

  function updateSortHeaders() {
    document.querySelectorAll("#dir-table th").forEach((th) => {
      const btn = th.querySelector(".sort-btn");
      const col = btn ? btn.getAttribute("data-sort") : null;
      if (col && col === state.sortCol) {
        th.setAttribute("aria-sort", state.sortDir === "asc" ? "ascending" : "descending");
      } else {
        th.removeAttribute("aria-sort");
      }
    });
  }

  function toggleExpand(nodeId, forceState) {
    const row = state.loadedRows.find((r) => r.id === nodeId);
    if (row && (row.kind !== "dir" || !row.has_children)) return;
    const isExp = state.expandedIds.has(nodeId);
    const shouldExpand = typeof forceState === "boolean" ? forceState : !isExp;
    if (shouldExpand === isExp) return;
    if (shouldExpand) {
      state.expandedIds.add(nodeId);
    } else {
      state.expandedIds.delete(nodeId);
    }
    state.pendingFocusNodeId = nodeId;
    requestDirQuery(false);
    renderToolbar();
  }

  function renderTableRows(listing, append) {
    const tbody = document.getElementById("dir-table-body");
    const emptyMsg = document.getElementById("table-empty-msg");
    const truncBar = document.getElementById("table-truncated-bar");
    const truncLabel = document.getElementById("table-truncated-label");
    const caption = document.getElementById("dir-table-caption");
    if (!tbody) return;

    if (!append) {
      tbody.textContent = "";
      state.loadedRows = listing.rows.slice();
    } else {
      state.loadedRows = state.loadedRows.concat(listing.rows);
    }

    if (caption) {
      caption.textContent = tr("caeldir.table.caption", "Directory contents for {path} ({items})", {
        path: listing.dir_path_display,
        items: tr("caeldir.count.items", "{count} items", {
          count: Number(listing.filtered_children) || 0,
        }),
      });
    }

    const frag = document.createDocumentFragment();
    listing.rows.forEach((row) => {
      const rowEl = document.createElement("tr");
      rowEl.setAttribute("data-node-id", String(row.id));
      if (row.parent_id !== null && row.parent_id !== undefined) {
        rowEl.setAttribute("data-parent-id", String(row.parent_id));
      }
      rowEl.setAttribute("data-depth", String(row.depth || 0));
      rowEl.setAttribute("aria-level", String((row.depth || 0) + 1));
      rowEl.setAttribute("tabindex", "0");
      rowEl.setAttribute("aria-selected", state.selectedNodeId === row.id ? "true" : "false");
      if (state.selectedNodeId === row.id) rowEl.classList.add("is-selected");
      if (row.kind === "skipped_link") rowEl.classList.add("row-skipped");

      const tdName = document.createElement("td");
      tdName.title = row.name;
      const nameInner = el("div", "cell-name-inner");
      const depth = Number(row.depth) || 0;
      if (depth > 0) {
        nameInner.style.paddingInlineStart = `${depth * 18}px`;
      }

      const canExpand = row.kind === "dir" && Boolean(row.has_children);
      if (canExpand) {
        const disc = document.createElement("button");
        disc.type = "button";
        disc.className = "tree-disclosure";
        disc.setAttribute("aria-expanded", row.is_expanded ? "true" : "false");
        disc.setAttribute(
          "aria-label",
          row.is_expanded
            ? tr("caeldir.a11y.collapse_folder", "Collapse {name}", { name: row.name })
            : tr("caeldir.a11y.expand_folder", "Expand {name}", { name: row.name }),
        );
        disc.innerHTML = row.is_expanded ? UI.ICONS.chevronDown : UI.ICONS.chevronRight;
        disc.addEventListener("click", (e) => {
          e.stopPropagation();
          selectNode(row.id);
          toggleExpand(row.id);
        });
        disc.addEventListener("dblclick", (e) => {
          e.stopPropagation();
        });
        nameInner.appendChild(disc);
      } else {
        const spacer = el("span", "tree-disclosure-spacer");
        spacer.setAttribute("aria-hidden", "true");
        nameInner.appendChild(spacer);
      }

      const iconSpan = el(
        "span",
        `cell-icon ${row.kind === "dir" ? "is-dir" : row.kind === "skipped_link" ? "is-link cael-icon-directional" : ""}`,
      );
      iconSpan.setAttribute("aria-hidden", "true");
      if (row.kind === "dir") {
        iconSpan.innerHTML = UI.ICONS.folder;
      } else if (row.kind === "skipped_link") {
        iconSpan.textContent = "↗";
      } else {
        iconSpan.textContent = "·";
      }
      nameInner.appendChild(iconSpan);
      nameInner.appendChild(el("bdi", "cell-name-text", row.name));
      if (row.has_bidi) {
        const badge = el("span", "bidi-badge", tr("caeldir.table.bidi_badge", "BiDi"));
        badge.title = tr(
          "caeldir.table.bidi_tooltip",
          "Unicode bidirectional control characters stripped for display",
        );
        nameInner.appendChild(badge);
      }
      tdName.appendChild(nameInner);
      rowEl.appendChild(tdName);

      const tdSize = el("td", "td-num");
      if (row.kind === "skipped_link") {
        tdSize.textContent = "—";
      } else {
        const sizeBdi = el("bdi", "cael-ltr-isolate", formatBytes(row.size));
        sizeBdi.dir = "ltr";
        tdSize.appendChild(sizeBdi);
      }
      rowEl.appendChild(tdSize);

      const tdPct = document.createElement("td");
      if (row.kind === "skipped_link") {
        tdPct.textContent = "—";
      } else {
        const pctCell = el("div", "pct-cell");
        const track = el("div", "pct-bar-track");
        track.setAttribute("aria-hidden", "true");
        const fill = el("div", "pct-bar-fill");
        fill.style.width = `${Math.min(100, Math.max(0, row.percent)).toFixed(1)}%`;
        track.appendChild(fill);
        pctCell.appendChild(track);
        pctCell.appendChild(el("span", "pct-label", formatPercent(row.percent)));
        tdPct.appendChild(pctCell);
      }
      rowEl.appendChild(tdPct);

      const tdFiles = el(
        "td",
        "td-num",
        row.kind === "dir" ? formatInt(row.file_count) : row.kind === "file" ? formatInt(1) : "—",
      );
      rowEl.appendChild(tdFiles);

      const typeLabel = rowTypeLabel(row);
      const tdType = el("td", "", typeLabel);
      tdType.title = typeLabel;
      rowEl.appendChild(tdType);

      rowEl.addEventListener("pointerenter", () => {
        if (!state.isScrolling) syncHoverHighlight(row.id);
      });
      rowEl.addEventListener("pointerleave", () => syncHoverHighlight(null));
      rowEl.addEventListener("click", () => selectNode(row.id));
      rowEl.addEventListener("dblclick", () => {
        if (row.kind === "dir") navigateToDir(row.id);
      });
      rowEl.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        selectNode(row.id);
        showItemContextMenu(
          e.clientX,
          e.clientY,
          row.id,
          row.kind === "dir",
          row.kind === "skipped_link",
        );
      });
      rowEl.addEventListener("keydown", (e) => {
        if (e.target instanceof Element && e.target.closest(".tree-disclosure")) {
          return;
        }
        const isRtl = (I18n && typeof I18n.getDir === "function" ? I18n.getDir() : "ltr") === "rtl";
        const expandKey = isRtl ? "ArrowLeft" : "ArrowRight";
        const collapseKey = isRtl ? "ArrowRight" : "ArrowLeft";
        if (e.key === expandKey) {
          if (row.kind === "dir" && row.has_children) {
            e.preventDefault();
            if (!row.is_expanded) {
              toggleExpand(row.id, true);
            } else {
              const next = rowEl.nextElementSibling;
              if (next instanceof HTMLElement) {
                next.focus();
                const nid = Number(next.getAttribute("data-node-id"));
                if (Number.isFinite(nid)) selectNode(nid);
              }
            }
          }
        } else if (e.key === collapseKey) {
          if (row.kind === "dir" && row.is_expanded) {
            e.preventDefault();
            toggleExpand(row.id, false);
          } else if (depth > 0 && row.parent_id !== null && row.parent_id !== undefined) {
            e.preventDefault();
            const parentRow = tbody.querySelector(`tr[data-node-id="${row.parent_id}"]`);
            if (parentRow instanceof HTMLElement) {
              parentRow.focus();
              selectNode(row.parent_id);
            }
          }
        } else if (e.key === "Enter") {
          if (row.kind === "dir") {
            e.preventDefault();
            if (row.has_children) {
              toggleExpand(row.id);
            } else {
              navigateToDir(row.id);
            }
          }
        } else if (e.key === " ") {
          e.preventDefault();
          selectNode(row.id);
        } else if (e.key === "ArrowDown") {
          e.preventDefault();
          const next = rowEl.nextElementSibling;
          if (next instanceof HTMLElement) {
            next.focus();
            const nid = Number(next.getAttribute("data-node-id"));
            if (Number.isFinite(nid)) selectNode(nid);
          }
        } else if (e.key === "ArrowUp") {
          e.preventDefault();
          const prev = rowEl.previousElementSibling;
          if (prev instanceof HTMLElement) {
            prev.focus();
            const nid = Number(prev.getAttribute("data-node-id"));
            if (Number.isFinite(nid)) selectNode(nid);
          }
        }
      });

      frag.appendChild(rowEl);
    });
    tbody.appendChild(frag);

    if (state.pendingFocusNodeId !== null && !append) {
      const targetId = state.pendingFocusNodeId;
      state.pendingFocusNodeId = null;
      const targetRow = tbody.querySelector(`tr[data-node-id="${targetId}"]`);
      if (targetRow instanceof HTMLElement) {
        targetRow.focus({ preventScroll: true });
      }
    }

    if (emptyMsg) {
      emptyMsg.classList.toggle("hidden", state.loadedRows.length > 0);
    }
    if (truncBar && truncLabel) {
      if (listing.truncated) {
        truncLabel.textContent = tr(
          "caeldir.table.showing_of",
          "Showing {shown} of {total} items.",
          {
            shown: formatInt(state.loadedRows.length),
            total: formatInt(listing.filtered_children),
          },
        );
        truncBar.classList.remove("hidden");
      } else {
        truncBar.classList.add("hidden");
      }
    }
  }

  function showAnalyzerListing(listing, append = false) {
    state.listing = listing;
    state.currentDirId = listing.dir_id;
    document.getElementById("empty-state")?.classList.add("hidden");
    document.getElementById("scanning-state")?.classList.add("hidden");
    document.getElementById("analyzer-view")?.classList.remove("hidden");
    renderBreadcrumbs(listing);
    updateSortHeaders();
    if (!append) {
      renderTreemap(listing);
    }
    renderTableRows(listing, append);
    renderToolbar();
  }

  function clearResultsForNewScan(rootDisplay) {
    state.rootPath = null;
    state.rootDisplay = rootDisplay || "";
    state.stats = null;
    state.scanProgressStats = null;
    state.extensions = [];
    state.listing = null;
    state.loadedRows = [];
    state.currentDirId = 0;
    state.selectedNodeId = null;
    state.hoveredNodeId = null;
    state.filterExt = "";
    state.expandedIds.clear();
    state.pendingFocusNodeId = null;

    const tbody = document.getElementById("dir-table-body");
    if (tbody) tbody.textContent = "";
    const treemap = document.getElementById("treemap");
    if (treemap) treemap.textContent = "";
    const treemapSummary = document.getElementById("treemap-summary");
    if (treemapSummary) treemapSummary.textContent = "";
    const extList = document.getElementById("extensions-list");
    if (extList) extList.textContent = "";
    document.getElementById("extensions-pane")?.classList.add("hidden");
    const crumbs = document.getElementById("breadcrumb-bar");
    if (crumbs) {
      crumbs.textContent = "";
      crumbs.classList.add("hidden");
    }
    const extSelect = document.getElementById("filter-ext");
    if (extSelect) extSelect.value = "";
    document.getElementById("table-empty-msg")?.classList.add("hidden");
    document.getElementById("table-truncated-bar")?.classList.add("hidden");
    const wrap = document.getElementById("dir-table-wrap");
    if (wrap) wrap.scrollTop = 0;

    document.getElementById("empty-state")?.classList.add("hidden");
    document.getElementById("analyzer-view")?.classList.add("hidden");
    document.getElementById("scan-banner")?.classList.add("hidden");
    document.getElementById("scanning-state")?.classList.remove("hidden");

    const scanTitle = document.getElementById("scanning-state-label");
    const scanStats = document.getElementById("scanning-state-stats");
    if (scanTitle) {
      scanTitle.textContent = tr("caeldir.scan.scanning_path", "Scanning {path}…", {
        path: state.rootDisplay,
      });
    }
    if (scanStats) scanStats.textContent = "";

    const bannerLabel = document.getElementById("scan-banner-label");
    if (bannerLabel) {
      bannerLabel.textContent = tr("caeldir.scan.scanning", "Scanning…");
    }

    setStatusByKey("scanning");
    renderToolbar();
  }

  function navigateToDir(dirId) {
    state.currentDirId = dirId;
    state.selectedNodeId = null;
    state.expandedIds.clear();
    requestDirQuery(false);
    const wrap = document.getElementById("dir-table-wrap");
    if (wrap) wrap.scrollTop = 0;
    renderToolbar();
  }

  function requestDirQuery(append = false) {
    if (!state.scanGen || !state.listing) return;
    state.queryId += 1;
    const offset = append ? state.loadedRows.length : 0;
    postIpc("query_dir", {
      query_id: state.queryId,
      scan_gen: state.scanGen,
      dir_id: state.currentDirId,
      sort_col: state.sortCol,
      sort_dir: state.sortDir,
      filter_text: state.filterText,
      filter_ext: state.filterExt || null,
      min_size: state.minSize > 0 ? state.minSize : null,
      expanded_ids: Array.from(state.expandedIds),
      offset,
      limit: state.listingLimit,
    });
  }

  function closeContextMenu() {
    const menu = document.getElementById("context-menu");
    if (menu) {
      menu.classList.add("hidden");
      menu.textContent = "";
    }
  }

  function showItemContextMenu(x, y, nodeId, isDir, isSkippedLink) {
    const menu = document.getElementById("context-menu");
    if (!menu) return;
    menu.textContent = "";

    const addItem = (label, disabled, onClick) => {
      const btn = el("button", "menu-item", label);
      btn.type = "button";
      btn.setAttribute("role", "menuitem");
      btn.disabled = Boolean(disabled);
      btn.addEventListener("click", () => {
        closeContextMenu();
        onClick();
      });
      menu.appendChild(btn);
    };

    if (isDir) {
      addItem(tr("caeldir.menu.open_folder", "Open Folder"), false, () => navigateToDir(nodeId));
    }
    addItem(tr("caeldir.menu.copy_path", "Copy Path"), false, () =>
      postIpc("copy_path", { scan_gen: state.scanGen, node_id: nodeId }),
    );
    addItem(revealLabel(), isSkippedLink, () =>
      postIpc("reveal_item", { scan_gen: state.scanGen, node_id: nodeId }),
    );

    menu.classList.remove("hidden");
    const maxX = Math.max(8, window.innerWidth - 240);
    const maxY = Math.max(8, window.innerHeight - 130);
    menu.style.left = `${Math.min(x, maxX)}px`;
    menu.style.top = `${Math.min(y, maxY)}px`;
    const first = menu.querySelector(".menu-item:not(:disabled)");
    if (first instanceof HTMLElement) first.focus();
  }

  function toggleFilterBar(forceOpen) {
    const bar = document.getElementById("filter-bar");
    const input = document.getElementById("filter-text");
    if (!bar) return;
    const shouldOpen =
      typeof forceOpen === "boolean" ? forceOpen : bar.classList.contains("hidden");
    state.filterBarOpen = shouldOpen;
    bar.classList.toggle("hidden", !shouldOpen);
    renderToolbar();
    if (shouldOpen && input) input.focus();
  }

  function openPreferences(activeTab, preserveFocus) {
    const i18nPayload =
      (I18n && typeof I18n.getPayload === "function" ? I18n.getPayload() : null) || boot.i18n || {};
    const categories = [
      {
        id: "appearance",
        label: tr("caeldir.prefs.appearance", "Appearance"),
        render: (panel) => {
          panel.textContent = "";
          panel.appendChild(
            el("h3", "prefs-section-title", tr("caeldir.prefs.theme_contrast", "Theme & Contrast")),
          );

          const modeRow = el("div", "prefs-row");
          modeRow.appendChild(
            el("div", "prefs-row-label", tr("caeldir.prefs.theme_mode", "Theme Mode")),
          );
          const seg = el("div", "seg-group three");
          ["system", "light", "dark"].forEach((mode) => {
            const btn = el("button", "seg-btn", themeModeLabel(mode));
            btn.type = "button";
            if (state.config.theme_mode === mode) btn.classList.add("active", "cael-active");
            btn.addEventListener("click", () => {
              setThemeMode(mode);
              seg.querySelectorAll(".seg-btn").forEach((b) => {
                b.classList.toggle("active", b === btn);
                b.classList.toggle("cael-active", b === btn);
              });
            });
            seg.appendChild(btn);
          });
          modeRow.appendChild(seg);
          panel.appendChild(modeRow);

          const themeRow = el("div", "prefs-row");
          themeRow.appendChild(
            el("label", "prefs-row-label", tr("caeldir.prefs.color_theme", "Color Theme")),
          );
          const sel = el("select", "pop-select");
          sel.id = "pref-color-theme";
          UI.orderThemes(state.themes).forEach((t) => {
            const opt = document.createElement("option");
            opt.value = t.id;
            const label = UI.themeDisplayName(t);
            opt.textContent = t.is_user
              ? tr("caeldir.prefs.theme_custom_suffix", "{name} (Custom)", { name: label })
              : label;
            sel.appendChild(opt);
          });
          sel.value = state.config.color_theme || "default";
          sel.addEventListener("change", () => {
            postIpc("set_pref", { key: "color_theme", value: sel.value });
          });
          themeRow.appendChild(sel);
          panel.appendChild(themeRow);

          state.activeAccentPrefsApi = UI.buildAccentPrefsSection({
            accentLight: state.config.accent_light,
            accentDark: state.config.accent_dark,
            effectiveTheme: state.effectiveTheme,
            onChange: (mode, value) => {
              const key = mode === "dark" ? "accent_dark" : "accent_light";
              state.config[key] = value;
              postIpc("set_pref", { key, value });
            },
          });
          panel.appendChild(state.activeAccentPrefsApi.element);

          const makeCheck = (key, label, desc) => {
            const row = el("div", "prefs-row");
            const lbl = el("label", "pop-check");
            const cb = document.createElement("input");
            cb.type = "checkbox";
            cb.checked = Boolean(state.config[key]);
            cb.addEventListener("change", () => {
              postIpc("set_pref", { key, value: cb.checked });
            });
            lbl.appendChild(cb);
            lbl.appendChild(el("span", "", label));
            row.appendChild(lbl);
            if (desc) row.appendChild(el("div", "prefs-desc", desc));
            return row;
          };

          panel.appendChild(
            makeCheck(
              "boost_contrast",
              tr("caeldir.prefs.boost_contrast", "Boost UI Contrast"),
              tr(
                "caeldir.prefs.boost_contrast_desc",
                "Stronger borders and WCAG 2.1 AA accent highlights.",
              ),
            ),
          );
          panel.appendChild(
            makeCheck(
              "backdrop_blur",
              tr("caeldir.prefs.backdrop_blur", "Modal Backdrop Blur"),
              tr(
                "caeldir.prefs.backdrop_blur_desc",
                "Blur background behind dialogs (uses extra GPU/CPU).",
              ),
            ),
          );
          if (boot.is_windows) {
            panel.appendChild(
              makeCheck(
                "match_titlebar_color",
                tr("caeldir.prefs.match_titlebar", "Match Titlebar Color"),
                tr(
                  "caeldir.prefs.match_titlebar_desc",
                  "Tint the Windows caption bar to match the active theme.",
                ),
              ),
            );
            panel.appendChild(
              makeCheck(
                "mica_backdrop",
                tr("caeldir.prefs.mica_backdrop", "Mica Window Backdrop"),
                tr(
                  "caeldir.prefs.mica_backdrop_desc",
                  "Enable Windows 11 translucent Mica backdrop.",
                ),
              ),
            );
          }

          state.activeThemeActionsApi = UI.buildThemeActionsSection({
            deferReloadStatus: true,
            warnings: state.themeWarnings,
            showCustomCss: true,
            customCssLabel: tr("caeldir.prefs.open_custom_css", "Open custom.css"),
            onOpenFolder: () => postIpc("open_themes_dir"),
            onOpenCustomCss: () => postIpc("open_custom_css"),
            onExportCurrent: () => postIpc("export_theme"),
            onReload: () => postIpc("reload_themes"),
          });
          panel.appendChild(state.activeThemeActionsApi.element);

          if (!state.systemFonts && !state.loadingSystemFonts) {
            state.loadingSystemFonts = true;
            postIpc("list_fonts", {});
          }
          state.activeFontPrefsApi = UI.buildFontPrefsSection({
            uiFont: state.config.ui_font,
            monoFont: state.config.mono_font,
            systemFonts: state.systemFonts,
            userFonts: state.userFonts,
            loadingSystemFonts: state.loadingSystemFonts,
            onUiFontChange: (value) => postIpc("set_pref", { key: "ui_font", value }),
            onMonoFontChange: (value) => postIpc("set_pref", { key: "mono_font", value }),
            onOpenFontsFolder: () => postIpc("open_fonts_folder", {}),
            onReloadFonts: () => postIpc("reload_fonts", {}),
          });
          panel.appendChild(state.activeFontPrefsApi.element);
        },
      },
      UI.buildLanguagePrefsCategory({
        configLanguage: i18nPayload.config_language,
        activeLocale: i18nPayload.active_locale,
        systemLocale: i18nPayload.system_locale,
        availableLocales: i18nPayload.available_locales,
        localesDirDisplay: i18nPayload.locales_dir_display,
        sharedLocalesDirDisplay: i18nPayload.shared_locales_dir_display,
        loadWarnings: i18nPayload.load_warnings,
        onChange: (language) => postIpc("set_language", { language }),
        onReload: () => postIpc("reload_locales"),
        onOpenFolder: () => postIpc("open_locales_folder"),
        onExportTemplate: () => postIpc("export_locale_template", { mode: "english" }),
        onExportCurrent: () => postIpc("export_locale_template", { mode: "current" }),
      }),
      {
        id: "behavior",
        label: tr("caeldir.prefs.behavior", "Behavior"),
        render: (panel) => {
          panel.textContent = "";
          panel.appendChild(
            el(
              "h3",
              "prefs-section-title",
              tr("caeldir.prefs.scanning_layout", "Scanning & Layout"),
            ),
          );
          const hiddenRow = el("div", "prefs-row");
          const hiddenLbl = el("label", "pop-check");
          const hiddenCb = document.createElement("input");
          hiddenCb.type = "checkbox";
          hiddenCb.checked = Boolean(state.config.show_hidden);
          hiddenCb.addEventListener("change", () => {
            postIpc("set_pref", { key: "show_hidden", value: hiddenCb.checked });
            state.config.show_hidden = hiddenCb.checked;
            requestDirQuery(false);
          });
          hiddenLbl.appendChild(hiddenCb);
          hiddenLbl.appendChild(
            el("span", "", tr("caeldir.prefs.show_hidden", "Show dotfiles (leading dot)")),
          );
          hiddenRow.appendChild(hiddenLbl);
          panel.appendChild(hiddenRow);

          const tileRow = el("div", "prefs-row");
          tileRow.appendChild(
            el(
              "label",
              "prefs-row-label",
              tr("caeldir.prefs.max_treemap_tiles", "Max Treemap Tiles"),
            ),
          );
          const tileSel = el("select", "pop-select");
          [12, 16, 24, 36, 48, 64].forEach((n) => {
            const opt = document.createElement("option");
            opt.value = String(n);
            opt.textContent = tr("caeldir.count.tiles", "{count} tiles", { count: n });
            tileSel.appendChild(opt);
          });
          tileSel.value = String(state.config.treemap_max_tiles || 24);
          tileSel.addEventListener("change", () => {
            const val = Number(tileSel.value) || 24;
            postIpc("set_pref", { key: "treemap_max_tiles", value: val });
            state.config.treemap_max_tiles = val;
            requestDirQuery(false);
          });
          tileRow.appendChild(tileSel);
          panel.appendChild(tileRow);
        },
      },
      {
        id: "performance",
        label: tr("caeldir.prefs.performance", "Performance"),
        render: (panel) => {
          panel.textContent = "";
          panel.appendChild(
            el(
              "h3",
              "prefs-section-title",
              tr("caeldir.prefs.diagnostics_rendering", "Diagnostics & Rendering"),
            ),
          );
          const ramRow = el("div", "prefs-row");
          const ramLbl = el("label", "pop-check");
          const ramCb = document.createElement("input");
          ramCb.type = "checkbox";
          ramCb.checked = Boolean(state.config.show_ram_metrics);
          ramCb.addEventListener("change", () => {
            postIpc("set_pref", { key: "show_ram_metrics", value: ramCb.checked });
            state.config.show_ram_metrics = ramCb.checked;
            syncRamTimer();
          });
          ramLbl.appendChild(ramCb);
          ramLbl.appendChild(
            el(
              "span",
              "",
              tr("caeldir.prefs.show_ram_metrics", "Show memory metrics in status bar"),
            ),
          );
          ramRow.appendChild(ramLbl);
          ramRow.appendChild(
            el(
              "div",
              "prefs-desc",
              tr(
                "caeldir.prefs.show_ram_metrics_desc",
                "Off by default; zero polling occurs when disabled.",
              ),
            ),
          );
          panel.appendChild(ramRow);

          const gpuRow = el("div", "prefs-row");
          const gpuLbl = el("label", "pop-check");
          const gpuCb = document.createElement("input");
          gpuCb.type = "checkbox";
          gpuCb.checked = Boolean(state.config.gpu_acceleration);
          gpuCb.addEventListener("change", () => {
            postIpc("set_pref", { key: "gpu_acceleration", value: gpuCb.checked });
          });
          gpuLbl.appendChild(gpuCb);
          gpuLbl.appendChild(
            el(
              "span",
              "",
              tr("caeldir.prefs.gpu_acceleration", "GPU Acceleration (restart required)"),
            ),
          );
          gpuRow.appendChild(gpuLbl);
          panel.appendChild(gpuRow);
        },
      },
    ];

    UI.openPrefsModal({
      title: tr("common.prefs.title", "Preferences"),
      activeTab: typeof activeTab === "string" ? activeTab : undefined,
      preserveFocus: typeof preserveFocus === "boolean" ? preserveFocus : false,
      categories,
      onClose: () => {
        state.activeFontPrefsApi = null;
        state.activeThemeActionsApi = null;
        state.activeAccentPrefsApi = null;
      },
    });
  }

  function openAbout() {
    UI.openAboutModal({
      name: boot.app_name || "CaelDIR",
      version: boot.version || "0.6.0",
      description: tr(
        "caeldir.app.description",
        boot.description ||
          "Fast, offline disk usage analyzer with interactive treemap, expandable folder tree, and extension breakdown.",
      ),
      repoUrl: boot.repo_url,
      licenseUrl: boot.license_url,
      iconUrl: "/icon-128.png",
      onOpenUrl: (url) => postIpc("open_external", { url }),
      onCheckUpdates: () => postIpc("check_updates"),
    });
  }

  function openPalette() {
    const cmdBadge = tr("common.palette.badge_cmd", "Cmd");
    const themeBadge = tr("caeldir.palette.badge_theme", "Theme");
    const extBadge = tr("caeldir.palette.badge_ext", "Ext");
    const provider = {
      placeholder: tr(
        "caeldir.palette.placeholder",
        "Type to search commands, themes, or extensions…",
      ),
      hints: [
        { prefix: ">", label: tr("common.palette.hint_commands", "commands") },
        { prefix: "@", label: tr("common.palette.hint_themes", "themes") },
        { prefix: "#", label: tr("caeldir.palette.hint_extensions", "extensions") },
      ],
      getItems: (_query, _mode) => {
        const items = [
          {
            badge: cmdBadge,
            mode: "commands",
            title: tr("caeldir.menu.open_folder_ellipsis", "Open Folder…"),
            sub: "Ctrl+O",
            run: () => postIpc("choose_folder"),
          },
          {
            badge: cmdBadge,
            mode: "commands",
            title: tr("caeldir.menu.rescan_folder", "Rescan Folder"),
            sub: "Ctrl+R",
            run: () => postIpc("rescan"),
          },
          {
            badge: cmdBadge,
            mode: "commands",
            title: tr("caeldir.palette.cmd_parent", "Go to Parent Folder"),
            sub: "Backspace",
            run: () => {
              if (state.listing && state.listing.parent_id !== null) {
                navigateToDir(state.listing.parent_id);
              }
            },
          },
          {
            badge: cmdBadge,
            mode: "commands",
            title: tr("caeldir.menu.collapse_all", "Collapse All Folders"),
            sub: "",
            run: () => collapseAllFolders(),
          },
          {
            badge: cmdBadge,
            mode: "commands",
            title: tr("caeldir.palette.cmd_toggle_treemap", "Toggle Treemap"),
            sub: "",
            run: () => toggleTreemap(),
          },
          {
            badge: cmdBadge,
            mode: "commands",
            title: tr("caeldir.palette.cmd_toggle_extensions", "Toggle Extensions Panel"),
            sub: "",
            run: () => toggleExtensions(),
          },
          {
            badge: cmdBadge,
            mode: "commands",
            title: tr("caeldir.palette.cmd_toggle_filter", "Toggle Filter Bar"),
            sub: "Ctrl+F",
            run: () => toggleFilterBar(),
          },
          {
            badge: cmdBadge,
            mode: "commands",
            title: tr("caeldir.menu.zoom_in", "Zoom In"),
            sub: "Ctrl+=",
            run: () => stepZoom(10),
          },
          {
            badge: cmdBadge,
            mode: "commands",
            title: tr("caeldir.menu.zoom_out", "Zoom Out"),
            sub: "Ctrl+-",
            run: () => stepZoom(-10),
          },
          {
            badge: cmdBadge,
            mode: "commands",
            title: tr("caeldir.menu.reset_zoom", "Reset Zoom"),
            sub: "Ctrl+0",
            run: () => resetZoom(),
          },
          {
            badge: cmdBadge,
            mode: "commands",
            title: tr("caeldir.menu.preferences", "Preferences…"),
            sub: "Ctrl+,",
            run: () => openPreferences(),
          },
          {
            badge: cmdBadge,
            mode: "commands",
            title: tr("caeldir.palette.cmd_always_on_top", "Toggle Always on Top"),
            sub: "Ctrl+Shift+P",
            run: () => postIpc("toggle_always_on_top"),
          },
          {
            badge: cmdBadge,
            mode: "commands",
            title: tr("caeldir.palette.cmd_fullscreen", "Toggle Fullscreen"),
            sub: "F11",
            run: () => postIpc("toggle_fullscreen"),
          },
          {
            badge: cmdBadge,
            mode: "commands",
            title: tr("caeldir.palette.cmd_about", "About CaelDIR"),
            sub: "",
            run: () => openAbout(),
          },
        ];
        UI.orderThemes(state.themes).forEach((t) => {
          items.push({
            badge: themeBadge,
            mode: "themes",
            title: UI.themeDisplayName(t),
            sub: t.is_user
              ? tr("caeldir.palette.theme_custom", "Custom theme")
              : tr("caeldir.palette.theme_builtin", "Built-in"),
            run: () => postIpc("set_pref", { key: "color_theme", value: t.id }),
          });
        });
        state.extensions.slice(0, 60).forEach((ext) => {
          const val = ext.ext === "" ? "__none__" : ext.ext;
          items.push({
            badge: extBadge,
            mode: "headings",
            title: extDisplayLabel(ext),
            sub: tr("caeldir.ext.sub_label", "{size} · {files}", {
              size: formatBytes(ext.total_bytes),
              files: tr("caeldir.count.files", "{count} files", {
                count: Number(ext.file_count) || 0,
              }),
            }),
            run: () => {
              state.filterExt = val;
              const sel = document.getElementById("filter-ext");
              if (sel) sel.value = val;
              requestDirQuery(false);
              renderExtensions();
            },
          });
        });
        return items;
      },
    };
    UI.openCommandPalette(provider, "");
  }

  function copyTextToClipboard(text) {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      navigator.clipboard
        .writeText(text)
        .then(() => UI.showToast(tr("caeldir.toast.path_copied", "Path copied to clipboard.")))
        .catch(() => fallbackCopy(text));
    } else {
      fallbackCopy(text);
    }
  }

  function fallbackCopy(text) {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.style.position = "fixed";
    ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.select();
    try {
      document.execCommand("copy");
      UI.showToast(tr("caeldir.toast.path_copied", "Path copied to clipboard."));
    } catch (_err) {
      UI.showToast(tr("caeldir.toast.copy_failed", "Could not copy path."));
    }
    ta.remove();
  }

  function handleServerMessage(msg) {
    if (!msg || typeof msg !== "object") return;
    switch (msg.type) {
      case "scan_started":
        if (typeof msg.scan_gen === "number" && msg.scan_gen < state.scanGen) return;
        state.scanGen = msg.scan_gen;
        state.scanning = true;
        clearResultsForNewScan(msg.root_display || "");
        break;
      case "scan_progress":
        if (msg.scan_gen !== state.scanGen) return;
        state.scanProgressStats = msg.stats || null;
        renderScanProgressStats(state.scanProgressStats);
        break;
      case "scan_complete":
        if (msg.scan_gen < state.scanGen) return;
        state.scanGen = msg.scan_gen;
        state.scanning = false;
        state.scanProgressStats = null;
        state.rootPath = msg.root_path;
        state.rootDisplay = msg.root_display;
        state.stats = msg.stats;
        state.extensions = Array.isArray(msg.extensions) ? msg.extensions : [];
        state.filterExt = "";
        state.selectedNodeId = null;
        state.expandedIds.clear();
        document.getElementById("scan-banner")?.classList.add("hidden");
        document.getElementById("scanning-state")?.classList.add("hidden");
        setStatusByKey("ready");
        renderExtensions();
        showAnalyzerListing(msg.listing, false);
        UI.announce(
          tr("caeldir.scan.complete_announce", "Scanned {files} totaling {size}.", {
            files: tr("caeldir.count.files", "{count} files", {
              count: Number(msg.stats?.scanned_files) || 0,
            }),
            size: formatBytes(msg.stats?.total_bytes),
          }),
        );
        break;
      case "scan_cancelled":
        if (msg.scan_gen !== state.scanGen) return;
        state.scanning = false;
        state.scanProgressStats = null;
        document.getElementById("scan-banner")?.classList.add("hidden");
        document.getElementById("scanning-state")?.classList.add("hidden");
        if (!state.listing) {
          document.getElementById("empty-state")?.classList.remove("hidden");
        }
        setStatusByKey("cancelled");
        UI.announce(tr("caeldir.scan.cancelled_announce", "Scan cancelled."));
        renderToolbar();
        break;
      case "scan_error":
        state.scanning = false;
        state.scanProgressStats = null;
        document.getElementById("scan-banner")?.classList.add("hidden");
        document.getElementById("scanning-state")?.classList.add("hidden");
        if (!state.listing) {
          document.getElementById("empty-state")?.classList.remove("hidden");
        }
        setStatusByKey("blocked");
        UI.openAppDialog({
          id: 0,
          level: "warning",
          title: msg.headline || tr("caeldir.scan.error_title", "Scan Error"),
          message: msg.detail || tr("caeldir.scan.error_fallback", "Unable to scan folder."),
          buttons: [{ id: "ok", label: tr("common.dialog.ok", "OK"), variant: "primary" }],
          cancel_id: "ok",
          default_focus_id: "ok",
        });
        renderToolbar();
        break;
      case "dir_listing":
        if (msg.scan_gen !== state.scanGen || msg.query_id < state.queryId) return;
        showAnalyzerListing(msg.listing, msg.listing.offset > 0);
        break;
      case "path_to_copy":
        if (typeof msg.path === "string") copyTextToClipboard(msg.path);
        break;
      case "theme_applied":
        applyThemePayload(msg);
        break;
      case "themes_reloaded": {
        if (Array.isArray(msg.themes)) state.themes = msg.themes;
        if (Array.isArray(msg.theme_warnings)) state.themeWarnings = msg.theme_warnings;
        if (typeof msg.css === "string") {
          const styleEl = document.getElementById("cael-theme-style");
          if (styleEl) styleEl.textContent = msg.css;
        }
        const themeSel = document.getElementById("pref-color-theme");
        if (themeSel) {
          const current = state.config.color_theme || "default";
          themeSel.textContent = "";
          UI.orderThemes(state.themes).forEach((t) => {
            const opt = document.createElement("option");
            opt.value = t.id;
            const label = UI.themeDisplayName(t);
            opt.textContent = t.is_user
              ? tr("caeldir.prefs.theme_custom_suffix", "{name} (Custom)", { name: label })
              : label;
            themeSel.appendChild(opt);
          });
          themeSel.value = state.themes.some((t) => t.id === current) ? current : "default";
        }
        state.activeThemeActionsApi?.updateWarnings(
          state.themeWarnings,
          tr("common.prefs.theme.reloaded", "Themes reloaded."),
        );
        break;
      }
      case "recent_updated":
        state.recent = Array.isArray(msg.items) ? msg.items : [];
        renderRecentDirs();
        break;
      case "config_updated":
        if (msg.config) {
          state.config = { ...state.config, ...msg.config };
          UI.applyFontPreferences({
            uiFont: state.config.ui_font,
            monoFont: state.config.mono_font,
          });
          state.activeFontPrefsApi?.updateLists({
            uiFont: state.config.ui_font,
            monoFont: state.config.mono_font,
          });
          state.activeAccentPrefsApi?.sync({
            accentLight: state.config.accent_light,
            accentDark: state.config.accent_dark,
            effectiveTheme: state.effectiveTheme,
          });
          applyZoomScale();
          syncRamTimer();
          renderToolbar();
        }
        break;
      case "fonts_listed":
        if (msg.fonts) {
          state.systemFonts = msg.fonts;
          state.loadingSystemFonts = false;
          state.activeFontPrefsApi?.updateLists({
            systemFonts: state.systemFonts,
            loadingSystemFonts: false,
          });
        }
        break;
      case "user_fonts_updated":
        if (msg.user_fonts) {
          state.userFonts = msg.user_fonts;
          UI.syncUserFontFaces(state.userFonts.faces);
          state.activeFontPrefsApi?.updateLists({
            userFonts: state.userFonts,
          });
        }
        break;
      case "update_result":
        UI.setUpdateResult(msg.result);
        break;
      case "ram_metrics": {
        if (msg.metrics && state.config.show_ram_metrics) {
          state.lastRamBytes = Number(msg.metrics.total_bytes) || 0;
          renderStatusBar();
        }
        break;
      }
      case "i18n_updated": {
        if (!msg.i18n || typeof msg.i18n !== "object") break;
        boot.i18n = msg.i18n;
        if (I18n && typeof I18n.init === "function") {
          I18n.init(msg.i18n);
        }
        applyDynamicDomI18n();
        renderFilterMinSizeOptions();
        renderToolbar();
        renderStatusBar();
        renderRecentDirs();
        renderExtensions();
        if (state.scanning) {
          const scanTitle = document.getElementById("scanning-state-label");
          if (scanTitle) {
            scanTitle.textContent = tr("caeldir.scan.scanning_path", "Scanning {path}…", {
              path: state.rootDisplay,
            });
          }
          const bannerLabel = document.getElementById("scan-banner-label");
          if (bannerLabel) {
            bannerLabel.textContent = tr("caeldir.scan.scanning", "Scanning…");
          }
          renderScanProgressStats(state.scanProgressStats);
        }
        if (state.listing) {
          const wrap = document.getElementById("dir-table-wrap");
          const prevScroll = wrap ? wrap.scrollTop : 0;
          renderBreadcrumbs(state.listing);
          renderTreemap(state.listing);
          renderTableRows(
            {
              ...state.listing,
              rows: state.loadedRows.slice(),
            },
            false,
          );
          if (wrap) wrap.scrollTop = prevScroll;
        } else {
          const caption = document.getElementById("dir-table-caption");
          if (caption) {
            caption.textContent = tr("caeldir.table.caption_default", "Directory contents");
          }
        }
        const prefsModal = document.getElementById("prefs-modal");
        if (prefsModal && !prefsModal.classList.contains("hidden")) {
          const activeTabBtn = prefsModal.querySelector(
            ".prefs-nav-btn[aria-current='page'], .prefs-nav-btn.active",
          );
          const activeTab = activeTabBtn?.getAttribute("data-prefs-tab") || "language";
          openPreferences(activeTab, true);
        }
        break;
      }
      case "dialog":
        if (msg.spec) {
          UI.openAppDialog(msg.spec, (choice, spec) => {
            if (spec && spec.id > 0) {
              postIpc("dialog_response", { id: spec.id, choice });
            }
          });
        }
        break;
      case "toast":
        if (msg.message) UI.showToast(msg.message);
        break;
      default:
        break;
    }
  }

  window.__caelReceive = handleServerMessage;

  function wireControls() {
    document
      .getElementById("btn-empty-open")
      ?.addEventListener("click", () => postIpc("choose_folder"));
    document
      .getElementById("btn-cancel-scan")
      ?.addEventListener("click", () => postIpc("cancel_scan"));
    document
      .getElementById("btn-cancel-scan-empty")
      ?.addEventListener("click", () => postIpc("cancel_scan"));
    document
      .getElementById("btn-clear-recent")
      ?.addEventListener("click", () => postIpc("clear_recent"));
    document.getElementById("btn-clear-ext")?.addEventListener("click", () => {
      state.filterExt = "";
      const sel = document.getElementById("filter-ext");
      if (sel) sel.value = "";
      requestDirQuery(false);
      renderExtensions();
    });
    document
      .getElementById("btn-show-more")
      ?.addEventListener("click", () => requestDirQuery(true));

    const filterInput = document.getElementById("filter-text");
    filterInput?.addEventListener("input", () => {
      if (state.filterDebounce) clearTimeout(state.filterDebounce);
      state.filterDebounce = setTimeout(() => {
        state.filterText = filterInput.value || "";
        requestDirQuery(false);
      }, 120);
    });

    const filterExt = document.getElementById("filter-ext");
    filterExt?.addEventListener("change", () => {
      state.filterExt = filterExt.value || "";
      requestDirQuery(false);
      renderExtensions();
    });

    const filterMinSize = document.getElementById("filter-min-size");
    filterMinSize?.addEventListener("change", () => {
      state.minSize = Number(filterMinSize.value) || 0;
      requestDirQuery(false);
    });

    document.getElementById("btn-filter-clear")?.addEventListener("click", () => {
      state.filterText = "";
      state.filterExt = "";
      state.minSize = 0;
      if (filterInput) filterInput.value = "";
      if (filterExt) filterExt.value = "";
      if (filterMinSize) filterMinSize.value = "0";
      requestDirQuery(false);
      renderExtensions();
    });

    document.querySelectorAll("#dir-table .sort-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        const col = btn.getAttribute("data-sort") || "size";
        if (state.sortCol === col) {
          state.sortDir = state.sortDir === "asc" ? "desc" : "asc";
        } else {
          state.sortCol = col;
          state.sortDir = col === "name" || col === "type" ? "asc" : "desc";
        }
        updateSortHeaders();
        requestDirQuery(false);
        const colLabelKey = {
          name: "caeldir.table.col_name",
          size: "caeldir.table.col_size",
          percent: "caeldir.table.col_percent",
          files: "caeldir.table.col_files",
          type: "caeldir.table.col_type",
        }[col];
        const colLabel = colLabelKey ? tr(colLabelKey, col) : col;
        const dirLabel =
          state.sortDir === "asc"
            ? tr("caeldir.table.sort_asc", "ascending")
            : tr("caeldir.table.sort_desc", "descending");
        UI.announce(
          tr("caeldir.table.sorted_announce", "Sorted by {column}, {direction}.", {
            column: colLabel,
            direction: dirLabel,
          }),
        );
      });
    });

    const wrap = document.getElementById("dir-table-wrap");
    if (wrap) {
      const hasScrollEnd = "onscrollend" in window;
      const finishScroll = () => {
        state.isScrolling = false;
      };
      wrap.addEventListener(
        "scroll",
        () => {
          if (!state.scrollRaf) {
            state.scrollRaf = requestAnimationFrame(() => {
              state.scrollRaf = 0;
              if (!state.isScrolling) {
                state.isScrolling = true;
                syncHoverHighlight(null);
              }
            });
          }
          if (!hasScrollEnd) {
            if (state.scrollEndTimer) clearTimeout(state.scrollEndTimer);
            state.scrollEndTimer = setTimeout(finishScroll, 100);
          }
        },
        { passive: true },
      );
      if (hasScrollEnd) {
        wrap.addEventListener("scrollend", finishScroll, { passive: true });
      }
    }

    document.addEventListener("click", (e) => {
      const menu = document.getElementById("context-menu");
      if (menu && !menu.classList.contains("hidden") && !menu.contains(e.target)) {
        closeContextMenu();
      }
    });

    const panes = ["#toolbar", "#treemap", "#dir-table-wrap", "#extensions-pane"];
    UI.wireGlobalShortcuts({
      onOpen: () => postIpc("choose_folder"),
      onReload: () => {
        UI.spinIconButton(document.getElementById("btn-rescan"));
        postIpc("rescan");
      },
      onFind: () => toggleFilterBar(true),
      onCommandPalette: () => openPalette(),
      onPreferences: () => openPreferences(),
      onCycleTheme: () => cycleThemeMode(),
      onAlwaysOnTop: () => postIpc("toggle_always_on_top"),
      onFullscreen: () => postIpc("toggle_fullscreen"),
      onZoomIn: () => stepZoom(10),
      onZoomOut: () => stepZoom(-10),
      onZoomReset: () => resetZoom(),
      onEscape: () => {
        if (UI.getActivePopover()) {
          UI.closeMenuPopover(true);
          return true;
        }
        const menu = document.getElementById("context-menu");
        if (menu && !menu.classList.contains("hidden")) {
          closeContextMenu();
          return true;
        }
        const filterBar = document.getElementById("filter-bar");
        if (filterBar && !filterBar.classList.contains("hidden")) {
          toggleFilterBar(false);
          return true;
        }
        return false;
      },
      onCyclePane: (dir) => {
        const targets = panes
          .map((sel) => document.querySelector(sel))
          .filter((n) => n && !n.classList.contains("hidden") && n.getClientRects().length > 0);
        if (!targets.length) return;
        const curIdx = targets.findIndex((t) => t.contains(document.activeElement));
        const nextIdx = (curIdx + dir + targets.length) % targets.length;
        const target = targets[nextIdx];
        if (target instanceof HTMLElement) {
          target.focus();
        }
      },
      onContextMenu: () => {
        if (!state.listing || state.selectedNodeId === null) return;
        const row = getSelectedRow();
        if (!row) return;
        const elRow = document.querySelector(`.dir-table tbody tr[data-node-id="${row.id}"]`);
        const rect = elRow ? elRow.getBoundingClientRect() : { left: 40, bottom: 120 };
        showItemContextMenu(
          rect.left + 20,
          rect.bottom,
          row.id,
          row.kind === "dir",
          row.kind === "skipped_link",
        );
      },
      extra: (e, ctx) => {
        if (
          !ctx.inEditable &&
          (e.key === "Backspace" || (e.altKey && e.key === "ArrowUp")) &&
          state.listing &&
          state.listing.parent_id !== null
        ) {
          e.preventDefault();
          navigateToDir(state.listing.parent_id);
        }
      },
    });
  }

  UI.syncUserFontFaces(state.userFonts.faces);
  UI.applyFontPreferences({
    uiFont: state.config.ui_font,
    monoFont: state.config.mono_font,
  });
  applyZoomScale();
  applyDynamicDomI18n();
  renderFilterMinSizeOptions();
  renderToolbar();
  renderStatusBar();
  renderRecentDirs();
  updateSortHeaders();
  syncRamTimer();
  wireControls();
  postIpc("ready");
})();
