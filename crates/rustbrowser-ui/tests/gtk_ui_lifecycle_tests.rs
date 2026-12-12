// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use rustbrowser_core::config::{AppPaths, BrowserConfig};
use rustbrowser_ui::profile_session::ProfileSession;
use std::cell::RefCell;
use std::rc::Rc;

fn ensure_gtk_for_test() -> bool {
    if gtk4::is_initialized() {
        return true;
    }
    gtk4::init().is_ok()
}

#[test]
fn profile_session_isolates_private_from_persistent_storage() {
    if !ensure_gtk_for_test() {
        panic!("GTK4 requires a display (run tests under xvfb-run)");
    }

    let tmp = tempfile::tempdir().expect("tempdir");
    let paths = AppPaths::from_test_root(tmp.path());
    let cfg = BrowserConfig::default();

    let persistent = ProfileSession::open_persistent(&paths, "work", &cfg).expect("persistent");
    assert_eq!(persistent.profile_name(), "work");
    assert!(!persistent.is_private());
    assert!(!persistent.network_session().is_ephemeral());
    assert!(persistent.network_session().cookie_manager().is_some());

    // Record visit & bookmark in persistent work profile
    persistent
        .store()
        .add_bookmark("https://rust-lang.org/", "Rust")
        .expect("bookmark");
    persistent
        .store()
        .record_visit("https://rust-lang.org/", "Rust")
        .expect("visit");
    assert_eq!(persistent.store().list_bookmarks().expect("bms").len(), 1);

    // Private session must be ephemeral and completely isolated from persistent store
    let private = ProfileSession::open_private(&paths, &cfg).expect("private");
    assert!(private.is_private());
    assert!(private.network_session().is_ephemeral());
    assert!(private.store().list_bookmarks().expect("priv bms").is_empty());
    assert!(private.store().list_history(10).expect("priv hist").is_empty());

    // Ensure profile directory exists on disk for persistent work, NOT for private
    assert!(paths.profile_dir("work").exists());
    assert!(!paths.profile_dir("private").exists());

    // Drain pending glib MainContext events so async UserContentFilterStore::save completes cleanly
    let ctx = gtk4::glib::MainContext::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(250);
    while std::time::Instant::now() < deadline {
        if !ctx.iteration(false) {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    // Verify RefCell/Rc ergonomic helpers compile and reflect downloads list
    let shared: Rc<RefCell<ProfileSession>> = Rc::new(RefCell::new(persistent));
    assert!(shared.borrow().active_downloads().is_empty());
}
