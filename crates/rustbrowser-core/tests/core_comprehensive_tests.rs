// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use rustbrowser_core::adblock::content_blocker_rules_json;
use rustbrowser_core::config::{
    sanitize_profile_name, AppPaths, BrowserConfig, SearchEngineKind, ThemePreference,
};
use rustbrowser_core::download_safety::resolve_safe_download_path;
use rustbrowser_core::omnibox::{
    is_local_or_private_host, is_safe_external_uri, resolve_omnibox_input, HttpsUpgradeTracker,
    OmniboxResolution,
};
use rustbrowser_core::pages::{
    escape_html, render_internal_page, render_warning_page, InternalPageData, WarningPageKind,
};
use rustbrowser_core::storage::ProfileStore;
use std::fs;
use std::os::unix::fs::PermissionsExt;

#[test]
fn config_atomic_roundtrip_and_corrupt_recovery() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let paths = AppPaths::from_test_root(tmp.path());

    // Default config check
    let def = BrowserConfig::default();
    assert_eq!(def.default_search_engine, SearchEngineKind::Google);
    assert_eq!(def.active_profile, "Default");
    assert!(def.adblock_enabled);
    assert!(def.https_first);

    // Save atomically with 0600 mode
    let mut cfg = def.clone();
    cfg.theme = ThemePreference::Light;
    cfg.default_search_engine = SearchEngineKind::DuckDuckGo;
    cfg.adblock_enabled = false;
    cfg.save_atomic(&paths.config_file)
        .expect("save atomic config");

    let mode = fs::metadata(&paths.config_file)
        .expect("stat config")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);

    let loaded = BrowserConfig::load_or_default(&paths.config_file);
    assert_eq!(loaded.theme, ThemePreference::Light);
    assert_eq!(loaded.default_search_engine, SearchEngineKind::DuckDuckGo);
    assert!(!loaded.adblock_enabled);

    // Corrupt TOML falls back cleanly without panicking
    fs::write(&paths.config_file, "this = [not valid toml").expect("write corrupt");
    let recovered = BrowserConfig::load_or_default(&paths.config_file);
    assert_eq!(recovered.default_search_engine, SearchEngineKind::Google);

    // Profile name sanitization rejects traversal / unsafe characters
    assert_eq!(sanitize_profile_name("Work-1").as_deref(), Some("Work-1"));
    assert_eq!(sanitize_profile_name("../evil"), None);
    assert_eq!(sanitize_profile_name("a/b"), None);
    assert_eq!(sanitize_profile_name(""), None);
}

#[test]
fn storage_bookmarks_history_downloads_and_session_isolation() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let paths = AppPaths::from_test_root(tmp.path());

    let db_a = paths.profile_dir("Default").join("browser.db");
    let db_b = paths.profile_dir("Work").join("browser.db");
    let store_a = ProfileStore::open(&db_a).expect("open Default store");
    let store_b = ProfileStore::open(&db_b).expect("open Work store");

    // Bookmarks CRUD & isolation
    store_a
        .add_bookmark("https://mukutist.my.id/", "Mukutist")
        .expect("add bookmark");
    assert!(store_a.is_bookmarked("https://mukutist.my.id/").unwrap());
    assert!(!store_b.is_bookmarked("https://mukutist.my.id/").unwrap());
    assert_eq!(store_a.list_bookmarks().unwrap().len(), 1);
    store_a
        .remove_bookmark("https://mukutist.my.id/")
        .expect("remove bookmark");
    assert!(!store_a.is_bookmarked("https://mukutist.my.id/").unwrap());

    // Bounded history recording & clearing
    let huge_url = format!("https://example.com/{}", "x".repeat(5_000));
    store_a
        .record_visit(&huge_url, &"T".repeat(1_000))
        .expect("record bounded visit");
    let hist = store_a.list_history(50).expect("list history");
    assert_eq!(hist.len(), 1);
    assert!(hist[0].url.len() <= 2048);
    assert!(hist[0].title.len() <= 256);
    store_a.clear_history().expect("clear history");
    assert!(store_a.list_history(50).unwrap().is_empty());

    // Downloads & session tabs roundtrip
    let dl_id = store_a
        .record_download(
            "https://example.com/app.deb",
            "/home/test/app.deb",
            "app.deb",
        )
        .expect("record download");
    store_a
        .update_download_state(dl_id, "completed", 1024, 1024, None)
        .expect("update download");
    let dls = store_a.list_downloads(10).expect("list downloads");
    assert_eq!(dls.len(), 1);
    assert_eq!(dls[0].status, "completed");

    store_a
        .save_session_tabs(
            &[
                "https://example.com/".to_string(),
                "banyux://newtab/".to_string(),
            ],
            1,
        )
        .expect("save session");
    let (tabs, active) = store_a.load_session_tabs().expect("load session");
    assert_eq!(tabs, vec!["https://example.com/", "banyux://newtab/"]);
    assert_eq!(active, 1);
}

