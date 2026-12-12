// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use rustbrowser_core::config::{
    sanitize_profile_name, AppPaths, BrowserConfig, SearchEngineKind, ThemePreference,
};
use rustbrowser_core::omnibox::{
    is_local_or_private_host, is_safe_external_uri, resolve_omnibox_input, HttpsUpgradeTracker,
    OmniboxResolution,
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
    cfg.save_atomic(&paths.config_file).expect("save atomic config");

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
        .record_download("https://example.com/app.deb", "/home/test/app.deb", "app.deb")
        .expect("record download");
    store_a
        .update_download_state(dl_id, "completed", 1024, 1024, None)
        .expect("update download");
    let dls = store_a.list_downloads(10).expect("list downloads");
    assert_eq!(dls.len(), 1);
    assert_eq!(dls[0].status, "completed");

    store_a
        .save_session_tabs(&["https://example.com/".to_string(), "banyux://newtab/".to_string()], 1)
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
        resolve_omnibox_input("http://127.0.0.1:8080/api", SearchEngineKind::Google, None, true),
        OmniboxResolution::Navigate("http://127.0.0.1:8080/api".to_string())
    );
    assert_eq!(
        resolve_omnibox_input("localhost:3000", SearchEngineKind::Google, None, true),
        OmniboxResolution::Navigate("http://localhost:3000/".to_string())
    );
    assert_eq!(
        resolve_omnibox_input("http://router.local/status", SearchEngineKind::Google, None, true),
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
