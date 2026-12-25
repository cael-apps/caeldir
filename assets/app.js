(() => {
  "use strict";

  const boot = window.__BOOT__ || {};
  const UI = window.CaelUI;

  const state = {
    config: boot.config || {},
    themes: Array.isArray(boot.themes) ? boot.themes : [],
    recent: Array.isArray(boot.recent_display) ? boot.recent_display : [],
    effectiveTheme: boot.effective_theme || "light",
    scanGen: 0,
    queryId: 0,
    scanning: false,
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
    loadedRows: [],
    listingLimit: 1000,
    ramTimer: 0,
    filterDebounce: 0,
    isScrolling: false,
    scrollEndTimer: 0,
    scrollRaf: 0,
  };

  function postIpc(action, payload = {}) {
    if (window.ipc && typeof window.ipc.postMessage === "function") {
      window.ipc.postMessage(JSON.stringify({ action, ...payload }));
    }
  }

  function formatBytes(bytes) {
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
    return (Number(val) || 0).toLocaleString();
  }

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }

  function applyThemePayload(msg) {
    const html = document.documentElement;
    if (msg.effective_theme) {
      state.effectiveTheme = msg.effective_theme;
      html.setAttribute("data-theme", msg.effective_theme);
    }
    if (msg.theme_mode) {
      html.setAttribute("data-theme-mode", msg.theme_mode);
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
    }
  }

  function syncRamTimer() {
    if (state.ramTimer) {
      clearInterval(state.ramTimer);
      state.ramTimer = 0;
    }
    const sbMetrics = document.getElementById("sb-metrics");
    if (state.config.show_ram_metrics) {
      postIpc("request_ram_metrics");
      state.ramTimer = setInterval(() => {
        postIpc("request_ram_metrics");
      }, 4000);
    } else if (sbMetrics) {
      sbMetrics.classList.add("hidden");
      sbMetrics.textContent = "";
    }
  }

  function updateToolbarButtons() {
    const hasTree = Boolean(state.listing);
    const hasParent = Boolean(state.listing && state.listing.parent_id !== null);
    const selectedRow = getSelectedRow();
    const canReveal = Boolean(
      hasTree && (selectedRow ? selectedRow.kind !== "skipped_link" : true),
    );
    const btnRescan = document.getElementById("btn-rescan");
    const btnUp = document.getElementById("btn-up");
    const btnCopy = document.getElementById("btn-copy-path");
    const btnReveal = document.getElementById("btn-reveal");
    if (btnRescan) btnRescan.disabled = !state.rootPath && !state.scanning;
    if (btnUp) btnUp.disabled = !hasParent;
    if (btnCopy) btnCopy.disabled = !hasTree;
    if (btnReveal) btnReveal.disabled = !canReveal;
  }

  function getSelectedRow() {
    if (state.selectedNodeId === null || !state.loadedRows.length) return null;
    return state.loadedRows.find((r) => r.id === state.selectedNodeId) || null;
  }

  function setStatus(text) {
    const sb = document.getElementById("sb-status");
    if (sb) sb.textContent = text;
  }

  function updateStatusBarStats() {
    const counts = document.getElementById("sb-counts");
    const skippedSep = document.getElementById("sb-skipped-sep");
    const skipped = document.getElementById("sb-skipped");
    const elapsed = document.getElementById("sb-elapsed");
    if (!state.stats) {
      if (counts) counts.textContent = "";
      if (skippedSep) skippedSep.classList.add("hidden");
      if (skipped) skipped.classList.add("hidden");
      if (elapsed) elapsed.textContent = "";
      return;
    }
    const s = state.stats;
    if (counts) {
      counts.textContent = `${formatBytes(s.total_bytes)} · ${formatInt(s.scanned_files)} files · ${formatInt(s.scanned_dirs)} folders`;
    }
    const skipParts = [];
    if (s.skipped_links > 0) skipParts.push(`${formatInt(s.skipped_links)} links skipped`);
    if (s.skipped_errors > 0) skipParts.push(`${formatInt(s.skipped_errors)} errors`);
    if (skipParts.length > 0 && skipped && skippedSep) {
      skipped.textContent = skipParts.join(" · ");
      skipped.classList.remove("hidden");
      skippedSep.classList.remove("hidden");
    } else if (skipped && skippedSep) {
      skipped.classList.add("hidden");
      skippedSep.classList.add("hidden");
    }
    if (elapsed) {
      elapsed.textContent = `${formatInt(s.elapsed_ms)} ms`;
    }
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
      const btn = el("button", "recent-item-btn", item.display);
      btn.type = "button";
      btn.title = item.display;
      btn.addEventListener("click", () => {
        postIpc("open_folder", { path: item.path });
      });
      li.appendChild(btn);
      list.appendChild(li);
    });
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
        const sep = el("span", "crumb-sep", "›");
        sep.setAttribute("aria-hidden", "true");
        bar.appendChild(sep);
      }
      const isLast = idx === listing.breadcrumbs.length - 1;
      const btn = el("button", "crumb-btn", crumb.name);
      btn.type = "button";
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
    bar.scrollLeft = bar.scrollWidth;
  }

  function renderExtensions() {
    const aside = document.getElementById("extensions-pane");
    const list = document.getElementById("extensions-list");
    const extSelect = document.getElementById("filter-ext");
    const clearBtn = document.getElementById("btn-clear-ext");
    if (!aside || !list) return;

    if (!state.extensions.length) {
      aside.classList.add("hidden");
      list.textContent = "";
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

      const top = el("div", "ext-row-top");
      top.appendChild(el("span", "ext-name", stat.label));
      top.appendChild(el("span", "ext-bytes", formatBytes(stat.total_bytes)));
      btn.appendChild(top);

      const sub = el("div", "ext-row-sub");
      const track = el("div", "ext-mini-track");
      const fill = el("div", "ext-mini-fill");
      const pct = Math.min(100, Math.max(0, (stat.total_bytes / totalBytes) * 100));
      fill.style.width = `${pct.toFixed(1)}%`;
      track.appendChild(fill);
      sub.appendChild(track);
      sub.appendChild(el("span", "", `${formatInt(stat.file_count)}`));
      btn.appendChild(sub);

      btn.addEventListener("click", () => {
        state.filterExt = state.filterExt === value ? "" : value;
        if (extSelect) extSelect.value = state.filterExt;
        requestDirQuery(false);
        renderExtensions();
        UI.announce(
          state.filterExt
            ? `Filtering by ${stat.label} files.`
            : "Extension filter cleared.",
        );
      });
      list.appendChild(btn);
    });

    if (extSelect) {
      const prev = state.filterExt;
      extSelect.textContent = "";
      const allOpt = document.createElement("option");
      allOpt.value = "";
      allOpt.textContent = "All types";
      extSelect.appendChild(allOpt);
      state.extensions.slice(0, 120).forEach((stat) => {
        const opt = document.createElement("option");
        opt.value = stat.ext === "" ? "__none__" : stat.ext;
        opt.textContent = `${stat.label} (${formatInt(stat.file_count)})`;
        extSelect.appendChild(opt);
      });
      extSelect.value = prev;
    }
  }

  function syncHoverHighlight(nodeId) {
    state.hoveredNodeId = nodeId;
    document.querySelectorAll(".tm-tile.is-hovered, .dir-table tbody tr.is-hovered").forEach((n) => {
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
    updateToolbarButtons();
  }

  function renderTreemap(listing) {
    const container = document.getElementById("treemap");
    const summary = document.getElementById("treemap-summary");
    if (!container) return;
    container.textContent = "";
    const tiles = listing && Array.isArray(listing.treemap) ? listing.treemap : [];
    if (summary) {
      summary.textContent = listing
        ? `${formatBytes(listing.dir_size)} · ${formatInt(listing.filtered_children)} items`
        : "";
    }
    if (!tiles.length) {
      container.appendChild(el("div", "tm-empty", "No non-empty items in this view."));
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

      const sizeText = formatBytes(tile.size);
      const pctText = `${tile.percent.toFixed(1)}%`;
      const desc = `${tile.label} — ${sizeText} (${pctText})`;
      node.title = desc;
      if (!isOther) {
        node.setAttribute("aria-label", desc);
      }

      if (tile.w >= 0.06 && tile.h >= 0.14) {
        node.appendChild(el("span", "tm-label", tile.label));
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
      caption.textContent = `Directory contents for ${listing.dir_path_display} (${formatInt(listing.filtered_children)} items)`;
    }

    const frag = document.createDocumentFragment();
    listing.rows.forEach((row) => {
      const tr = document.createElement("tr");
      tr.setAttribute("data-node-id", String(row.id));
      tr.setAttribute("tabindex", "0");
      tr.setAttribute("aria-selected", state.selectedNodeId === row.id ? "true" : "false");
      if (state.selectedNodeId === row.id) tr.classList.add("is-selected");
      if (row.kind === "skipped_link") tr.classList.add("row-skipped");

      const tdName = document.createElement("td");
      tdName.title = row.name;
      const nameInner = el("div", "cell-name-inner");
      const iconText = row.kind === "dir" ? "▸" : row.kind === "skipped_link" ? "↗" : "·";
      const iconSpan = el(
        "span",
        `cell-icon ${row.kind === "dir" ? "is-dir" : row.kind === "skipped_link" ? "is-link" : ""}`,
        iconText,
      );
      iconSpan.setAttribute("aria-hidden", "true");
      nameInner.appendChild(iconSpan);
      nameInner.appendChild(el("span", "cell-name-text", row.name));
      if (row.has_bidi) {
        const badge = el("span", "bidi-badge", "BiDi");
        badge.title = "Unicode bidirectional control characters stripped for display";
        nameInner.appendChild(badge);
      }
      tdName.appendChild(nameInner);
      tr.appendChild(tdName);

      const tdSize = el("td", "td-num", row.kind === "skipped_link" ? "—" : formatBytes(row.size));
      tr.appendChild(tdSize);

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
        pctCell.appendChild(el("span", "pct-label", `${row.percent.toFixed(1)}%`));
        tdPct.appendChild(pctCell);
      }
      tr.appendChild(tdPct);

      const tdFiles = el(
        "td",
        "td-num",
        row.kind === "dir" ? formatInt(row.file_count) : row.kind === "file" ? "1" : "—",
      );
      tr.appendChild(tdFiles);

      const tdType = el("td", "", row.type_label);
      tdType.title = row.type_label;
      tr.appendChild(tdType);

      tr.addEventListener("pointerenter", () => {
        if (!state.isScrolling) syncHoverHighlight(row.id);
      });
      tr.addEventListener("pointerleave", () => syncHoverHighlight(null));
      tr.addEventListener("click", () => selectNode(row.id));
      tr.addEventListener("dblclick", () => {
        if (row.kind === "dir") navigateToDir(row.id);
      });
      tr.addEventListener("contextmenu", (e) => {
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
      tr.addEventListener("keydown", (e) => {
        if (e.key === "Enter" && row.kind === "dir") {
          e.preventDefault();
          navigateToDir(row.id);
        } else if (e.key === "ArrowDown") {
          e.preventDefault();
          const next = tr.nextElementSibling;
          if (next instanceof HTMLElement) {
            next.focus();
            const nid = Number(next.getAttribute("data-node-id"));
            if (Number.isFinite(nid)) selectNode(nid);
          }
        } else if (e.key === "ArrowUp") {
          e.preventDefault();
          const prev = tr.previousElementSibling;
          if (prev instanceof HTMLElement) {
            prev.focus();
            const nid = Number(prev.getAttribute("data-node-id"));
            if (Number.isFinite(nid)) selectNode(nid);
          }
        }
      });

      frag.appendChild(tr);
    });
    tbody.appendChild(frag);

    if (emptyMsg) {
      emptyMsg.classList.toggle("hidden", state.loadedRows.length > 0);
    }
    if (truncBar && truncLabel) {
      if (listing.truncated) {
        truncLabel.textContent = `Showing ${formatInt(state.loadedRows.length)} of ${formatInt(listing.filtered_children)} items.`;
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
    document.getElementById("analyzer-view")?.classList.remove("hidden");
    renderBreadcrumbs(listing);
    updateSortHeaders();
    if (!append) {
      renderTreemap(listing);
    }
    renderTableRows(listing, append);
    updateToolbarButtons();
  }

  function navigateToDir(dirId) {
    state.currentDirId = dirId;
    state.selectedNodeId = null;
    requestDirQuery(false);
    const wrap = document.getElementById("dir-table-wrap");
    if (wrap) wrap.scrollTop = 0;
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
      addItem("Open Folder", false, () => navigateToDir(nodeId));
    }
    addItem("Copy Path", false, () => postIpc("copy_path", { scan_gen: state.scanGen, node_id: nodeId }));
    addItem("Reveal in File Manager", isSkippedLink, () =>
      postIpc("reveal_item", { scan_gen: state.scanGen, node_id: nodeId }),
    );

    menu.classList.remove("hidden");
    const maxX = Math.max(8, window.innerWidth - 220);
    const maxY = Math.max(8, window.innerHeight - 130);
    menu.style.left = `${Math.min(x, maxX)}px`;
    menu.style.top = `${Math.min(y, maxY)}px`;
    const first = menu.querySelector(".menu-item:not(:disabled)");
    if (first instanceof HTMLElement) first.focus();
  }

  function toggleFilterBar(forceOpen) {
    const bar = document.getElementById("filter-bar");
    const btn = document.getElementById("btn-filter");
    const input = document.getElementById("filter-text");
    if (!bar) return;
    const shouldOpen = typeof forceOpen === "boolean" ? forceOpen : bar.classList.contains("hidden");
    bar.classList.toggle("hidden", !shouldOpen);
    if (btn) btn.setAttribute("aria-expanded", shouldOpen ? "true" : "false");
    if (shouldOpen && input) input.focus();
  }

  function cycleTheme() {
    if (!state.themes.length) return;
    const idx = state.themes.findIndex((t) => t.id === state.config.color_theme);
    const next = state.themes[(idx + 1) % state.themes.length];
    if (next) {
      postIpc("set_pref", { key: "color_theme", value: next.id });
      UI.showToast(`Theme: ${next.name}`);
    }
  }

  function openPreferences() {
    const categories = [
      {
        id: "appearance",
        label: "Appearance",
        render: (panel) => {
          panel.textContent = "";
          panel.appendChild(el("h3", "prefs-section-title", "Theme & Contrast"));

          const modeRow = el("div", "prefs-row");
          modeRow.appendChild(el("div", "prefs-row-label", "Theme Mode"));
          const seg = el("div", "seg-group three");
          ["system", "light", "dark"].forEach((mode) => {
            const label = mode.charAt(0).toUpperCase() + mode.slice(1);
            const btn = el("button", "seg-btn", label);
            btn.type = "button";
            if (state.config.theme_mode === mode) btn.classList.add("active", "cael-active");
            btn.addEventListener("click", () => {
              postIpc("set_pref", { key: "theme_mode", value: mode });
              state.config.theme_mode = mode;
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
          themeRow.appendChild(el("label", "prefs-row-label", "Color Theme"));
          const sel = el("select", "pop-select");
          state.themes.forEach((t) => {
            const opt = document.createElement("option");
            opt.value = t.id;
            opt.textContent = t.is_user ? `${t.name} (Custom)` : t.name;
            sel.appendChild(opt);
          });
          sel.value = state.config.color_theme || "default";
          sel.addEventListener("change", () => {
            postIpc("set_pref", { key: "color_theme", value: sel.value });
          });
          themeRow.appendChild(sel);
          panel.appendChild(themeRow);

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
            makeCheck("boost_contrast", "Boost UI Contrast", "Stronger borders and WCAG 2.1 AA accent highlights."),
          );
          panel.appendChild(
            makeCheck("backdrop_blur", "Modal Backdrop Blur", "Blur background behind dialogs (uses extra GPU/CPU)."),
          );
          if (boot.is_windows) {
            panel.appendChild(
              makeCheck("match_titlebar_color", "Match Titlebar Color", "Tint the Windows caption bar to match the active theme."),
            );
            panel.appendChild(
              makeCheck("mica_backdrop", "Mica Window Backdrop", "Enable Windows 11 translucent Mica backdrop."),
            );
          }

          const actions = el("div", "prefs-actions-row");
          const openThemes = el("button", "about-btn", "Open Themes Folder");
          openThemes.type = "button";
          openThemes.addEventListener("click", () => postIpc("open_themes_dir"));
          const openCss = el("button", "about-btn", "Open custom.css");
          openCss.type = "button";
          openCss.addEventListener("click", () => postIpc("open_custom_css"));
          const reloadThemes = el("button", "about-btn", "Reload Themes");
          reloadThemes.type = "button";
          reloadThemes.addEventListener("click", () => postIpc("reload_themes"));
          actions.appendChild(openThemes);
          actions.appendChild(openCss);
          actions.appendChild(reloadThemes);
          panel.appendChild(actions);
        },
      },
      {
        id: "behavior",
        label: "Behavior",
        render: (panel) => {
          panel.textContent = "";
          panel.appendChild(el("h3", "prefs-section-title", "Scanning & Layout"));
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
          hiddenLbl.appendChild(el("span", "", "Show dotfiles (leading dot)"));
          hiddenRow.appendChild(hiddenLbl);
          panel.appendChild(hiddenRow);

          const tileRow = el("div", "prefs-row");
          tileRow.appendChild(el("label", "prefs-row-label", "Max Treemap Tiles"));
          const tileSel = el("select", "pop-select");
          [12, 16, 24, 36, 48, 64].forEach((n) => {
            const opt = document.createElement("option");
            opt.value = String(n);
            opt.textContent = `${n} tiles`;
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
        label: "Performance",
        render: (panel) => {
          panel.textContent = "";
          panel.appendChild(el("h3", "prefs-section-title", "Diagnostics & Rendering"));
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
          ramLbl.appendChild(el("span", "", "Show RAM metrics in status bar"));
          ramRow.appendChild(ramLbl);
          ramRow.appendChild(
            el("div", "prefs-desc", "Off by default; zero polling occurs when disabled."),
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
          gpuLbl.appendChild(el("span", "", "GPU Acceleration (restart required)"));
          gpuRow.appendChild(gpuLbl);
          panel.appendChild(gpuRow);
        },
      },
    ];

    UI.openPrefsModal({
      title: "Preferences",
      categories,
    });
  }

  function openAbout() {
    UI.openAboutModal({
      name: boot.app_name || "CaelDir",
      version: boot.version || "0.1.0",
      description: boot.description || "Offline read-only disk usage & directory tree analyzer.",
      credits: "Licensed under MIT. Zero telemetry; offline by default.",
      repoUrl: boot.repo_url,
      licenseUrl: boot.license_url,
      iconUrl: "/icon-128.png",
      onOpenUrl: (url) => postIpc("open_external", { url }),
      onCheckUpdates: () => postIpc("check_updates"),
    });
  }

  function openPalette() {
    const provider = {
      placeholder: "Type to search commands, themes, or extensions…",
      hints: [
        { prefix: ">", label: "commands" },
        { prefix: "@", label: "themes" },
        { prefix: "#", label: "extensions" },
      ],
      getItems: (_query, _mode) => {
        const items = [
          {
            badge: "Cmd",
            mode: "commands",
            title: "Open Folder…",
            sub: "Ctrl+O",
            run: () => postIpc("choose_folder"),
          },
          {
            badge: "Cmd",
            mode: "commands",
            title: "Rescan Folder",
            sub: "Ctrl+R",
            run: () => postIpc("rescan"),
          },
          {
            badge: "Cmd",
            mode: "commands",
            title: "Go to Parent Folder",
            sub: "Backspace",
            run: () => {
              if (state.listing && state.listing.parent_id !== null) {
                navigateToDir(state.listing.parent_id);
              }
            },
          },
          {
            badge: "Cmd",
            mode: "commands",
            title: "Toggle Filter Bar",
            sub: "Ctrl+F",
            run: () => toggleFilterBar(),
          },
          {
            badge: "Cmd",
            mode: "commands",
            title: "Preferences…",
            sub: "Ctrl+,",
            run: () => openPreferences(),
          },
          {
            badge: "Cmd",
            mode: "commands",
            title: "Toggle Always on Top",
            sub: "Ctrl+Shift+P",
            run: () => postIpc("toggle_always_on_top"),
          },
          {
            badge: "Cmd",
            mode: "commands",
            title: "Toggle Fullscreen",
            sub: "F11",
            run: () => postIpc("toggle_fullscreen"),
          },
          {
            badge: "Cmd",
            mode: "commands",
            title: "About CaelDir",
            sub: "",
            run: () => openAbout(),
          },
        ];
        state.themes.forEach((t) => {
          items.push({
            badge: "Theme",
            mode: "themes",
            title: t.name,
            sub: t.is_user ? "Custom theme" : "Built-in",
            run: () => postIpc("set_pref", { key: "color_theme", value: t.id }),
          });
        });
        state.extensions.slice(0, 60).forEach((ext) => {
          const val = ext.ext === "" ? "__none__" : ext.ext;
          items.push({
            badge: "Ext",
            mode: "headings",
            title: ext.label,
            sub: `${formatBytes(ext.total_bytes)} · ${formatInt(ext.file_count)} files`,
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
        .then(() => UI.showToast("Path copied to clipboard."))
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
      UI.showToast("Path copied to clipboard.");
    } catch (_err) {
      UI.showToast("Could not copy path.");
    }
    ta.remove();
  }

  function handleServerMessage(msg) {
    if (!msg || typeof msg !== "object") return;
    switch (msg.type) {
      case "scan_started":
        state.scanGen = msg.scan_gen;
        state.scanning = true;
        state.rootDisplay = msg.root_display || "";
        document.getElementById("scan-banner")?.classList.remove("hidden");
        {
          const lbl = document.getElementById("scan-banner-label");
          const stats = document.getElementById("scan-banner-stats");
          if (lbl) lbl.textContent = `Scanning ${state.rootDisplay}…`;
          if (stats) stats.textContent = "";
        }
        setStatus("Scanning…");
        updateToolbarButtons();
        break;
      case "scan_progress":
        if (msg.scan_gen !== state.scanGen) return;
        {
          const stats = document.getElementById("scan-banner-stats");
          if (stats && msg.stats) {
            stats.textContent = `${formatInt(msg.stats.scanned_files)} files · ${formatBytes(msg.stats.total_bytes)}`;
          }
        }
        break;
      case "scan_complete":
        if (msg.scan_gen < state.scanGen) return;
        state.scanGen = msg.scan_gen;
        state.scanning = false;
        state.rootPath = msg.root_path;
        state.rootDisplay = msg.root_display;
        state.stats = msg.stats;
        state.extensions = Array.isArray(msg.extensions) ? msg.extensions : [];
        state.filterExt = "";
        state.selectedNodeId = null;
        document.getElementById("scan-banner")?.classList.add("hidden");
        setStatus("Ready");
        updateStatusBarStats();
        renderExtensions();
        showAnalyzerListing(msg.listing, false);
        UI.announce(
          `Scanned ${formatInt(msg.stats.scanned_files)} files totaling ${formatBytes(msg.stats.total_bytes)}.`,
        );
        break;
      case "scan_cancelled":
        if (msg.scan_gen !== state.scanGen) return;
        state.scanning = false;
        document.getElementById("scan-banner")?.classList.add("hidden");
        setStatus("Scan cancelled");
        UI.announce("Scan cancelled.");
        updateToolbarButtons();
        break;
      case "scan_error":
        state.scanning = false;
        document.getElementById("scan-banner")?.classList.add("hidden");
        setStatus("Scan blocked");
        UI.openAppDialog({
          id: 0,
          level: "warning",
          title: msg.headline || "Scan Error",
          message: msg.detail || "Unable to scan folder.",
          buttons: [{ id: "ok", label: "OK", variant: "primary" }],
          cancel_id: "ok",
          default_focus_id: "ok",
        });
        updateToolbarButtons();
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
      case "themes_reloaded":
        if (Array.isArray(msg.themes)) state.themes = msg.themes;
        if (typeof msg.css === "string") {
          const styleEl = document.getElementById("cael-theme-style");
          if (styleEl) styleEl.textContent = msg.css;
        }
        break;
      case "recent_updated":
        state.recent = Array.isArray(msg.items) ? msg.items : [];
        renderRecentDirs();
        break;
      case "config_updated":
        if (msg.config) {
          state.config = msg.config;
          syncRamTimer();
        }
        break;
      case "update_result":
        UI.setUpdateResult(msg.result);
        break;
      case "ram_metrics": {
        const elMetrics = document.getElementById("sb-metrics");
        if (elMetrics && msg.metrics && state.config.show_ram_metrics) {
          elMetrics.textContent = `RAM: ${formatBytes(msg.metrics.total_bytes)}`;
          elMetrics.classList.remove("hidden");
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
    document.getElementById("btn-open")?.addEventListener("click", () => postIpc("choose_folder"));
    document.getElementById("btn-empty-open")?.addEventListener("click", () => postIpc("choose_folder"));
    document.getElementById("btn-rescan")?.addEventListener("click", () => postIpc("rescan"));
    document.getElementById("btn-up")?.addEventListener("click", () => {
      if (state.listing && state.listing.parent_id !== null) {
        navigateToDir(state.listing.parent_id);
      }
    });
    document.getElementById("btn-filter")?.addEventListener("click", () => toggleFilterBar());
    document.getElementById("btn-copy-path")?.addEventListener("click", () => {
      if (!state.listing) return;
      const targetId = state.selectedNodeId !== null ? state.selectedNodeId : state.currentDirId;
      postIpc("copy_path", { scan_gen: state.scanGen, node_id: targetId });
    });
    document.getElementById("btn-reveal")?.addEventListener("click", () => {
      if (!state.listing) return;
      const targetId = state.selectedNodeId !== null ? state.selectedNodeId : state.currentDirId;
      postIpc("reveal_item", { scan_gen: state.scanGen, node_id: targetId });
    });
    document.getElementById("btn-palette")?.addEventListener("click", () => openPalette());
    document.getElementById("btn-prefs")?.addEventListener("click", () => openPreferences());
    document.getElementById("btn-about")?.addEventListener("click", () => openAbout());
    document.getElementById("btn-cancel-scan")?.addEventListener("click", () => postIpc("cancel_scan"));
    document.getElementById("btn-clear-recent")?.addEventListener("click", () => postIpc("clear_recent"));
    document.getElementById("btn-clear-ext")?.addEventListener("click", () => {
      state.filterExt = "";
      const sel = document.getElementById("filter-ext");
      if (sel) sel.value = "";
      requestDirQuery(false);
      renderExtensions();
    });
    document.getElementById("btn-show-more")?.addEventListener("click", () => requestDirQuery(true));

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
        UI.announce(
          `Sorted by ${col}, ${state.sortDir === "asc" ? "ascending" : "descending"}.`,
        );
      });
    });

    // Throttled scroll handling with scrollend feature detection (100ms fallback for WebKitGTK 4.1).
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
      onReload: () => postIpc("rescan"),
      onFind: () => toggleFilterBar(true),
      onCommandPalette: () => openPalette(),
      onPreferences: () => openPreferences(),
      onCycleTheme: () => cycleTheme(),
      onAlwaysOnTop: () => postIpc("toggle_always_on_top"),
      onFullscreen: () => postIpc("toggle_fullscreen"),
      onEscape: () => {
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

  renderRecentDirs();
  updateSortHeaders();
  updateToolbarButtons();
  syncRamTimer();
  wireControls();
  postIpc("ready");
})();
