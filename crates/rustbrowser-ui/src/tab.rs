// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use crate::icons::banyux_brand_texture_16;
use crate::profile_session::ProfileSession;
use crate::theme::resolved_is_dark;
use gtk4::gdk;
use gtk4::gio;
use gtk4::prelude::*;
use rustbrowser_core::config::{AppPaths, BrowserConfig, ThemePreference};
use rustbrowser_core::omnibox::{
    extract_host_from_url, is_local_or_private_host, is_safe_external_uri, HttpsUpgradeTracker,
};
use rustbrowser_core::pages::{
    render_internal_page, render_warning_page, InternalPageData, WarningPageKind,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use webkit6::prelude::*;

/// Returns true strictly for BANYUX-owned internal routes so untrusted websites,
/// iframes, or unknown sub-routes cannot invoke privileged `banyuxBridge` handlers.
pub fn is_trusted_bridge_uri(uri: Option<&str>) -> bool {
    let Some(raw) = uri else {
        return false;
    };
    let Some(rest) = raw.strip_prefix("banyux://") else {
        return false;
    };
    let route = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        route.as_str(),
        "" | "newtab" | "bookmarks" | "history" | "downloads" | "settings" | "about" | "warning"
    )
}

pub type MetaChangedCallback = Box<dyn Fn(u64)>;
pub type OpenNewTabCallback = Box<dyn Fn(&str) -> Option<gtk4::Widget>>;
pub type InternalActionCallback = Box<dyn Fn(u64, &serde_json::Value)>;
pub type PermissionPromptCallback = Box<dyn Fn(&str, &str, webkit6::PermissionRequest)>;

/// Callback hooks emitted by a `BrowserTab` back to its owning `BrowserWindow`.
pub struct TabCallbacks {
    pub on_meta_changed: MetaChangedCallback,
    pub on_open_new_tab: OpenNewTabCallback,
    pub on_internal_action: InternalActionCallback,
    pub on_permission_prompt: PermissionPromptCallback,
}

/// Live WebKit browser tab holding an isolated `UserContentManager` and HTTPS-First tracker.
pub struct BrowserTab {
    tab_id: u64,
    webview: webkit6::WebView,
    #[allow(dead_code)]
    ucm: webkit6::UserContentManager,
    session: Rc<RefCell<ProfileSession>>,
    config: Rc<RefCell<BrowserConfig>>,
    paths: AppPaths,
    tracker: Rc<RefCell<HttpsUpgradeTracker>>,
    callbacks: Rc<TabCallbacks>,
    fallback_favicon: Option<gdk::Texture>,
    loading_internal_html: Cell<bool>,
}

impl BrowserTab {
    pub fn new(
        tab_id: u64,
        session: &Rc<RefCell<ProfileSession>>,
        config: &Rc<RefCell<BrowserConfig>>,
        paths: &AppPaths,
        initial_uri: &str,
        callbacks: TabCallbacks,
    ) -> Rc<Self> {
        let sess_ref = session.borrow();
        let ucm = sess_ref.create_tab_content_manager();
        let settings = webkit6::Settings::builder()
            .enable_developer_extras(true)
            .enable_smooth_scrolling(true)
            .enable_back_forward_navigation_gestures(true)
            .build();

        let webview = webkit6::WebView::builder()
            .network_session(sess_ref.network_session())
            .user_content_manager(&ucm)
            .settings(&settings)
            .hexpand(true)
            .vexpand(true)
            .build();
        drop(sess_ref);

        let callbacks = Rc::new(callbacks);
        let tracker = Rc::new(RefCell::new(HttpsUpgradeTracker::default()));

        let tab = Rc::new(Self {
            tab_id,
            webview,
            ucm,
            session: session.clone(),
            config: config.clone(),
            paths: paths.clone(),
            tracker,
            callbacks,
            fallback_favicon: banyux_brand_texture_16(),
            loading_internal_html: Cell::new(false),
        });

        tab.apply_theme_to_webview(config.borrow().theme);
        tab.bind_bridge();
        tab.bind_webview_signals();
        tab.load_uri(initial_uri);
        tab
    }

