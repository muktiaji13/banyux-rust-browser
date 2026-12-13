// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use gtk4::gio;
use gtk4::prelude::*;
use rustbrowser_core::config::{AppPaths, BrowserConfig, ThemePreference};
use rustbrowser_ui::profile_session::ProfileSession;
use rustbrowser_ui::tab::{is_trusted_bridge_uri, BrowserTab, TabCallbacks};
use rustbrowser_ui::theme::{apply_browser_theme, resolved_is_dark};
use rustbrowser_ui::window::{BrowserWindow, WindowLaunchOptions};
use std::cell::RefCell;
use std::rc::Rc;
use webkit6::prelude::*;

fn drain_main_context(ms: u64) {
    let ctx = gtk4::glib::MainContext::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    while std::time::Instant::now() < deadline {
        if !ctx.iteration(false) {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}

fn run_test(name: &str, f: fn()) {
    print!("test {name} ... ");
    f();
    println!("ok");
}

fn main() {
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        unsafe {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }
    if std::env::var_os("GSK_RENDERER").is_none() {
        unsafe {
            std::env::set_var("GSK_RENDERER", "cairo");
        }
    }
    gtk4::init().expect("GTK4 requires a display (run tests under xvfb-run)");

    run_test(
        "profile_session_isolates_private_from_persistent_storage",
        profile_session_isolates_private_from_persistent_storage,
    );
    run_test(
        "browser_tab_loads_newtab_favicon_and_rejects_untrusted_bridge",
        browser_tab_loads_newtab_favicon_and_rejects_untrusted_bridge,
    );
    run_test(
        "browser_window_manages_live_tabs_omnibox_icons_and_shutdown",
        browser_window_manages_live_tabs_omnibox_icons_and_shutdown,
    );
    drain_main_context(150);
    println!("test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out");
}

fn profile_session_isolates_private_from_persistent_storage() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let paths = AppPaths::from_test_root(tmp.path());
    let cfg = BrowserConfig::default();

    let persistent = ProfileSession::open_persistent(&paths, "work", &cfg).expect("persistent");
    assert_eq!(persistent.profile_name(), "work");
    assert!(!persistent.is_private());
    assert!(!persistent.network_session().is_ephemeral());
    assert!(persistent.network_session().cookie_manager().is_some());

    persistent
        .store()
        .add_bookmark("https://rust-lang.org/", "Rust")
        .expect("bookmark");
    persistent
        .store()
        .record_visit("https://rust-lang.org/", "Rust")
        .expect("visit");
    assert_eq!(persistent.store().list_bookmarks().expect("bms").len(), 1);

    let private = ProfileSession::open_private(&paths, &cfg).expect("private");
    assert!(private.is_private());
    assert!(private.network_session().is_ephemeral());
    assert!(private
        .store()
        .list_bookmarks()
        .expect("priv bms")
        .is_empty());
    assert!(private
        .store()
        .list_history(10)
        .expect("priv hist")
        .is_empty());

    assert!(paths.profile_dir("work").exists());
    assert!(!paths.profile_dir("private").exists());

    drain_main_context(250);
    assert!(
        private.has_active_adblock_filter(),
        "Private session must actively compile & attach adblock shield"
    );

    let shared: Rc<RefCell<ProfileSession>> = Rc::new(RefCell::new(persistent));
    assert!(shared.borrow().active_downloads().is_empty());
}

fn browser_tab_loads_newtab_favicon_and_rejects_untrusted_bridge() {
    assert!(is_trusted_bridge_uri(Some("banyux://newtab/")));
    assert!(is_trusted_bridge_uri(Some("banyux://settings/")));
    assert!(is_trusted_bridge_uri(Some("banyux://warning/")));
    assert!(!is_trusted_bridge_uri(Some("banyux://evil-unknown/")));
    assert!(!is_trusted_bridge_uri(Some("https://evil.example/")));
    assert!(!is_trusted_bridge_uri(Some("http://localhost:8080/")));
    assert!(!is_trusted_bridge_uri(Some("about:blank")));
    assert!(!is_trusted_bridge_uri(None));

    let tmp = tempfile::tempdir().expect("tempdir");
    let paths = AppPaths::from_test_root(tmp.path());
    let cfg = BrowserConfig::default();
    let session = Rc::new(RefCell::new(
        ProfileSession::open_persistent(&paths, "default", &cfg).expect("session"),
    ));
    let config_rc = Rc::new(RefCell::new(cfg.clone()));

    let meta_updates = Rc::new(RefCell::new(0usize));
    let meta_updates_clone = meta_updates.clone();
    let opened_tabs = Rc::new(RefCell::new(Vec::<String>::new()));
    let opened_clone = opened_tabs.clone();
    let bridge_actions = Rc::new(RefCell::new(Vec::<String>::new()));
    let bridge_clone = bridge_actions.clone();

    let tab = BrowserTab::new(
        1,
        &session,
        &config_rc,
        &paths,
        "banyux://newtab/",
        TabCallbacks {
            on_meta_changed: Box::new(move |_| {
                *meta_updates_clone.borrow_mut() += 1;
            }),
            on_open_new_tab: Box::new(move |url| {
                opened_clone.borrow_mut().push(url.to_string());
                None
            }),
            on_internal_action: Box::new(move |_tab_id, payload| {
                bridge_clone.borrow_mut().push(payload.to_string());
            }),
            on_permission_prompt: Box::new(|_, _, req| req.deny()),
        },
    );

    let ctx = gtk4::glib::MainContext::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(5000);
    while std::time::Instant::now() < deadline {
        if !ctx.iteration(false) {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if tab.title() == "New Tab" && tab.uri() == "banyux://newtab/" && !tab.is_loading() {
            break;
        }
    }

    assert_eq!(tab.uri(), "banyux://newtab/");
    assert_eq!(tab.title(), "New Tab");
    assert!(
        !tab.is_loading(),
        "internal page must finish loading without looping"
    );

    // Dark mode enforcement: GTK color-scheme + WebView dark slate backing color
    apply_browser_theme(ThemePreference::Dark);
    assert!(resolved_is_dark(ThemePreference::Dark));
    let gtk_settings = gtk4::Settings::default().expect("gtk settings");
    if gtk_settings
        .find_property("gtk-interface-color-scheme")
        .is_some()
    {
        let val = gtk_settings.property_value("gtk-interface-color-scheme");
        assert_ne!(format!("{val:?}"), "unsupported");
    } else {
        assert!(
            gtk_settings.is_gtk_application_prefer_dark_theme(),
            "ThemePreference::Dark must enable dark theme on GTK < 4.20"
        );
    }
    let bg = tab.webview().background_color();
    assert!(
        bg.red() < 0.15 && bg.green() < 0.15 && bg.blue() < 0.25,
        "expected dark slate WebView background color, got {bg:?}"
    );

    assert!(!tab.can_go_back());
    assert!(!tab.is_muted());
    tab.toggle_mute();
    assert!(tab.is_muted());
    tab.zoom_in();
    assert!(tab.zoom_level() > 1.0);
    tab.zoom_reset();
    assert!((tab.zoom_level() - 1.0).abs() < 0.01);
    assert!(*meta_updates.borrow() >= 1);
    assert!(tab.favicon_paintable().is_some());

    // End-to-end JS bridge test: trusted banyux:// page postMessage delivers action
    let js_done = Rc::new(RefCell::new(false));
    let js_done_cb = js_done.clone();
    tab.webview().evaluate_javascript(
        "window.webkit.messageHandlers.banyuxBridge.postMessage({action:'navigate',input:'https://example.org/'}); 'ok'",
        None,
        None,
        gio::Cancellable::NONE,
        move |res| {
            if let Err(e) = res {
                eprintln!("evaluate_javascript error: {e}");
            }
            *js_done_cb.borrow_mut() = true;
        },
    );
    let bridge_deadline = std::time::Instant::now() + std::time::Duration::from_millis(2500);
    while std::time::Instant::now() < bridge_deadline {
        if !ctx.iteration(false) {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if *js_done.borrow()
            && bridge_actions
                .borrow()
                .iter()
                .any(|s| s.contains("navigate"))
        {
            break;
        }
    }
    assert!(
        bridge_actions
            .borrow()
            .iter()
            .any(|s| s.contains("navigate")),
        "expected trusted banyux:// bridge call to be delivered (got {:?})",
        *bridge_actions.borrow()
    );
    let prev_count = bridge_actions.borrow().len();

    // Untrusted origin (https) postMessage must be rejected
    tab.webview().load_html(
        "<html><body>untrusted</body></html>",
        Some("https://evil.example/"),
    );
    let deadline_untrusted = std::time::Instant::now() + std::time::Duration::from_millis(5000);
    while std::time::Instant::now() < deadline_untrusted {
        if !ctx.iteration(false) {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if tab.uri().starts_with("https://evil.example/") && !tab.is_loading() {
            break;
        }
    }
    let untrusted_done = Rc::new(RefCell::new(false));
    let untrusted_done_cb = untrusted_done.clone();
    tab.webview().evaluate_javascript(
        "window.webkit.messageHandlers.banyuxBridge.postMessage({action:'save_settings'});",
        None,
        None,
        gio::Cancellable::NONE,
        move |_| {
            *untrusted_done_cb.borrow_mut() = true;
        },
    );
    let untrusted_js_deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
    while std::time::Instant::now() < untrusted_js_deadline {
        if !ctx.iteration(false) {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if *untrusted_done.borrow() {
            break;
        }
    }
    drain_main_context(150);
    assert_eq!(
        bridge_actions.borrow().len(),
        prev_count,
        "untrusted origin must never trigger banyuxBridge"
    );

    // HTTPS-First tracking: loading unreachable public HTTP URL must show HttpOnlyFallback warning
    tab.load_uri("http://127.0.0.1:1/local");
    drain_main_context(100);
    assert!(
        !tab.is_pending_https_upgrade("127.0.0.1"),
        "localhost/127.0.0.1 must stay exempt from HTTPS-First"
    );
    tab.load_uri("http://nonexistent.invalid/");
    assert!(
        tab.is_pending_https_upgrade("nonexistent.invalid"),
        "public HTTP load via load_uri must register pending HTTPS upgrade"
    );
    tab.webview().stop_loading();
    drain_main_context(250);
    drop(tab);
    drop(session);
    drain_main_context(150);
}

fn browser_window_manages_live_tabs_omnibox_icons_and_shutdown() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let paths = AppPaths::from_test_root(tmp.path());

    let app = gtk4::Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gio::Cancellable::NONE).expect("register app");

    let spawned = Rc::new(RefCell::new(Vec::<WindowLaunchOptions>::new()));
    let spawned_cb = spawned.clone();

    let bw = BrowserWindow::build(
        &app,
        paths,
        WindowLaunchOptions {
            initial_urls: vec!["banyux://newtab/".to_string()],
            profile_name: Some("default".to_string()),
            is_private: false,
            maximize: false,
        },
        Rc::new(move |opts| {
            spawned_cb.borrow_mut().push(opts);
        }),
    )
    .expect("build BrowserWindow");

    assert_eq!(bw.tab_count(), 1);
    assert_eq!(bw.profile_name(), "default");
    assert!(!bw.is_private());

    assert!(bw.hamburger_all_rows_have_icons());

    bw.open_tab_uri("banyux://bookmarks/");
    assert_eq!(bw.tab_count(), 2);
    assert_eq!(bw.active_tab_index(), 1);
    drain_main_context(350);

    let webview_ptr_0 = bw.tab_widget_id(0).expect("tab 0 widget");
    bw.switch_tab(0);
    assert_eq!(bw.active_tab_index(), 0);
    assert_eq!(
        bw.tab_widget_id(0).expect("tab 0 kept alive"),
        webview_ptr_0
    );

    bw.submit_omnibox("banyux://history/");
    drain_main_context(300);
    assert_eq!(bw.active_uri(), "banyux://history/");

    bw.close_tab_index(1);
    assert_eq!(bw.tab_count(), 1);
    bw.reopen_closed_tab();
    assert_eq!(bw.tab_count(), 2);

    bw.gtk_window().close();
    drain_main_context(250);
}