#[test]
fn omnibox_classifies_urls_searches_local_exemptions_and_blocks_unsafe_schemes() {
    assert_eq!(
        resolve_omnibox_input("youtube.com", SearchEngineKind::Google, None, true),
        OmniboxResolution::Navigate("https://youtube.com/".to_string())
    );
    assert_eq!(
        resolve_omnibox_input(
            "http://127.0.0.1:8080/api",
            SearchEngineKind::Google,
            None,
            true
        ),
        OmniboxResolution::Navigate("http://127.0.0.1:8080/api".to_string())
    );
    assert_eq!(
        resolve_omnibox_input("localhost:3000", SearchEngineKind::Google, None, true),
        OmniboxResolution::Navigate("http://localhost:3000/".to_string())
    );
    assert_eq!(
        resolve_omnibox_input(
            "http://router.local/status",
            SearchEngineKind::Google,
            None,
            true
        ),
        OmniboxResolution::Navigate("http://router.local/status".to_string())
    );
    assert_eq!(
        resolve_omnibox_input("rust 1.80 release", SearchEngineKind::Google, None, true),
        OmniboxResolution::Navigate(
            "https://www.google.com/search?q=rust+1.80+release".to_string()
        )
    );
    assert_eq!(
        resolve_omnibox_input("banyux://history", SearchEngineKind::Google, None, true),
        OmniboxResolution::Internal("banyux://history/".to_string())
    );
    assert!(matches!(
        resolve_omnibox_input("javascript:alert(1)", SearchEngineKind::Google, None, true),
        OmniboxResolution::Blocked { .. }
    ));
    assert!(matches!(
        resolve_omnibox_input("mailto:-f/etc/passwd", SearchEngineKind::Google, None, true),
        OmniboxResolution::Blocked { .. }
    ));

    assert!(is_local_or_private_host("localhost"));
    assert!(is_local_or_private_host("app.localhost"));
    assert!(is_local_or_private_host("127.0.0.1"));
    assert!(is_local_or_private_host("::1"));
    assert!(is_local_or_private_host("nas.local"));
    assert!(is_local_or_private_host("192.168.1.1"));
    assert!(is_local_or_private_host("10.0.0.5"));
    assert!(is_local_or_private_host("172.16.4.2"));
    assert!(!is_local_or_private_host("172.32.0.1"));
    assert!(!is_local_or_private_host("youtube.com"));

    assert!(is_safe_external_uri("mailto:hello@example.com").is_ok());
    assert!(is_safe_external_uri("mailto:-oProxyCommand=id").is_err());
    assert!(is_safe_external_uri("javascript:alert(1)").is_err());
}

#[test]
fn https_upgrade_tracker_prevents_upgrade_fallback_loops() {
    let mut tracker = HttpsUpgradeTracker::default();
    assert!(!tracker.is_pending_upgrade(1, "legacy.example"));
    assert!(!tracker.is_http_exempt(1, "legacy.example"));

    tracker.mark_upgraded(1, "legacy.example");
    assert!(tracker.is_pending_upgrade(1, "legacy.example"));

    tracker.grant_http_fallback(1, "legacy.example");
    assert!(!tracker.is_pending_upgrade(1, "legacy.example"));
    assert!(tracker.is_http_exempt(1, "legacy.example"));
    // Separate tab stays protected until exempted
    assert!(!tracker.is_http_exempt(2, "legacy.example"));

    tracker.clear_tab(1);
    assert!(!tracker.is_http_exempt(1, "legacy.example"));
}

#[test]
fn adblock_rules_are_valid_webkit_content_blocker_json() {
    let raw = content_blocker_rules_json();
    let parsed: serde_json::Value = serde_json::from_str(raw).expect("valid JSON");
    let rules = parsed.as_array().expect("top-level JSON array");
    assert!(
        rules.len() >= 10,
        "expected comprehensive tracker/ad rule list"
    );

    let mut has_block = false;
    let mut has_hide = false;
    for rule in rules {
        let obj = rule.as_object().expect("rule object");
        let trigger = obj
            .get("trigger")
            .and_then(|v| v.as_object())
            .expect("trigger");
        let action = obj
            .get("action")
            .and_then(|v| v.as_object())
            .expect("action");
        let url_filter = trigger
            .get("url-filter")
            .and_then(|v| v.as_str())
            .expect("url-filter string");
        assert!(!url_filter.is_empty());
        assert!(
            !url_filter.contains('|'),
            "WebKit ContentExtension does not support '|' disjunctions: {url_filter}"
        );

        let action_type = action
            .get("type")
            .and_then(|v| v.as_str())
            .expect("action type");
        match action_type {
            "block" => has_block = true,
            "css-display-none" => {
                let selector = action
                    .get("selector")
                    .and_then(|v| v.as_str())
                    .expect("selector");
                assert!(!selector.is_empty());
                has_hide = true;
            }
            other => panic!("unexpected content blocker action type: {other}"),
        }
    }
    assert!(has_block && has_hide);
}

