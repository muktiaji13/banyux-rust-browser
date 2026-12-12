// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use rustbrowser_core::adblock::content_blocker_rules_json;
use rustbrowser_core::config::{sanitize_profile_name, AppPaths, BrowserConfig};
use rustbrowser_core::download_safety::resolve_safe_download_path;
use rustbrowser_core::storage::ProfileStore;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

/// In-memory live progress entry for active and recent downloads inside a session.
#[derive(Debug, Clone)]
pub struct ActiveDownload {
    pub id: i64,
    pub url: String,
    pub filename: String,
    pub dest_path: String,
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
    pub is_executable: bool,
    pub status: String,
    pub error: Option<String>,
}

type DownloadNoticeCallback = Rc<RefCell<Option<Box<dyn Fn(&str)>>>>;

/// Owns isolated storage, WebKit NetworkSession, adblock rules, and downloads for one profile.
pub struct ProfileSession {
    profile_name: String,
    is_private: bool,
    downloads_dir: PathBuf,
    network_session: webkit6::NetworkSession,
    user_content_manager: webkit6::UserContentManager,
    filter_store: Option<webkit6::UserContentFilterStore>,
    _ephemeral_filter_dir: Option<tempfile::TempDir>,
    active_filter: Rc<RefCell<Option<webkit6::UserContentFilter>>>,
    tab_ucms: Rc<RefCell<Vec<glib::WeakRef<webkit6::UserContentManager>>>>,
    adblock_enabled: Rc<RefCell<bool>>,
    filter_cancellable: RefCell<Option<gio::Cancellable>>,
    store: Rc<ProfileStore>,
    active_downloads: Rc<RefCell<Vec<ActiveDownload>>>,
    pending_tls_certs: Rc<RefCell<HashMap<String, gio::TlsCertificate>>>,
    on_download_notice: DownloadNoticeCallback,
}

impl ProfileSession {
    /// Opens a persistent profile session backed by isolated profile directories and SQLite DB.
    pub fn open_persistent(
        paths: &AppPaths,
        profile: &str,
        cfg: &BrowserConfig,
    ) -> Result<Self, String> {
        let valid_name = sanitize_profile_name(profile)
            .ok_or_else(|| format!("invalid profile name: '{profile}'"))?;
        let prof_dir = paths.profile_dir(&valid_name);
        let cache_dir = paths.profile_cache_dir(&valid_name);
        fs::create_dir_all(&prof_dir).map_err(|e| format!("create profile dir: {e}"))?;
        fs::create_dir_all(&cache_dir).map_err(|e| format!("create cache dir: {e}"))?;

        let webkit_data = prof_dir.join("webkit-data");
        let webkit_cache = cache_dir.join("webkit-cache");
        let filter_dir = cache_dir.join("content-filters");
        fs::create_dir_all(&webkit_data).map_err(|e| format!("create webkit data dir: {e}"))?;
        fs::create_dir_all(&webkit_cache).map_err(|e| format!("create webkit cache dir: {e}"))?;
        fs::create_dir_all(&filter_dir).map_err(|e| format!("create filter dir: {e}"))?;

        let store = ProfileStore::open(&prof_dir.join("profile.db"))
            .map_err(|e| format!("open profile db: {e}"))?;
        let network_session = webkit6::NetworkSession::new(
            Some(&webkit_data.to_string_lossy()),
            Some(&webkit_cache.to_string_lossy()),
        );
        network_session.set_tls_errors_policy(webkit6::TLSErrorsPolicy::Fail);

        let filter_store =
            webkit6::UserContentFilterStore::new(&filter_dir.to_string_lossy());
        let dl_dir = cfg
            .download_dir
            .clone()
            .unwrap_or_else(|| paths.default_downloads_dir.clone());
        Self::finish_init(
            valid_name,
            false,
            dl_dir,
            network_session,
            (Some(filter_store), None),
            Rc::new(store),
            cfg,
        )
    }