    /// Sets the WebView backing color so loading/empty pages follow Dark or Light mode with zero white flash.
    pub fn apply_theme_to_webview(&self, pref: ThemePreference) {
        let rgba = if resolved_is_dark(pref) {
            gdk::RGBA::new(11.0 / 255.0, 18.0 / 255.0, 32.0 / 255.0, 1.0)
        } else {
            gdk::RGBA::new(1.0, 1.0, 1.0, 1.0)
        };
        self.webview.set_background_color(&rgba);
    }

    fn bind_bridge(self: &Rc<Self>) {
        self.ucm
            .register_script_message_handler("banyuxBridge", None);

        let weak_tab = Rc::downgrade(self);
        self.ucm
            .connect_script_message_received(Some("banyuxBridge"), move |_, value| {
                let Some(tab) = weak_tab.upgrade() else {
                    return;
                };
                let current_uri = tab.webview.uri();
                if !is_trusted_bridge_uri(current_uri.as_deref()) {
                    return;
                }
                let Some(json_str) = value.to_json(0) else {
                    return;
                };
                let Ok(payload) = serde_json::from_str::<serde_json::Value>(&json_str) else {
                    return;
                };
                let action = payload
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();

                match action {
                    "go_back" => {
                        if tab.webview.can_go_back() {
                            tab.webview.go_back();
                        } else {
                            tab.load_uri("banyux://newtab/");
                        }
                    }
                    "allow_http_once" => {
                        if let Some(url) = payload.get("url").and_then(|v| v.as_str()) {
                            if url.starts_with("http://") {
                                if let Some(host) = extract_host_from_url(url) {
                                    tab.tracker
                                        .borrow_mut()
                                        .grant_http_fallback(tab.tab_id, host);
                                }
                                tab.webview.load_uri(url);
                            }
                        }
                    }
                    "allow_tls_session" => {
                        if let Some(url) = payload.get("url").and_then(|v| v.as_str()) {
                            if url.starts_with("https://") {
                                if let Some(host) = extract_host_from_url(url) {
                                    if tab.session.borrow().allow_cached_tls_cert_for_host(host) {
                                        tab.tracker
                                            .borrow_mut()
                                            .grant_tls_exception(host, "User session bypass");
                                    }
                                }
                                tab.webview.load_uri(url);
                            }
                        }
                    }
                    _ => {
                        (tab.callbacks.on_internal_action)(tab.tab_id, &payload);
                    }
                }
            });
    }