#[test]
fn download_safety_blocks_symlinks_traversal_and_flags_executables() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dl_dir = tmp.path().join("downloads");
    fs::create_dir_all(&dl_dir).expect("mkdir");

    // Path traversal is stripped to basename
    let (p1, exec1) = resolve_safe_download_path(&dl_dir, "../../etc/passwd").expect("sanitized");
    assert_eq!(p1, dl_dir.join("passwd"));
    assert!(!exec1);

    // Windows slashes and control chars also stripped
    let (p2, exec2) =
        resolve_safe_download_path(&dl_dir, "evil\\..\\report.pdf").expect("sanitized");
    assert_eq!(p2, dl_dir.join("report.pdf"));
    assert!(!exec2);

    // Collision suffixing "(1)", "(2)"
    fs::write(&p2, b"first").expect("write existing");
    let (p2_dup, _) = resolve_safe_download_path(&dl_dir, "report.pdf").expect("unique");
    assert_eq!(p2_dup, dl_dir.join("report (1).pdf"));
    fs::write(&p2_dup, b"second").expect("write existing dup");
    let (p2_dup2, _) = resolve_safe_download_path(&dl_dir, "report.pdf").expect("unique 2");
    assert_eq!(p2_dup2, dl_dir.join("report (2).pdf"));

    // Executable detection
    for exe_name in [
        "setup.sh",
        "Banyux.AppImage",
        "pkg.deb",
        "inst.run",
        "tool.bin",
        "run.exe",
        "a.py",
    ] {
        let (_, is_exec) = resolve_safe_download_path(&dl_dir, exe_name).expect("exe path");
        assert!(is_exec, "{exe_name} must be flagged executable");
    }

    // Long multi-byte UTF-8 filenames stay <= 180 bytes (under Linux NAME_MAX 255)
    let long_utf8 = format!("{}.tar.gz", "🦀".repeat(70));
    let (p_utf8, _) = resolve_safe_download_path(&dl_dir, &long_utf8).expect("utf8 truncated");
    let fname_bytes = p_utf8
        .file_name()
        .and_then(|s| s.to_str())
        .expect("utf8 filename")
        .len();
    assert!(
        fname_bytes <= 180,
        "expected <= 180 bytes, got {fname_bytes}"
    );

    // Empty / dot names become safe fallback filename
    let (p_empty, _) = resolve_safe_download_path(&dl_dir, "..").expect("fallback");
    assert_eq!(p_empty.parent(), Some(dl_dir.as_path()));
    assert_ne!(p_empty.file_name().and_then(|s| s.to_str()), Some(".."));

    // Reject if download root itself is a symlink
    let symlink_root = tmp.path().join("symlink-dl");
    std::os::unix::fs::symlink(&dl_dir, &symlink_root).expect("symlink");
    assert!(resolve_safe_download_path(&symlink_root, "file.txt").is_err());

    // Reject if chosen target path already exists as a symlink
    let symlink_target = dl_dir.join("sneaky.txt");
    std::os::unix::fs::symlink("/etc/hosts", &symlink_target).expect("symlink target");
    // Because resolve_safe_download_path resolves a unique non-existing path, any pre-existing symlink
    // at candidate triggers suffix skipping or rejection if parent isn't real dir; test explicitly checks no overwrite of symlink
    let (p_safe, _) = resolve_safe_download_path(&dl_dir, "sneaky.txt").expect("skips symlink");
    assert_ne!(p_safe, symlink_target);
}