    /// Opens an ephemeral Private Browsing session with zero persistent disk writes.
    pub fn open_private(paths: &AppPaths, cfg: &BrowserConfig) -> Result<Self, String> {
        let store =
            ProfileStore::open_in_memory().map_err(|e| format!("open private memory db: {e}"))?;
        let network_session = webkit6::NetworkSession::new_ephemeral();
        network_session.set_tls_errors_policy(webkit6::TLSErrorsPolicy::Fail);

        // Compile content filters inside a private temporary directory removed on Drop
        // so Private mode keeps Ad & Tracker Shield active with zero persistent disk writes.
        let ephemeral_dir = tempfile::Builder::new()
            .prefix("banyux-priv-filters-")
            .tempdir()
            .ok();
        let filter_store = ephemeral_dir
            .as_ref()
            .map(|d| webkit6::UserContentFilterStore::new(&d.path().to_string_lossy()));

        let dl_dir = cfg
            .download_dir
            .clone()
            .unwrap_or_else(|| paths.default_downloads_dir.clone());
        Self::finish_init(
            "private".to_string(),
            true,
            dl_dir,
            network_session,
            (filter_store, ephemeral_dir),
            Rc::new(store),
            cfg,
        )
    }

    fn finish_init(
        profile_name: String,
        is_private: bool,
        downloads_dir: PathBuf,
        network_session: webkit6::NetworkSession,
        filter_setup: (Option<webkit6::UserContentFilterStore>, Option<tempfile::TempDir>),
        store: Rc<ProfileStore>,
        cfg: &BrowserConfig,
    ) -> Result<Self, String> {
        let (filter_store, ephemeral_filter_dir) = filter_setup;
        let user_content_manager = webkit6::UserContentManager::new();
        let active_downloads: Rc<RefCell<Vec<ActiveDownload>>> = Rc::new(RefCell::new(Vec::new()));
        let on_download_notice: DownloadNoticeCallback =
            Rc::new(RefCell::new(None));

        let session = Self {
            profile_name,
            is_private,
            downloads_dir,
            network_session,
            user_content_manager,
            filter_store,
            _ephemeral_filter_dir: ephemeral_filter_dir,
            active_filter: Rc::new(RefCell::new(None)),
            tab_ucms: Rc::new(RefCell::new(Vec::new())),
            adblock_enabled: Rc::new(RefCell::new(cfg.adblock_enabled)),
            filter_cancellable: RefCell::new(None),
            store,
            active_downloads,
            pending_tls_certs: Rc::new(RefCell::new(HashMap::new())),
            on_download_notice,
        };

        session.bind_download_handler();
        session.set_adblock_enabled(cfg.adblock_enabled);
        Ok(session)
    }