    fn bind_webview_signals(self: &Rc<Self>) {
        // Policy enforcement: internal URLs, HTTPS-First upgrade, popup tabs, external URI guard
        let weak_tab = Rc::downgrade(self);
        self.webview
            .connect_decide_policy(move |wv, decision, decision_type| {
                let Some(tab) = weak_tab.upgrade() else {
                    return false;
                };
                if !matches!(
                    decision_type,
                    webkit6::PolicyDecisionType::NavigationAction
                        | webkit6::PolicyDecisionType::NewWindowAction
                ) {
                    return false;
                }
                let Some(nav) = decision.downcast_ref::<webkit6::NavigationPolicyDecision>() else {
                    return false;
                };
                let Some(uri) = nav
                    .navigation_action()
                    .and_then(|a| a.request())
                    .and_then(|r| r.uri())
                else {
                    return false;
                };
                let uri_str = uri.as_str();

                if uri_str.starts_with("banyux://") {
                    if tab.loading_internal_html.replace(false) {
                        // Allow the in-flight load_html() commit for this internal page.
                        return false;
                    }
                    decision.ignore();
                    if decision_type == webkit6::PolicyDecisionType::NewWindowAction {
                        (tab.callbacks.on_open_new_tab)(uri_str);
                    } else {
                        tab.load_internal_page(uri_str);
                    }
                    return true;
                }

                let is_builtin = uri_str.starts_with("https://")
                    || uri_str.starts_with("http://")
                    || uri_str.starts_with("about:")
                    || uri_str.starts_with("data:")
                    || uri_str.starts_with("blob:")
                    || uri_str.starts_with("file://");
                if !is_builtin {
                    decision.ignore();
                    if is_safe_external_uri(uri_str).is_ok() {
                        let launcher = gtk4::UriLauncher::new(uri_str);
                        launcher.launch(None::<&gtk4::Window>, gio::Cancellable::NONE, |_| {});
                    }
                    return true;
                }

                if uri_str.starts_with("http://") {
                    if decision_type == webkit6::PolicyDecisionType::NewWindowAction {
                        // Do not mark the source tab as pending an upgrade for a target opened in a new tab;
                        // BrowserTab::load_uri on the new tab registers its own tab_id cleanly.
                        decision.ignore();
                        (tab.callbacks.on_open_new_tab)(uri_str);
                        return true;
                    }
                    if let Some(upgraded) = tab.upgrade_http_if_needed(uri_str) {
                        decision.ignore();
                        wv.load_uri(&upgraded);
                        return true;
                    }
                }

                if decision_type == webkit6::PolicyDecisionType::NewWindowAction {
                    decision.ignore();
                    (tab.callbacks.on_open_new_tab)(uri_str);
                    return true;
                }
                false
            });

        // Window.open / target="_blank" popup handling inside same window tab strip
        let weak_tab = Rc::downgrade(self);
        self.webview.connect_create(move |_, nav_action| {
            let tab = weak_tab.upgrade()?;
            let url = nav_action
                .request()
                .and_then(|r| r.uri())
                .map(|s| s.to_string())
                .unwrap_or_else(|| "banyux://newtab/".to_string());
            if url.starts_with("banyux://") && !tab.uri().starts_with("banyux://") {
                return None;
            }
            (tab.callbacks.on_open_new_tab)(&url)
        });

        // History recording + HTTPS upgrade completion clear
        let weak_tab = Rc::downgrade(self);
        self.webview.connect_load_changed(move |wv, event| {
            let Some(tab) = weak_tab.upgrade() else {
                return;
            };
            if event == webkit6::LoadEvent::Finished {
                let uri = wv.uri().map(|s| s.to_string()).unwrap_or_default();
                if uri.starts_with("https://") {
                    tab.tracker.borrow_mut().clear_pending_tab(tab.tab_id);
                }
                if uri.starts_with("http://") || uri.starts_with("https://") {
                    let sess = tab.session.borrow();
                    if !sess.is_private() {
                        let title = wv
                            .title()
                            .map(|s| s.to_string())
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| uri.clone());
                        let _ = sess.store().record_visit(&uri, &title);
                    }
                }
            }
            (tab.callbacks.on_meta_changed)(tab.tab_id);
        });

        // Failed HTTPS-First upgrades render a local fallback interstitial instead of broken loops
        let weak_tab = Rc::downgrade(self);
        self.webview
            .connect_load_failed(move |wv, _event, failing_uri, error| {
                let Some(tab) = weak_tab.upgrade() else {
                    return false;
                };
                if let Some(rest) = failing_uri.strip_prefix("https://") {
                    if let Some(host) = extract_host_from_url(failing_uri) {
                        if tab.tracker.borrow().is_pending_upgrade(tab.tab_id, host) {
                            tab.tracker.borrow_mut().clear_pending_tab(tab.tab_id);
                            let http_target = format!("http://{rest}");
                            let html = render_warning_page(
                                WarningPageKind::HttpOnlyFallback,
                                &http_target,
                                error.message(),
                            );
                            tab.loading_internal_html.set(true);
                            wv.load_html(&html, Some("banyux://warning/"));
                            return true;
                        }
                    }
                }
                tab.tracker.borrow_mut().clear_pending_tab(tab.tab_id);
                false
            });