#[test]
fn internal_pages_escape_html_and_lock_csp() {
    assert_eq!(
        escape_html("<script>alert(\"x&y\")</script>"),
        "&lt;script&gt;alert(&quot;x&amp;y&quot;)&lt;/script&gt;"
    );

    let store = ProfileStore::open_in_memory().expect("store");
    store
        .add_bookmark(
            "https://evil.test/?q=<script>alert(1)</script>",
            "<img onerror=alert(1)>",
        )
        .expect("bookmark");
    store
        .record_visit(
            "https://very-long-url.example/path/with/<script>xss</script>/and/long/segment/0123456789abcdef0123456789abcdef0123456789abcdef",
            "<b>Bad Title</b>",
        )
        .expect("visit");
    store
        .record_download("https://dl.example/app.sh", "/tmp/app\".sh", "app\".sh")
        .expect("dl");

    let snapshot = InternalPageData {
        config: BrowserConfig::default(),
        profile_name: "default".to_string(),
        profiles: vec!["default".to_string(), "work".to_string()],
        is_private: false,
        bookmarks: store.list_bookmarks().expect("bookmarks"),
        history: store.list_history(50).expect("history"),
        downloads: store.list_downloads(50).expect("downloads"),
        version: "0.1.0-beta".to_string(),
    };

    for uri in [
        "banyux://newtab",
        "banyux://bookmarks",
        "banyux://history",
        "banyux://downloads",
        "banyux://settings",
        "banyux://about",
    ] {
        let (html, title) = render_internal_page(uri, &snapshot);
        assert!(!title.is_empty());
        assert!(
            html.contains("Content-Security-Policy") && html.contains("default-src 'none'"),
            "{uri} missing strict CSP"
        );
        assert!(
            !html.contains("<script>alert(1)</script>")
                && !html.contains("<script>xss</script>")
                && !html.contains("<img onerror=alert(1)>")
                && !html.contains("<b>Bad Title</b>"),
            "{uri} failed HTML escaping"
        );
        assert!(!html.contains('\u{2014}'), "{uri} must not contain em-dash");
    }

    let (_, _) = render_internal_page("banyux://history", &snapshot);
    let (hist_html, _) = render_internal_page("banyux://history", &snapshot);
    assert!(hist_html.contains("overflow-wrap: anywhere"));

    let http_warn = render_warning_page(
        WarningPageKind::HttpOnlyFallback,
        "http://legacy.example/<bad>",
        "HTTPS upgrade timed out",
    );
    assert!(http_warn.contains("banyuxBridge.postMessage"));
    assert!(http_warn.contains("Continue to HTTP Site"));
    assert!(!http_warn.contains("http://legacy.example/<bad>"));

    let tls_warn = render_warning_page(
        WarningPageKind::UntrustedCertificate,
        "https://selfsigned.local/",
        "Unknown issuer <cert>",
    );
    assert!(tls_warn.contains("banyuxBridge.postMessage"));
    assert!(tls_warn.contains("Allow for This Session"));
    assert!(!tls_warn.contains("<cert>"));
}

fn check_dir_for_emdash(dir: &std::path::Path) {
    let entries = fs::read_dir(dir).expect("read_dir");
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                if name == "target" || name == "dist" || name == ".git" || name == ".superpowers" {
                    continue;
                }
            }
            check_dir_for_emdash(&p);
        } else if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
            if matches!(ext, "rs" | "sh" | "desktop" | "toml" | "svg" | "md") {
                let text = fs::read_to_string(&p).expect("read utf8 source");
                assert!(
                    !text.contains('\u{2014}'),
                    "Forbidden em-dash found in {}",
                    p.display()
                );
            }
        }
    }
}

#[test]
fn packaging_assets_and_zero_emdash_hygiene_check() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root");

    check_dir_for_emdash(&repo_root.join("crates"));
    check_dir_for_emdash(&repo_root.join("apps"));
    check_dir_for_emdash(&repo_root.join("resources"));
    check_dir_for_emdash(&repo_root.join("scripts"));
    check_dir_for_emdash(&repo_root.join("docs"));

    for root_file in ["README.md", "LICENSE"] {
        let txt = fs::read_to_string(repo_root.join(root_file)).expect("read root file");
        assert!(
            !txt.contains('\u{2014}'),
            "Forbidden em-dash found in {root_file}"
        );
    }

    let desktop =
        fs::read_to_string(repo_root.join("resources/desktop/org.banyux.RustBrowser.desktop"))
            .expect("desktop file");
    assert!(desktop.contains("Name=BANYUX Rust Browser (Beta)"));
    assert!(desktop.contains("Icon=org.banyux.RustBrowser"));
    assert!(desktop.contains("StartupWMClass=org.banyux.RustBrowser"));

    for script in ["install.sh", "uninstall.sh", "build-deb.sh"] {
        let p = repo_root.join("scripts").join(script);
        assert!(p.exists(), "missing script {script}");
        let mode = fs::metadata(&p).expect("stat").permissions().mode();
        assert_ne!(mode & 0o111, 0, "script {script} must be executable");
        if script == "install.sh" {
            let txt = fs::read_to_string(&p).expect("read install.sh");
            assert!(
                !txt.contains("xdg-settings"),
                "must not hijack default browser"
            );
            assert!(
                !txt.contains("update-alternatives"),
                "must not hijack alternatives"
            );
        }
    }

    assert!(repo_root
        .join("resources/icons/hicolor/scalable/apps/org.banyux.RustBrowser.svg")
        .exists());
    for sz in [16, 24, 32, 48, 64, 128, 256, 512] {
        let icon = repo_root.join(format!(
            "resources/icons/hicolor/{sz}x{sz}/apps/org.banyux.RustBrowser.png"
        ));
        assert!(icon.exists(), "missing PNG icon {sz}x{sz}");
    }
}