    fn bind_download_handler(&self) {
        let dl_dir = self.downloads_dir.clone();
        let store = self.store.clone();
        let active_downloads = self.active_downloads.clone();
        let notice_cb = self.on_download_notice.clone();

        self.network_session
            .connect_download_started(move |_, download| {
                let dl_dir = dl_dir.clone();
                let store = store.clone();
                let active_downloads = active_downloads.clone();
                let notice_cb = notice_cb.clone();
                let dl_id_slot: Rc<RefCell<Option<i64>>> = Rc::new(RefCell::new(None));

                let dl_id_decide = dl_id_slot.clone();
                let active_decide = active_downloads.clone();
                let store_decide = store.clone();
                let notice_decide = notice_cb.clone();
                download.connect_decide_destination(move |dl, suggested_filename| {
                    if let Err(err) = fs::create_dir_all(&dl_dir) {
                        if let Some(cb) = notice_decide.borrow().as_ref() {
                            cb(&format!("Download failed: {err}"));
                        }
                        dl.cancel();
                        return true;
                    }
                    match resolve_safe_download_path(&dl_dir, suggested_filename) {
                        Ok((dest_path, is_exec)) => {
                            dl.set_allow_overwrite(false);
                            let dest_str = dest_path.to_string_lossy().to_string();
                            dl.set_destination(&dest_str);

                            let url = dl
                                .request()
                                .and_then(|r| r.uri())
                                .map(|s| s.to_string())
                                .unwrap_or_default();
                            let fname = dest_path
                                .file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| suggested_filename.to_string());
                            let total_bytes = dl
                                .response()
                                .map(|r| r.content_length())
                                .filter(|len| *len > 0);

                            let db_id = store_decide
                                .record_download(&url, &dest_str, &fname)
                                .unwrap_or(0);
                            *dl_id_decide.borrow_mut() = Some(db_id);

                            active_decide.borrow_mut().insert(
                                0,
                                ActiveDownload {
                                    id: db_id,
                                    url,
                                    filename: fname.clone(),
                                    dest_path: dest_str,
                                    received_bytes: 0,
                                    total_bytes,
                                    is_executable: is_exec,
                                    status: "downloading".to_string(),
                                    error: None,
                                },
                            );
                            if let Some(cb) = notice_decide.borrow().as_ref() {
                                if is_exec {
                                    cb(&format!(
                                        "Downloading executable file '{fname}' (verify before running)"
                                    ));
                                } else {
                                    cb(&format!("Downloading '{fname}'..."));
                                }
                            }
                            true
                        }
                        Err(err) => {
                            if let Some(cb) = notice_decide.borrow().as_ref() {
                                cb(&format!("Unsafe download blocked: {err}"));
                            }
                            dl.cancel();
                            true
                        }
                    }
                });

                let dl_id_prog = dl_id_slot.clone();
                let active_prog = active_downloads.clone();
                let store_prog = store.clone();
                download.connect_received_data(move |_, chunk| {
                    if let Some(id) = *dl_id_prog.borrow() {
                        let mut list = active_prog.borrow_mut();
                        if let Some(item) = list.iter_mut().find(|d| d.id == id) {
                            item.received_bytes = item.received_bytes.saturating_add(chunk);
                            let total = item.total_bytes.map(|v| v as i64).unwrap_or(-1);
                            let _ = store_prog.update_download_state(
                                id,
                                "downloading",
                                item.received_bytes as i64,
                                total,
                                None,
                            );
                        }
                    }
                });

                let dl_id_done = dl_id_slot.clone();
                let active_done = active_downloads.clone();
                let store_done = store.clone();
                let notice_done = notice_cb.clone();
                download.connect_finished(move |_| {
                    if let Some(id) = *dl_id_done.borrow() {
                        let mut list = active_done.borrow_mut();
                        if let Some(item) = list.iter_mut().find(|d| d.id == id) {
                            if item.status != "failed" {
                                item.status = "completed".to_string();
                                let total = item.total_bytes.map(|v| v as i64).unwrap_or(-1);
                                let _ = store_done.update_download_state(
                                    id,
                                    "completed",
                                    item.received_bytes as i64,
                                    total,
                                    None,
                                );
                                if let Some(cb) = notice_done.borrow().as_ref() {
                                    cb(&format!("Download complete: {}", item.filename));
                                }
                            }
                        }
                    }
                });

                let dl_id_fail = dl_id_slot;
                download.connect_failed(move |_, err| {
                    if let Some(id) = *dl_id_fail.borrow() {
                        let msg = err.message().to_string();
                        let mut list = active_downloads.borrow_mut();
                        if let Some(item) = list.iter_mut().find(|d| d.id == id) {
                            item.status = "failed".to_string();
                            item.error = Some(msg.clone());
                            let total = item.total_bytes.map(|v| v as i64).unwrap_or(-1);
                            let _ = store.update_download_state(
                                id,
                                "failed",
                                item.received_bytes as i64,
                                total,
                                Some(&msg),
                            );
                            if let Some(cb) = notice_cb.borrow().as_ref() {
                                cb(&format!("Download failed ({}): {msg}", item.filename));
                            }
                        }
                    }
                });
            });
    }

    pub fn profile_name(&self) -> &str {
        &self.profile_name
    }

    pub fn is_private(&self) -> bool {
        self.is_private
    }

    pub fn downloads_dir(&self) -> &PathBuf {
        &self.downloads_dir
    }

    pub fn network_session(&self) -> &webkit6::NetworkSession {
        &self.network_session
    }

    pub fn user_content_manager(&self) -> &webkit6::UserContentManager {
        &self.user_content_manager
    }

    pub fn store(&self) -> &ProfileStore {
        &self.store
    }

    pub fn active_downloads(&self) -> Vec<ActiveDownload> {
        self.active_downloads.borrow().clone()
    }

    pub fn set_download_notice_callback<F: Fn(&str) + 'static>(&self, cb: F) {
        *self.on_download_notice.borrow_mut() = Some(Box::new(cb));
    }

    /// Caches a rejected TLS certificate for the given host so user confirmation can allow it
    /// for the current session only.
    pub fn cache_untrusted_tls_cert(&self, host: &str, cert: gio::TlsCertificate) {
        self.pending_tls_certs
            .borrow_mut()
            .insert(host.to_ascii_lowercase(), cert);
    }

    /// Grants a session-scoped WebKit TLS exception for a previously rejected host certificate.
    pub fn allow_cached_tls_cert_for_host(&self, host: &str) -> bool {
        let key = host.to_ascii_lowercase();
        let cert = self.pending_tls_certs.borrow().get(&key).cloned();
        if let Some(cert) = cert {
            self.network_session
                .allow_tls_certificate_for_host(&cert, &key);
            true
        } else {
            false
        }
    }

    /// Allocates an isolated per-tab `UserContentManager` preloaded with the active
    /// content-blocker filter (if enabled) so `banyuxBridge` events stay scoped to each tab.
    pub fn create_tab_content_manager(&self) -> webkit6::UserContentManager {
        let ucm = webkit6::UserContentManager::new();
        if *self.adblock_enabled.borrow() {
            if let Some(filter) = self.active_filter.borrow().as_ref() {
                ucm.add_filter(filter);
            }
        }
        let mut ucms = self.tab_ucms.borrow_mut();
        ucms.retain(|w| w.upgrade().is_some());
        ucms.push(ucm.downgrade());
        ucm
    }

    pub fn has_active_adblock_filter(&self) -> bool {
        *self.adblock_enabled.borrow() && self.active_filter.borrow().is_some()
    }

    /// Enables or disables built-in WebKit ad/tracker content filtering asynchronously.
    pub fn set_adblock_enabled(&self, enabled: bool) {
        if let Some(prev) = self.filter_cancellable.borrow_mut().take() {
            prev.cancel();
        }
        *self.adblock_enabled.borrow_mut() = enabled;
        self.user_content_manager.remove_all_filters();
        {
            let mut ucms = self.tab_ucms.borrow_mut();
            ucms.retain(|w| {
                if let Some(u) = w.upgrade() {
                    u.remove_all_filters();
                    true
                } else {
                    false
                }
            });
        }
        if !enabled {
            return;
        }
        if let Some(ref existing) = *self.active_filter.borrow() {
            self.user_content_manager.add_filter(existing);
            for w in self.tab_ucms.borrow().iter() {
                if let Some(u) = w.upgrade() {
                    u.add_filter(existing);
                }
            }
            return;
        }
        let Some(ref store) = self.filter_store else {
            return;
        };
        let cancel = gio::Cancellable::new();
        *self.filter_cancellable.borrow_mut() = Some(cancel.clone());
        let ucm = self.user_content_manager.clone();
        let active_filter = self.active_filter.clone();
        let tab_ucms = self.tab_ucms.clone();
        let enabled_flag = self.adblock_enabled.clone();
        let rules = glib::Bytes::from_static(content_blocker_rules_json().as_bytes());
        store.save(
            "banyux-shield-v1",
            &rules,
            Some(&cancel),
            move |result| {
                if let Ok(filter) = result {
                    *active_filter.borrow_mut() = Some(filter.clone());
                    if *enabled_flag.borrow() {
                        ucm.add_filter(&filter);
                        let mut ucms = tab_ucms.borrow_mut();
                        ucms.retain(|w| {
                            if let Some(u) = w.upgrade() {
                                u.add_filter(&filter);
                                true
                            } else {
                                false
                            }
                        });
                    }
                }
            },
        );
    }
}

impl Drop for ProfileSession {
    fn drop(&mut self) {
        if let Some(cancel) = self.filter_cancellable.borrow_mut().take() {
            cancel.cancel();
        }
    }
}