        // Reject untrusted TLS certificates by default, allowing explicit session host bypass
        let weak_tab = Rc::downgrade(self);
        self.webview
            .connect_load_failed_with_tls_errors(move |wv, failing_uri, cert, flags| {
                let Some(tab) = weak_tab.upgrade() else {
                    return false;
                };
                tab.tracker.borrow_mut().clear_pending_tab(tab.tab_id);
                if let Some(host) = extract_host_from_url(failing_uri) {
                    tab.session
                        .borrow()
                        .cache_untrusted_tls_cert(host, cert.clone());
                }
                let html = render_warning_page(
                    WarningPageKind::UntrustedCertificate,
                    failing_uri,
                    &format!("Certificate validation flags: {flags:?}"),
                );
                tab.loading_internal_html.set(true);
                wv.load_html(&html, Some("banyux://warning/"));
                true
            });

        // Explicit user prompt for site permission requests
        let weak_tab = Rc::downgrade(self);
        self.webview.connect_permission_request(move |wv, request| {
            let Some(tab) = weak_tab.upgrade() else {
                request.deny();
                return true;
            };
            let uri = wv.uri().map(|s| s.to_string()).unwrap_or_default();
            let origin = extract_host_from_url(&uri).unwrap_or("unknown origin");
            let perm_name = if request.is::<webkit6::GeolocationPermissionRequest>() {
                "location access"
            } else if request.is::<webkit6::UserMediaPermissionRequest>() {
                "camera / microphone access"
            } else if request.is::<webkit6::NotificationPermissionRequest>() {
                "desktop notifications"
            } else if request.is::<webkit6::ClipboardPermissionRequest>() {
                "clipboard read access"
            } else {
                "device permission"
            };

            (tab.callbacks.on_permission_prompt)(origin, perm_name, request.clone());
            true
        });

