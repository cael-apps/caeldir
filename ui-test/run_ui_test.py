#!/usr/bin/env python3
"""Tier 2 Playwright UI conformance harness for CaelDIR."""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts" / "ci"))

import cael_ui_conformance as conf  # noqa: E402


def emit_shell(out_dir: Path) -> None:
    env = dict(os.environ)
    empty_cfg = out_dir.parent / f"{out_dir.name}-cfg"
    empty_cfg.mkdir(parents=True, exist_ok=True)
    env["APPDATA"] = str(empty_cfg)
    env["XDG_CONFIG_HOME"] = str(empty_cfg)
    subprocess.run(
        ["cargo", "run", "--quiet", "--example", "emit_ui_shell", "--", str(out_dir)],
        cwd=str(ROOT),
        env=env,
        check=True,
    )


def run_suite(shell_dir: Path) -> int:
    all_locales = json.loads((shell_dir / "all_locales.json").read_text(encoding="utf-8"))
    themes = json.loads((shell_dir / "themes.json").read_text(encoding="utf-8"))
    fixtures = json.loads((shell_dir / "fixtures.json").read_text(encoding="utf-8"))
    mock_js = (ROOT / "ui-test" / "mock.js").read_text(encoding="utf-8")

    init_data = (
        "window.__MOCK_LOCALES = " + json.dumps(all_locales, ensure_ascii=False) + ";\n"
        + "window.__MOCK_THEMES = " + json.dumps(themes, ensure_ascii=False) + ";\n"
        + "window.__MOCK_FIXTURE = " + json.dumps(fixtures, ensure_ascii=False) + ";\n"
    )

    with conf.LocalAssetServer(shell_dir) as srv:
        with conf.UiConformanceSession(
            "caeldir",
            srv.base_url,
            viewport=(1280, 800),
            init_scripts=[init_data, mock_js],
        ) as sess:
            page = sess.page
            page.goto(f"{srv.base_url}/")
            sess.wait_js(page, "() => Boolean(window.CaelUI && window.CaelI18n && window.__MOCK)")

            sess.step("boot welcome state, ready handshake, strict CSP, Atkinson fonts")
            sess.wait_js(page, "() => window.__MOCK.calls.some(c => c.action === 'ready')")
            assert page.locator("#empty-state").is_visible()
            assert page.locator("#analyzer-view").evaluate("el => el.classList.contains('hidden')")
            conf.assert_atkinson_fonts_loaded(page, ui_selector="#toolbar", expect_mono=True)
            conf.assert_no_raw_i18n_leaks(page, extra_prefixes=("caeldir",))
            conf.assert_standard_toolbar(
                page,
                expect_standard_actions=True,
                expect_secondary_ids=["btn-up"],
                expect_zoom=True,
                expect_save_absent=True,
            )

            sess.step("scan lifecycle (started -> progress -> complete) renders treemap and table")
            page.evaluate(
                "() => window.__MOCK.emitDirect({ type: 'scan_started', scan_gen: 1, root_display: window.__MOCK_FIXTURE.root_display })"
            )
            sess.wait_js(page, "() => !document.getElementById('scanning-state').classList.contains('hidden')")
            page.evaluate(
                "() => window.__MOCK.emitDirect({ type: 'scan_progress', scan_gen: 1, stats: window.__MOCK_FIXTURE.stats })"
            )
            page.evaluate("() => window.__MOCK.emitScanComplete()")
            sess.wait_js(page, "() => !document.getElementById('analyzer-view').classList.contains('hidden')")
            assert page.locator("#dir-table-body tr[data-node-id]").count() == 4
            assert page.locator("#treemap .tm-tile").count() == 3
            assert page.locator("#extensions-pane").is_visible()

            sess.step("treemap bounds and hover cross-highlight with table")
            tiles = page.evaluate(
                """() => [...document.querySelectorAll('#treemap .tm-tile')].map(el => ({
                    left: parseFloat(el.style.left),
                    top: parseFloat(el.style.top),
                    width: parseFloat(el.style.width),
                    height: parseFloat(el.style.height),
                }))"""
            )
            for t in tiles:
                assert 0 <= t["left"] <= 100 and 0 <= t["top"] <= 100, t
                assert t["width"] > 0 and t["height"] > 0, t
            page.locator('#treemap .tm-tile[data-node-id="1"]').hover()
            assert page.locator('#dir-table-body tr[data-node-id="1"]').evaluate(
                "el => el.classList.contains('is-hovered')"
            )

            sess.step("hostile BiDi badge and skipped symlink row")
            assert page.locator('#dir-table-body tr[data-node-id="3"] .bidi-badge').count() == 1
            conf.assert_no_bidi_override_leaks(page)
            skipped = page.locator('#dir-table-body tr[data-node-id="4"]')
            assert skipped.evaluate("el => el.classList.contains('row-skipped')")
            assert skipped.locator(".tree-disclosure").count() == 0

            sess.step("tree expand, sort, filter bar, and zoom")
            page.locator('#dir-table-body tr[data-node-id="1"] .tree-disclosure').click()
            sess.wait_js(page, "() => document.querySelectorAll('#dir-table-body tr[data-depth=\"1\"]').length === 2")
            page.click('#dir-table .sort-btn[data-sort="name"]')
            sess.wait_js(page, "() => window.__MOCK.calls.some(c => c.action === 'query_dir' && c.sort_col === 'name')")
            page.keyboard.press("Control+f")
            sess.wait_js(page, "() => !document.getElementById('filter-bar').classList.contains('hidden')")
            page.fill("#filter-text", "archive")
            sess.wait_js(page, "() => document.querySelectorAll('#dir-table-body tr[data-node-id]').length === 1")
            page.click("#btn-filter-clear")
            sess.wait_js(page, "() => document.querySelectorAll('#dir-table-body tr[data-node-id]').length >= 4")
            page.click("#btn-zoom-in")
            sess.wait_js(page, "() => document.documentElement.style.getPropertyValue('--zoom-scale') === '1.1'")

            sess.step("Preferences: alphabetical sort, globe icon, 66 locales, RTL/LTR, plurals, themes, fonts")
            page.locator("#btn-menu-commands").focus()
            page.keyboard.press("Control+,")
            sess.wait_js(page, "() => !document.getElementById('prefs-modal').classList.contains('hidden')")
            conf.assert_prefs_categories_sorted(page)
            page.click('[data-prefs-tab="language"]')
            sess.wait_js(page, "() => Boolean(document.getElementById('pref-language-select'))")
            conf.assert_66_locale_selector(page)
            page.locator("#pref-language-select").focus()
            page.select_option("#pref-language-select", "ar")
            sess.wait_js(page, "() => document.documentElement.lang === 'ar' && document.documentElement.dir === 'rtl'")
            assert page.evaluate("() => document.activeElement && document.activeElement.id === 'pref-language-select'")
            conf.assert_rtl_chrome_and_ltr_isolates(page, ltr_selectors=["#treemap"], expected_lang="ar")
            conf.assert_prefs_categories_sorted(page)
            conf.assert_66_locale_selector(page)
            page.click('[data-prefs-tab="appearance"]')
            conf.assert_12_themes_and_localized_names(page, "#pref-color-theme", expect_localized_default_diff=True)
            page.evaluate("""() => {
                window.__MOCK.themeWarnings = [{ file: 'shared/bad\\u202E.css', message: 'Skipped.' }];
            }""")
            page.click("#btn-themes-reload")
            sess.wait_js(page, "() => document.getElementById('pref-themes-warnings').innerText.includes('shared/bad.css')")
            conf.assert_no_bidi_override_leaks(page)
            page.click('[data-prefs-tab="language"]')
            page.select_option("#pref-language-select", "fa")
            sess.wait_js(page, "() => document.documentElement.lang === 'fa' && document.documentElement.dir === 'rtl'")
            conf.assert_rtl_chrome_and_ltr_isolates(page, ltr_selectors=["#treemap"], expected_lang="fa")
            page.select_option("#pref-language-select", "ur")
            sess.wait_js(page, "() => document.documentElement.lang === 'ur' && document.documentElement.dir === 'rtl'")
            conf.assert_rtl_chrome_and_ltr_isolates(page, ltr_selectors=["#treemap"], expected_lang="ur")

            def switch_locale(code: str) -> None:
                page.select_option("#pref-language-select", code)
                sess.wait_js(page, "(c) => document.documentElement.lang === c", arg=code)

            conf.assert_cldr_plurals(page, "caeldir.count.files", switch_locale)
            switch_locale("de-CH")
            conf.assert_prefs_categories_sorted(page)
            conf.assert_66_locale_selector(page)
            conf.assert_de_ch_zero_eszett(page, all_locales["de-CH"]["strings"])
            switch_locale("en-GB")
            assert page.evaluate("() => window.CaelI18n.t('caeldir.prefs.color_theme')") == "Colour Theme"
            page.select_option("#pref-language-select", "system")
            sess.wait_js(page, "() => document.documentElement.lang === 'en-US' && document.documentElement.dir === 'ltr'")
            page.click('[data-prefs-tab="appearance"]')
            sess.wait_js(page, "() => Array.from(document.querySelectorAll('#pref-ui-font option')).some(o => o.value === 'Arial')")
            page.select_option("#pref-ui-font", "Arial")
            sess.wait_js(page, "() => document.documentElement.style.getPropertyValue('--ui-font').includes('Arial')")
            page.select_option("#pref-ui-font", "default")
            sess.wait_js(page, "() => document.documentElement.style.getPropertyValue('--ui-font') === ''")
            conf.assert_forced_colors_and_reduced_motion(page)
            conf.assert_modal_a11y_and_focus_trap(
                page,
                "#prefs-modal",
                "#workspace",
                trigger_selector=None,
                expected_role="dialog",
                press_escape_to_close=True,
            )

            sess.step("About modal and Command Palette focus trap")
            page.click("#btn-menu-about")
            sess.wait_js(page, "() => !document.getElementById('about-modal').classList.contains('hidden')")
            assert "0.6.0" in page.locator("#about-modal").inner_text()
            page.keyboard.press("Escape")
            sess.wait_js(page, "() => document.getElementById('about-modal').classList.contains('hidden')")

            page.locator("#btn-menu-commands").focus()
            page.keyboard.press("Control+k")
            sess.wait_js(page, "() => !document.getElementById('palette-modal').classList.contains('hidden')")
            page.fill("#palette-input", "@nord")
            assert "Nord" in page.locator(".palette-item").first.inner_text()
            conf.assert_modal_a11y_and_focus_trap(
                page,
                "#palette-modal",
                "#workspace",
                trigger_selector="#btn-menu-commands",
                expected_role="dialog",
                press_escape_to_close=True,
            )

            conf.assert_no_raw_i18n_leaks(page, extra_prefixes=("caeldir",))
            conf.assert_no_bidi_override_leaks(page)
            conf.assert_zero_errors(sess, page)

    print("CAELDIR TIER 2 UI CHECKS PASSED", flush=True)
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--shell-dir", type=Path, default=None)
    args = ap.parse_args()
    if args.shell_dir is not None:
        return run_suite(args.shell_dir)
    with tempfile.TemporaryDirectory(prefix="caeldir-ui-shell-") as td:
        out = Path(td)
        emit_shell(out)
        return run_suite(out)


if __name__ == "__main__":
    sys.exit(main())