        macro_rules! notify_meta {
            ($connect:ident) => {{
                let weak_tab = Rc::downgrade(self);
                self.webview.$connect(move |_| {
                    if let Some(tab) = weak_tab.upgrade() {
                        (tab.callbacks.on_meta_changed)(tab.tab_id);
                    }
                });
            }};
        }
        notify_meta!(connect_title_notify);
        notify_meta!(connect_uri_notify);
        notify_meta!(connect_favicon_notify);
        notify_meta!(connect_estimated_load_progress_notify);
        notify_meta!(connect_is_loading_notify);
        notify_meta!(connect_is_muted_notify);
    }

    pub fn tab_id(&self) -> u64 {
        self.tab_id
    }

    pub fn widget(&self) -> &gtk4::Widget {
        self.webview.upcast_ref()
    }

    pub fn webview(&self) -> &webkit6::WebView {
        &self.webview
    }

    fn upgrade_http_if_needed(&self, uri: &str) -> Option<String> {
        let rest = uri.strip_prefix("http://")?;
        if !self.config.borrow().https_first {
            return None;
        }
        let host = extract_host_from_url(uri)?;
        if is_local_or_private_host(host) || self.tracker.borrow().is_http_exempt(self.tab_id, host)
        {
            return None;
        }
        self.tracker.borrow_mut().mark_upgraded(self.tab_id, host);
        Some(format!("https://{rest}"))
    }

    pub fn is_pending_https_upgrade(&self, host: &str) -> bool {
        self.tracker.borrow().is_pending_upgrade(self.tab_id, host)
    }

    pub fn load_uri(&self, uri: &str) {
        if uri.starts_with("banyux://") {
            self.load_internal_page(uri);
        } else if let Some(upgraded) = self.upgrade_http_if_needed(uri) {
            self.webview.load_uri(&upgraded);
        } else {
            self.webview.load_uri(uri);
        }
    }

    pub fn load_internal_page(&self, uri: &str) {
        let sess = self.session.borrow();
        let store = sess.store();
        let snapshot = InternalPageData {
            config: self.config.borrow().clone(),
            profile_name: sess.profile_name().to_string(),
            profiles: self.paths.list_profiles(),
            is_private: sess.is_private(),
            bookmarks: store.list_bookmarks().unwrap_or_default(),
            history: store.list_history(200).unwrap_or_default(),
            downloads: store.list_downloads(100).unwrap_or_default(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        };
        drop(sess);
        let (html, _title) = render_internal_page(uri, &snapshot);
        let canonical =
            if uri.contains("://") && uri.split("://").nth(1).is_some_and(|r| !r.is_empty()) {
                uri.to_string()
            } else {
                "banyux://newtab/".to_string()
            };
        self.loading_internal_html.set(true);
        self.webview.load_html(&html, Some(&canonical));
    }

    pub fn go_back(&self) {
        if self.webview.can_go_back() {
            self.webview.go_back();
        }
    }

    pub fn go_forward(&self) {
        if self.webview.can_go_forward() {
            self.webview.go_forward();
        }
    }

    pub fn reload_or_stop(&self) {
        if self.webview.is_loading() {
            self.webview.stop_loading();
        } else if self.uri().starts_with("banyux://") {
            let current = self.uri();
            self.load_internal_page(&current);
        } else {
            self.webview.reload();
        }
    }

    pub fn can_go_back(&self) -> bool {
        self.webview.can_go_back()
    }

    pub fn can_go_forward(&self) -> bool {
        self.webview.can_go_forward()
    }

    pub fn is_loading(&self) -> bool {
        self.webview.is_loading()
    }

    pub fn progress(&self) -> f64 {
        self.webview.estimated_load_progress()
    }

    pub fn uri(&self) -> String {
        self.webview
            .uri()
            .map(|s| s.to_string())
            .unwrap_or_else(|| "banyux://newtab/".to_string())
    }

    pub fn title(&self) -> String {
        self.webview
            .title()
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "New Tab".to_string())
    }

    pub fn is_https(&self) -> bool {
        let u = self.uri();
        u.starts_with("https://") || u.starts_with("banyux://")
    }

    pub fn is_muted(&self) -> bool {
        self.webview.is_muted()
    }

    pub fn toggle_mute(&self) {
        let muted = self.webview.is_muted();
        self.webview.set_is_muted(!muted);
        (self.callbacks.on_meta_changed)(self.tab_id);
    }

    pub fn zoom_level(&self) -> f64 {
        self.webview.zoom_level()
    }

    pub fn zoom_in(&self) {
        let next = (self.webview.zoom_level() + 0.1).min(3.0);
        self.webview.set_zoom_level(next);
    }

    pub fn zoom_out(&self) {
        let next = (self.webview.zoom_level() - 0.1).max(0.5);
        self.webview.set_zoom_level(next);
    }

    pub fn zoom_reset(&self) {
        self.webview.set_zoom_level(1.0);
    }

    /// Returns the page's real favicon if loaded, otherwise the crisp BANYUX 16x16 brand texture.
    pub fn favicon_paintable(&self) -> Option<gdk::Paintable> {
        let current = self.uri();
        if !current.starts_with("banyux://") {
            if let Some(fav) = self.webview.favicon() {
                return Some(fav.upcast());
            }
        }
        self.fallback_favicon.clone().map(|t| t.upcast())
    }

    pub fn find_next(&self, query: &str) {
        if let Some(fc) = self.webview.find_controller() {
            let flags =
                (webkit6::FindOptions::CASE_INSENSITIVE | webkit6::FindOptions::WRAP_AROUND).bits();
            fc.search(query, flags, 500);
            fc.search_next();
        }
    }

    pub fn find_prev(&self, query: &str) {
        if let Some(fc) = self.webview.find_controller() {
            let flags = (webkit6::FindOptions::CASE_INSENSITIVE
                | webkit6::FindOptions::WRAP_AROUND
                | webkit6::FindOptions::BACKWARDS)
                .bits();
            fc.search(query, flags, 500);
            fc.search_previous();
        }
    }

    pub fn clear_find(&self) {
        if let Some(fc) = self.webview.find_controller() {
            fc.search_finish();
        }
    }

    pub fn open_devtools(&self) {
        if let Some(inspector) = self.webview.inspector() {
            inspector.show();
        }
    }
}
