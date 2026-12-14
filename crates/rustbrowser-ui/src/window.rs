// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use crate::icons::banyux_brand_texture_16;
use crate::popovers::{
    build_hamburger_menu, populate_bookmarks_popover, populate_downloads_popover,
    populate_profiles_popover, HamburgerCallbacks, HamburgerMenu,
};
use crate::profile_session::ProfileSession;
use crate::tab::{BrowserTab, TabCallbacks};
use crate::theme::apply_browser_theme;
use gtk4::glib;
use gtk4::prelude::*;
use rustbrowser_core::config::{
    sanitize_profile_name, AppPaths, BrowserConfig, SearchEngineKind, ThemePreference,
};
use rustbrowser_core::omnibox::{resolve_omnibox_input, OmniboxResolution};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use webkit6::prelude::*;

/// Launch configuration for constructing a new `BrowserWindow`.
#[derive(Debug, Clone)]
pub struct WindowLaunchOptions {
    pub initial_urls: Vec<String>,
    pub profile_name: Option<String>,
    pub is_private: bool,
    pub maximize: bool,
}

pub type SpawnWindowCallback = Rc<dyn Fn(WindowLaunchOptions)>;

struct TabSlot {
    tab: Rc<BrowserTab>,
    pill_box: gtk4::Box,
    select_btn: gtk4::Button,
    favicon_img: gtk4::Image,
    title_lbl: gtk4::Label,
    mute_img: gtk4::Image,
    close_btn: gtk4::Button,
    stack_name: String,
}

/// Top-level Firefox-inspired BANYUX Blue window holding live WebKit tabs,
/// omnibox, toolbar actions, and an isolated `ProfileSession`.
pub struct BrowserWindow {
    window: gtk4::ApplicationWindow,
    paths: AppPaths,
    config: Rc<RefCell<BrowserConfig>>,
    session: Rc<RefCell<ProfileSession>>,
    on_spawn_window: SpawnWindowCallback,

    tabs: RefCell<Vec<TabSlot>>,
    active_index: RefCell<usize>,
    next_tab_id: RefCell<u64>,
    closed_urls: RefCell<Vec<String>>,

    tab_strip_box: gtk4::Box,
    tab_stack: gtk4::Stack,
    back_btn: gtk4::Button,
    forward_btn: gtk4::Button,
    reload_btn: gtk4::Button,
    security_icon: gtk4::Image,
    omnibox_entry: gtk4::Entry,
    star_btn: gtk4::Button,
    shield_btn: gtk4::Button,
    downloads_btn: gtk4::MenuButton,
    bookmarks_btn: gtk4::MenuButton,
    profile_btn: gtk4::MenuButton,
    progress_bar: gtk4::ProgressBar,
    find_revealer: gtk4::Revealer,
    find_entry: gtk4::SearchEntry,
    status_toast: gtk4::Label,
    toast_gen: Rc<Cell<u64>>,
    hamburger: HamburgerMenu,
}

impl BrowserWindow {
    pub fn build(
        app: &gtk4::Application,
        paths: AppPaths,
        opts: WindowLaunchOptions,
        on_spawn_window: SpawnWindowCallback,
    ) -> Result<Rc<Self>, String> {
        let mut cfg = BrowserConfig::load_or_default(&paths.config_file);
        apply_browser_theme(cfg.theme);

        let chosen_profile = if opts.is_private {
            "private".to_string()
        } else {
            let candidate = opts.profile_name.as_deref().unwrap_or(&cfg.active_profile);
            let clean = sanitize_profile_name(candidate).unwrap_or_else(|| "Default".to_string());
            if cfg.active_profile != clean {
                cfg.active_profile = clean.clone();
                let _ = cfg.save_atomic(&paths.config_file);
            }
            clean
        };

        let session = if opts.is_private {
            ProfileSession::open_private(&paths, &cfg)?
        } else {
            ProfileSession::open_persistent(&paths, &chosen_profile, &cfg)?
        };
        let session = Rc::new(RefCell::new(session));
        let config = Rc::new(RefCell::new(cfg.clone()));

        let title = if opts.is_private {
            "BANYUX Rust Browser (Beta) - Private".to_string()
        } else {
            format!("BANYUX Rust Browser (Beta) - {chosen_profile}")
        };

        let (def_w, def_h) = gtk4::gdk::Display::default()
            .and_then(|d| d.monitors().item(0))
            .and_downcast::<gtk4::gdk::Monitor>()
            .map(|m| {
                let g = m.geometry();
                (g.width().clamp(720, 1280), g.height().clamp(480, 800))
            })
            .unwrap_or((1280, 800));

        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title(&title)
            .default_width(def_w)
            .default_height(def_h)
            .build();
        window.set_size_request(620, 420);
        window.add_css_class("banyux-browser-window");

        // Header + Tab Strip (inside WindowHandle for native window drag)
        let header_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        header_box.add_css_class("banyux-header");
        if opts.is_private {
            header_box.add_css_class("private-mode");
        }

        let brand_btn = gtk4::Button::builder().has_frame(false).build();
        brand_btn.add_css_class("banyux-tool-btn");
        let brand_img = if let Some(tex) = banyux_brand_texture_16() {
            gtk4::Image::from_paintable(Some(&tex))
        } else {
            gtk4::Image::from_icon_name("web-browser-symbolic")
        };
        brand_img.set_pixel_size(18);
        brand_btn.set_child(Some(&brand_img));
        brand_btn.set_tooltip_text(Some("About BANYUX Rust Browser"));
        header_box.append(&brand_btn);

        if opts.is_private {
            let badge = gtk4::Label::new(Some("Private"));
            badge.add_css_class("banyux-badge-private");
            header_box.append(&badge);
        }

        let tab_strip_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
        tab_strip_box.add_css_class("banyux-tab-strip");

        let tab_scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .vscrollbar_policy(gtk4::PolicyType::Never)
            .hexpand(true)
            .child(&tab_strip_box)
            .build();
        header_box.append(&tab_scroll);

        let new_tab_btn = gtk4::Button::from_icon_name("list-add-symbolic");
        new_tab_btn.add_css_class("banyux-tool-btn");
        new_tab_btn.set_tooltip_text(Some("New Tab (Ctrl+T)"));
        header_box.append(&new_tab_btn);

        let win_controls = gtk4::WindowControls::new(gtk4::PackType::End);
        header_box.append(&win_controls);

        let header_handle = gtk4::WindowHandle::new();
        header_handle.set_child(Some(&header_box));

        // Navigation Toolbar
        let toolbar = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        toolbar.add_css_class("banyux-toolbar");

        let back_btn = gtk4::Button::from_icon_name("go-previous-symbolic");
        back_btn.add_css_class("banyux-tool-btn");
        back_btn.set_tooltip_text(Some("Back (Alt+Left)"));

        let forward_btn = gtk4::Button::from_icon_name("go-next-symbolic");
        forward_btn.add_css_class("banyux-tool-btn");
        forward_btn.set_tooltip_text(Some("Forward (Alt+Right)"));

        let reload_btn = gtk4::Button::from_icon_name("view-refresh-symbolic");
        reload_btn.add_css_class("banyux-tool-btn");
        reload_btn.set_tooltip_text(Some("Reload (Ctrl+R)"));

        let home_btn = gtk4::Button::from_icon_name("go-home-symbolic");
        home_btn.add_css_class("banyux-tool-btn");
        home_btn.set_tooltip_text(Some("New Tab / Home"));

        toolbar.append(&back_btn);
        toolbar.append(&forward_btn);
        toolbar.append(&reload_btn);
        toolbar.append(&home_btn);

        // Borderless Omnibox Capsule
        let omnibox_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        omnibox_box.add_css_class("banyux-omnibox-box");
        omnibox_box.set_hexpand(true);

        let security_icon = gtk4::Image::from_icon_name("channel-secure-symbolic");
        security_icon.set_pixel_size(14);
        omnibox_box.append(&security_icon);

        let omnibox_entry = gtk4::Entry::builder()
            .hexpand(true)
            .has_frame(false)
            .placeholder_text("Search with Google or enter address...")
            .build();
        omnibox_entry.add_css_class("banyux-omnibox-entry");
        omnibox_box.append(&omnibox_entry);

        let star_btn = gtk4::Button::from_icon_name("non-starred-symbolic");
        star_btn.add_css_class("banyux-tool-btn");
        star_btn.set_tooltip_text(Some("Bookmark this page (Ctrl+D)"));
        omnibox_box.append(&star_btn);

        toolbar.append(&omnibox_box);

        // Right toolbar cluster
        let shield_btn = gtk4::Button::from_icon_name("security-high-symbolic");
        shield_btn.add_css_class("banyux-tool-btn");
        if cfg.adblock_enabled {
            shield_btn.add_css_class("active-shield");
        }
        shield_btn.set_tooltip_text(Some("Toggle Ad & Tracker Shield"));
        toolbar.append(&shield_btn);

        let bookmarks_pop = gtk4::Popover::new();
        let bookmarks_btn = gtk4::MenuButton::builder()
            .icon_name("user-bookmarks-symbolic")
            .popover(&bookmarks_pop)
            .tooltip_text("Bookmarks")
            .build();
        bookmarks_btn.add_css_class("banyux-tool-btn");
        toolbar.append(&bookmarks_btn);

        let downloads_pop = gtk4::Popover::new();
        let downloads_btn = gtk4::MenuButton::builder()
            .icon_name("folder-download-symbolic")
            .popover(&downloads_pop)
            .tooltip_text("Downloads (Ctrl+J)")
            .build();
        downloads_btn.add_css_class("banyux-tool-btn");
        toolbar.append(&downloads_btn);

        let profiles_pop = gtk4::Popover::new();
        let profile_label = if opts.is_private {
            "Private".to_string()
        } else {
            chosen_profile.clone()
        };
        let profile_btn_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 5);
        let prof_icon = gtk4::Image::from_icon_name("avatar-default-symbolic");
        prof_icon.set_pixel_size(15);
        let prof_lbl = gtk4::Label::new(Some(&profile_label));
        prof_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        prof_lbl.set_max_width_chars(14);
        profile_btn_box.append(&prof_icon);
        profile_btn_box.append(&prof_lbl);

        let profile_btn = gtk4::MenuButton::builder()
            .child(&profile_btn_box)
            .popover(&profiles_pop)
            .tooltip_text("Profiles & Private Window")
            .build();
        profile_btn.add_css_class("banyux-tool-btn");
        toolbar.append(&profile_btn);

        // Progress bar + Stack + Toast overlay + Find bar
        let progress_bar = gtk4::ProgressBar::new();
        progress_bar.add_css_class("banyux-progress-bar");
        progress_bar.set_visible(false);

        let tab_stack = gtk4::Stack::builder()
            .hexpand(true)
            .vexpand(true)
            .hhomogeneous(false)
            .vhomogeneous(false)
            .transition_type(gtk4::StackTransitionType::None)
            .build();

        let status_toast = gtk4::Label::new(None);
        status_toast.add_css_class("banyux-status-toast");
        status_toast.set_halign(gtk4::Align::End);
        status_toast.set_valign(gtk4::Align::End);
        status_toast.set_margin_end(14);
        status_toast.set_margin_bottom(14);
        status_toast.set_visible(false);

        let web_overlay = gtk4::Overlay::new();
        web_overlay.set_child(Some(&tab_stack));
        web_overlay.add_overlay(&status_toast);

        // Find-in-page bar
        let find_bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        find_bar.add_css_class("banyux-find-bar");
        let find_entry = gtk4::SearchEntry::new();
        find_entry.set_placeholder_text(Some("Find in page..."));
        find_entry.set_width_chars(28);
        let find_prev_btn = gtk4::Button::from_icon_name("go-up-symbolic");
        find_prev_btn.add_css_class("banyux-tool-btn");
        let find_next_btn = gtk4::Button::from_icon_name("go-down-symbolic");
        find_next_btn.add_css_class("banyux-tool-btn");
        let find_close_btn = gtk4::Button::from_icon_name("window-close-symbolic");
        find_close_btn.add_css_class("banyux-tool-btn");
        find_bar.append(&find_entry);
        find_bar.append(&find_prev_btn);
        find_bar.append(&find_next_btn);
        find_bar.append(&find_close_btn);

        let find_revealer = gtk4::Revealer::builder()
            .child(&find_bar)
            .reveal_child(false)
            .build();

        window.set_titlebar(Some(&header_handle));

        let root_vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        root_vbox.append(&toolbar);
        root_vbox.append(&progress_bar);
        root_vbox.append(&web_overlay);
        root_vbox.append(&find_revealer);

        window.set_child(Some(&root_vbox));

        // Build hamburger menu wired via Weak<BrowserWindow> once constructed
        let late_self: Rc<RefCell<Option<Weak<BrowserWindow>>>> = Rc::new(RefCell::new(None));
        let hamburger = build_hamburger_menu(HamburgerCallbacks {
            on_new_tab: {
                let l = late_self.clone();
                Box::new(move || {
                    if let Some(w) = l.borrow().as_ref().and_then(Weak::upgrade) {
                        w.open_tab_uri("banyux://newtab/");
                    }
                })
            },
            on_new_private: {
                let spawn = on_spawn_window.clone();
                Box::new(move || {
                    spawn(WindowLaunchOptions {
                        initial_urls: vec!["banyux://newtab/".to_string()],
                        profile_name: None,
                        is_private: true,
                        maximize: true,
                    });
                })
            },
            on_open_uri: {
                let l = late_self.clone();
                Box::new(move |uri| {
                    if let Some(w) = l.borrow().as_ref().and_then(Weak::upgrade) {
                        w.open_tab_uri(uri);
                    }
                })
            },
            on_zoom_out: {
                let l = late_self.clone();
                Box::new(move || {
                    if let Some(w) = l.borrow().as_ref().and_then(Weak::upgrade) {
                        if let Some(tab) = w.active_tab() {
                            tab.zoom_out();
                        }
                    }
                })
            },
            on_zoom_reset: {
                let l = late_self.clone();
                Box::new(move || {
                    if let Some(w) = l.borrow().as_ref().and_then(Weak::upgrade) {
                        if let Some(tab) = w.active_tab() {
                            tab.zoom_reset();
                        }
                    }
                })
            },
            on_zoom_in: {
                let l = late_self.clone();
                Box::new(move || {
                    if let Some(w) = l.borrow().as_ref().and_then(Weak::upgrade) {
                        if let Some(tab) = w.active_tab() {
                            tab.zoom_in();
                        }
                    }
                })
            },
            on_find: {
                let l = late_self.clone();
                Box::new(move || {
                    if let Some(w) = l.borrow().as_ref().and_then(Weak::upgrade) {
                        w.show_find_bar();
                    }
                })
            },
            on_devtools: {
                let l = late_self.clone();
                Box::new(move || {
                    if let Some(w) = l.borrow().as_ref().and_then(Weak::upgrade) {
                        if let Some(tab) = w.active_tab() {
                            tab.open_devtools();
                        }
                    }
                })
            },
            on_fullscreen: {
                let l = late_self.clone();
                Box::new(move || {
                    if let Some(w) = l.borrow().as_ref().and_then(Weak::upgrade) {
                        w.toggle_fullscreen();
                    }
                })
            },
        });

        let hamburger_btn = gtk4::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .popover(&hamburger.popover)
            .tooltip_text("Menu")
            .build();
        hamburger_btn.add_css_class("banyux-tool-btn");
        toolbar.append(&hamburger_btn);

        let bw = Rc::new(Self {
            window,
            paths,
            config,
            session,
            on_spawn_window,
            tabs: RefCell::new(Vec::new()),
            active_index: RefCell::new(0),
            next_tab_id: RefCell::new(1),
            closed_urls: RefCell::new(Vec::new()),
            tab_strip_box,
            tab_stack,
            back_btn,
            forward_btn,
            reload_btn,
            security_icon,
            omnibox_entry,
            star_btn,
            shield_btn,
            downloads_btn,
            bookmarks_btn,
            profile_btn,
            progress_bar,
            find_revealer,
            find_entry,
            status_toast,
            toast_gen: Rc::new(Cell::new(0)),
            hamburger,
        });

        *late_self.borrow_mut() = Some(Rc::downgrade(&bw));
        bw.bind_ui_events(
            &brand_btn,
            &new_tab_btn,
            &home_btn,
            &find_prev_btn,
            &find_next_btn,
            &find_close_btn,
        );
        bw.bind_shortcuts();
        bw.bind_close_handler();

        // Populate initial tabs
        let (urls_to_open, restore_idx): (Vec<String>, Option<usize>) =
            if !opts.initial_urls.is_empty() {
                (opts.initial_urls, None)
            } else if !opts.is_private && bw.config.borrow().restore_session {
                let (saved, active_idx) = bw
                    .session
                    .borrow()
                    .store()
                    .load_session_tabs()
                    .unwrap_or_default();
                if saved.is_empty() {
                    (vec![bw.config.borrow().home_url.clone()], None)
                } else {
                    (saved, Some(active_idx))
                }
            } else {
                (vec![bw.config.borrow().home_url.clone()], None)
            };

        for url in &urls_to_open {
            bw.open_tab_uri(url);
        }
        if let Some(idx) = restore_idx {
            if idx < bw.tab_count() {
                bw.switch_tab(idx);
            }
        }

        if opts.maximize {
            bw.window.maximize();
        }
        bw.window.present();

        Ok(bw)
    }

    fn bind_ui_events(
        self: &Rc<Self>,
        brand_btn: &gtk4::Button,
        new_tab_btn: &gtk4::Button,
        home_btn: &gtk4::Button,
        find_prev_btn: &gtk4::Button,
        find_next_btn: &gtk4::Button,
        find_close_btn: &gtk4::Button,
    ) {
        let w = Rc::downgrade(self);
        self.session
            .borrow()
            .set_download_notice_callback(move |msg| {
                if let Some(bw) = w.upgrade() {
                    bw.show_toast(msg);
                }
            });

        macro_rules! on_click {
            ($btn:expr, $body:expr) => {{
                let w = Rc::downgrade(self);
                $btn.connect_clicked(move |_| {
                    if let Some(bw) = w.upgrade() {
                        ($body)(&bw);
                    }
                });
            }};
        }

        on_click!(brand_btn, |bw: &Rc<Self>| bw
            .open_tab_uri("banyux://about/"));
        on_click!(new_tab_btn, |bw: &Rc<Self>| bw
            .open_tab_uri("banyux://newtab/"));
        on_click!(home_btn, |bw: &Rc<Self>| {
            let home = bw.config.borrow().home_url.clone();
            if let Some(tab) = bw.active_tab() {
                tab.load_uri(&home);
            }
        });
        on_click!(self.back_btn, |bw: &Rc<Self>| {
            if let Some(tab) = bw.active_tab() {
                tab.go_back();
            }
        });
        on_click!(self.forward_btn, |bw: &Rc<Self>| {
            if let Some(tab) = bw.active_tab() {
                tab.go_forward();
            }
        });
        on_click!(self.reload_btn, |bw: &Rc<Self>| {
            if let Some(tab) = bw.active_tab() {
                tab.reload_or_stop();
            }
        });
        on_click!(self.star_btn, |bw: &Rc<Self>| bw.toggle_bookmark_current());
        on_click!(self.shield_btn, |bw: &Rc<Self>| bw.toggle_adblock());

        on_click!(find_next_btn, |bw: &Rc<Self>| {
            if let Some(tab) = bw.active_tab() {
                tab.find_next(&bw.find_entry.text());
            }
        });
        on_click!(find_prev_btn, |bw: &Rc<Self>| {
            if let Some(tab) = bw.active_tab() {
                tab.find_prev(&bw.find_entry.text());
            }
        });
        on_click!(find_close_btn, |bw: &Rc<Self>| bw.hide_find_bar());

        let w = Rc::downgrade(self);
        self.find_entry.connect_search_changed(move |entry| {
            if let Some(bw) = w.upgrade() {
                if let Some(tab) = bw.active_tab() {
                    let q = entry.text();
                    if q.is_empty() {
                        tab.clear_find();
                    } else {
                        tab.find_next(&q);
                    }
                }
            }
        });

        let w = Rc::downgrade(self);
        self.omnibox_entry.connect_activate(move |entry| {
            if let Some(bw) = w.upgrade() {
                let raw = entry.text().to_string();
                bw.submit_omnibox(&raw);
            }
        });

        // Dynamic popovers refresh right when clicked
        if let Some(pop) = self.bookmarks_btn.popover() {
            let w = Rc::downgrade(self);
            pop.connect_show(move |p| {
                if let Some(bw) = w.upgrade() {
                    let bw_open = Rc::downgrade(&bw);
                    populate_bookmarks_popover(
                        p,
                        &bw.session,
                        Rc::new(move |url| {
                            if let Some(b) = bw_open.upgrade() {
                                b.navigate_active_or_open(url);
                            }
                        }),
                    );
                }
            });
        }

        if let Some(pop) = self.downloads_btn.popover() {
            let w = Rc::downgrade(self);
            pop.connect_show(move |p| {
                if let Some(bw) = w.upgrade() {
                    let bw_open = Rc::downgrade(&bw);
                    populate_downloads_popover(
                        p,
                        &bw.session,
                        &bw.window,
                        Rc::new(move |url| {
                            if let Some(b) = bw_open.upgrade() {
                                b.open_tab_uri(url);
                            }
                        }),
                    );
                }
            });
        }

        if let Some(pop) = self.profile_btn.popover() {
            let w = Rc::downgrade(self);
            pop.connect_show(move |p| {
                if let Some(bw) = w.upgrade() {
                    let spawn_sw = bw.on_spawn_window.clone();
                    let spawn_priv = bw.on_spawn_window.clone();
                    let bw_set = Rc::downgrade(&bw);
                    populate_profiles_popover(
                        p,
                        &bw.paths,
                        bw.session.borrow().profile_name(),
                        bw.is_private(),
                        Rc::new(move |prof| {
                            spawn_sw(WindowLaunchOptions {
                                initial_urls: Vec::new(),
                                profile_name: Some(prof.to_string()),
                                is_private: false,
                                maximize: true,
                            });
                        }),
                        Rc::new(move || {
                            spawn_priv(WindowLaunchOptions {
                                initial_urls: vec!["banyux://newtab/".to_string()],
                                profile_name: None,
                                is_private: true,
                                maximize: true,
                            });
                        }),
                        Rc::new(move |url| {
                            if let Some(b) = bw_set.upgrade() {
                                b.open_tab_uri(url);
                            }
                        }),
                    );
                }
            });
        }
    }

    fn bind_shortcuts(self: &Rc<Self>) {
        let controller = gtk4::EventControllerKey::new();
        controller.set_propagation_phase(gtk4::PropagationPhase::Capture);

        let w = Rc::downgrade(self);
        controller.connect_key_pressed(move |_, key, _code, state| {
            let Some(bw) = w.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let ctrl = state.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
            let shift = state.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
            let alt = state.contains(gtk4::gdk::ModifierType::ALT_MASK);

            match (ctrl, shift, alt, key) {
                (true, false, false, gtk4::gdk::Key::t | gtk4::gdk::Key::T) => {
                    bw.open_tab_uri("banyux://newtab/");
                    return glib::Propagation::Stop;
                }
                (true, true, false, gtk4::gdk::Key::T | gtk4::gdk::Key::t) => {
                    bw.reopen_closed_tab();
                    return glib::Propagation::Stop;
                }
                (true, false, false, gtk4::gdk::Key::w | gtk4::gdk::Key::W) => {
                    let idx = *bw.active_index.borrow();
                    bw.close_tab_index(idx);
                    return glib::Propagation::Stop;
                }
                (true, false, false, gtk4::gdk::Key::Tab | gtk4::gdk::Key::Page_Down) => {
                    let n = bw.tabs.borrow().len();
                    if n > 1 {
                        let next = (*bw.active_index.borrow() + 1) % n;
                        bw.switch_tab(next);
                    }
                    return glib::Propagation::Stop;
                }
                (
                    true,
                    true,
                    false,
                    gtk4::gdk::Key::ISO_Left_Tab | gtk4::gdk::Key::Tab | gtk4::gdk::Key::Page_Up,
                ) => {
                    let n = bw.tabs.borrow().len();
                    if n > 1 {
                        let cur = *bw.active_index.borrow();
                        let prev = if cur == 0 { n - 1 } else { cur - 1 };
                        bw.switch_tab(prev);
                    }
                    return glib::Propagation::Stop;
                }
                (true, false, false, gtk4::gdk::Key::l | gtk4::gdk::Key::L)
                | (false, false, true, gtk4::gdk::Key::d | gtk4::gdk::Key::D)
                | (false, false, false, gtk4::gdk::Key::F6) => {
                    bw.omnibox_entry.grab_focus();
                    bw.omnibox_entry.select_region(0, -1);
                    return glib::Propagation::Stop;
                }
                (true, false, false, gtk4::gdk::Key::r | gtk4::gdk::Key::R)
                | (false, false, false, gtk4::gdk::Key::F5) => {
                    if let Some(tab) = bw.active_tab() {
                        tab.reload_or_stop();
                    }
                    return glib::Propagation::Stop;
                }
                (true, false, false, gtk4::gdk::Key::f | gtk4::gdk::Key::F) => {
                    bw.show_find_bar();
                    return glib::Propagation::Stop;
                }
                (false, false, false, gtk4::gdk::Key::Escape) => {
                    if bw.find_revealer.reveals_child() {
                        bw.hide_find_bar();
                        return glib::Propagation::Stop;
                    }
                }
                (true, false, false, gtk4::gdk::Key::d | gtk4::gdk::Key::D) => {
                    bw.toggle_bookmark_current();
                    return glib::Propagation::Stop;
                }
                (true, false, false, gtk4::gdk::Key::h | gtk4::gdk::Key::H) => {
                    bw.open_tab_uri("banyux://history/");
                    return glib::Propagation::Stop;
                }
                (true, false, false, gtk4::gdk::Key::j | gtk4::gdk::Key::J) => {
                    bw.open_tab_uri("banyux://downloads/");
                    return glib::Propagation::Stop;
                }
                (true, true, false, gtk4::gdk::Key::N | gtk4::gdk::Key::n) => {
                    (bw.on_spawn_window)(WindowLaunchOptions {
                        initial_urls: vec!["banyux://newtab/".to_string()],
                        profile_name: None,
                        is_private: true,
                        maximize: true,
                    });
                    return glib::Propagation::Stop;
                }
                (
                    true,
                    _,
                    false,
                    gtk4::gdk::Key::plus | gtk4::gdk::Key::equal | gtk4::gdk::Key::KP_Add,
                ) => {
                    if let Some(tab) = bw.active_tab() {
                        tab.zoom_in();
                    }
                    return glib::Propagation::Stop;
                }
                (true, false, false, gtk4::gdk::Key::minus | gtk4::gdk::Key::KP_Subtract) => {
                    if let Some(tab) = bw.active_tab() {
                        tab.zoom_out();
                    }
                    return glib::Propagation::Stop;
                }
                (true, false, false, gtk4::gdk::Key::_0 | gtk4::gdk::Key::KP_0) => {
                    if let Some(tab) = bw.active_tab() {
                        tab.zoom_reset();
                    }
                    return glib::Propagation::Stop;
                }
                (false, false, true, gtk4::gdk::Key::Left) => {
                    if let Some(tab) = bw.active_tab() {
                        tab.go_back();
                    }
                    return glib::Propagation::Stop;
                }
                (false, false, true, gtk4::gdk::Key::Right) => {
                    if let Some(tab) = bw.active_tab() {
                        tab.go_forward();
                    }
                    return glib::Propagation::Stop;
                }
                (false, false, false, gtk4::gdk::Key::F11) => {
                    bw.toggle_fullscreen();
                    return glib::Propagation::Stop;
                }
                (false, false, false, gtk4::gdk::Key::F12)
                | (true, true, false, gtk4::gdk::Key::I | gtk4::gdk::Key::i) => {
                    if let Some(tab) = bw.active_tab() {
                        tab.open_devtools();
                    }
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
            glib::Propagation::Proceed
        });

        self.window.add_controller(controller);
    }

    fn bind_close_handler(self: &Rc<Self>) {
        let w = Rc::downgrade(self);
        self.window.connect_close_request(move |_| {
            if let Some(bw) = w.upgrade() {
                if !bw.is_private() {
                    let urls: Vec<String> = bw
                        .tabs
                        .borrow()
                        .iter()
                        .map(|s| s.tab.uri())
                        .filter(|u| !u.starts_with("banyux://warning/"))
                        .collect();
                    let active_idx = *bw.active_index.borrow();
                    let _ = bw
                        .session
                        .borrow()
                        .store()
                        .save_session_tabs(&urls, active_idx);
                }
                bw.tabs.borrow_mut().clear();
            }
            glib::Propagation::Proceed
        });
    }

    pub fn gtk_window(&self) -> &gtk4::ApplicationWindow {
        &self.window
    }

    pub fn profile_name(&self) -> String {
        self.session.borrow().profile_name().to_string()
    }

    pub fn is_private(&self) -> bool {
        self.session.borrow().is_private()
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.borrow().len()
    }

    pub fn active_tab_index(&self) -> usize {
        *self.active_index.borrow()
    }

    pub fn active_uri(&self) -> String {
        self.active_tab()
            .map(|t| t.uri())
            .unwrap_or_else(|| "banyux://newtab/".to_string())
    }

    pub fn tab_widget_id(&self, idx: usize) -> Option<usize> {
        self.tabs
            .borrow()
            .get(idx)
            .map(|slot| slot.tab.webview() as *const webkit6::WebView as usize)
    }

    pub fn hamburger_all_rows_have_icons(&self) -> bool {
        self.hamburger.all_rows_have_icons()
    }

    fn active_tab(&self) -> Option<Rc<BrowserTab>> {
        let idx = *self.active_index.borrow();
        self.tabs.borrow().get(idx).map(|s| s.tab.clone())
    }

    pub fn open_tab_uri(self: &Rc<Self>, uri: &str) {
        let idx = self.create_tab_internal(uri);
        self.switch_tab(idx);
    }

    fn create_tab_internal(self: &Rc<Self>, uri: &str) -> usize {
        let tab_id = {
            let mut n = self.next_tab_id.borrow_mut();
            let id = *n;
            *n += 1;
            id
        };

        let w_meta = Rc::downgrade(self);
        let w_popup = Rc::downgrade(self);
        let w_bridge = Rc::downgrade(self);
        let w_perm = Rc::downgrade(self);

        let tab = BrowserTab::new(
            tab_id,
            &self.session,
            &self.config,
            &self.paths,
            uri,
            TabCallbacks {
                on_meta_changed: Box::new(move |changed_id| {
                    if let Some(bw) = w_meta.upgrade() {
                        bw.refresh_tab_ui(changed_id);
                    }
                }),
                on_open_new_tab: Box::new(move |popup_url| {
                    let bw = w_popup.upgrade()?;
                    let idx = bw.create_tab_internal(popup_url);
                    bw.switch_tab(idx);
                    let widget = bw
                        .tabs
                        .borrow()
                        .get(idx)
                        .map(|slot| slot.tab.widget().clone());
                    widget
                }),
                on_internal_action: Box::new(move |src_tab_id, payload| {
                    if let Some(bw) = w_bridge.upgrade() {
                        bw.handle_bridge_action(src_tab_id, payload);
                    }
                }),
                on_permission_prompt: Box::new(move |origin, perm_name, req| {
                    if let Some(bw) = w_perm.upgrade() {
                        let alert = gtk4::AlertDialog::builder()
                            .message(format!("Allow {origin} access?"))
                            .detail(format!("The site '{origin}' is requesting {perm_name}."))
                            .buttons(["Block", "Allow"])
                            .cancel_button(0)
                            .default_button(0)
                            .modal(true)
                            .build();
                        alert.choose(Some(&bw.window), gtk4::gio::Cancellable::NONE, move |res| {
                            if res == Ok(1) {
                                req.allow();
                            } else {
                                req.deny();
                            }
                        });
                    } else {
                        req.deny();
                    }
                }),
            },
        );

        let stack_name = format!("tab-{tab_id}");
        self.tab_stack.add_named(tab.widget(), Some(&stack_name));

        // Build tab pill
        let pill_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 2);
        pill_box.add_css_class("banyux-tab");
        pill_box.set_size_request(110, -1);

        let inner_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        let favicon_img = gtk4::Image::new();
        favicon_img.set_pixel_size(15);
        favicon_img.set_paintable(tab.favicon_paintable().as_ref());

        let title_lbl = gtk4::Label::new(Some("New Tab"));
        title_lbl.add_css_class("banyux-tab-title");
        title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title_lbl.set_max_width_chars(22);
        title_lbl.set_xalign(0.0);
        title_lbl.set_hexpand(true);

        let mute_img = gtk4::Image::from_icon_name("audio-volume-muted-symbolic");
        mute_img.set_pixel_size(13);
        mute_img.set_visible(false);

        inner_box.append(&favicon_img);
        inner_box.append(&title_lbl);
        inner_box.append(&mute_img);

        let select_btn = gtk4::Button::builder()
            .child(&inner_box)
            .has_frame(false)
            .hexpand(true)
            .build();
        let close_btn = gtk4::Button::from_icon_name("window-close-symbolic");
        close_btn.add_css_class("banyux-tab-close");
        close_btn.set_has_frame(false);

        pill_box.append(&select_btn);
        pill_box.append(&close_btn);
        self.tab_strip_box.append(&pill_box);

        let w_sel = Rc::downgrade(self);
        select_btn.connect_clicked(move |_| {
            if let Some(bw) = w_sel.upgrade() {
                let target_idx = bw
                    .tabs
                    .borrow()
                    .iter()
                    .position(|s| s.tab.tab_id() == tab_id);
                if let Some(i) = target_idx {
                    bw.switch_tab(i);
                }
            }
        });

        let w_cls = Rc::downgrade(self);
        close_btn.connect_clicked(move |_| {
            if let Some(bw) = w_cls.upgrade() {
                let target_idx = bw
                    .tabs
                    .borrow()
                    .iter()
                    .position(|s| s.tab.tab_id() == tab_id);
                if let Some(i) = target_idx {
                    bw.close_tab_index(i);
                }
            }
        });

        let mut tabs = self.tabs.borrow_mut();
        tabs.push(TabSlot {
            tab,
            pill_box,
            select_btn,
            favicon_img,
            title_lbl,
            mute_img,
            close_btn,
            stack_name,
        });
        tabs.len() - 1
    }

    pub fn switch_tab(&self, idx: usize) {
        let stack_name = {
            let tabs = self.tabs.borrow();
            if idx >= tabs.len() {
                return;
            }
            for (i, slot) in tabs.iter().enumerate() {
                if i == idx {
                    slot.pill_box.add_css_class("active");
                } else {
                    slot.pill_box.remove_css_class("active");
                }
                let _ = (&slot.select_btn, &slot.close_btn);
            }
            *self.active_index.borrow_mut() = idx;
            tabs[idx].stack_name.clone()
        };

        self.tab_stack.set_visible_child_name(&stack_name);
        self.sync_toolbar_to_active_tab();
    }

    pub fn close_tab_index(self: &Rc<Self>, idx: usize) {
        let len = self.tabs.borrow().len();
        if idx >= len {
            return;
        }
        if len == 1 {
            self.window.close();
            return;
        }

        let removed = self.tabs.borrow_mut().remove(idx);
        let closed_uri = removed.tab.uri();
        if !self.is_private() && !closed_uri.starts_with("banyux://warning/") {
            self.closed_urls.borrow_mut().push(closed_uri);
        }
        self.tab_strip_box.remove(&removed.pill_box);
        self.tab_stack.remove(removed.tab.widget());

        let new_len = self.tabs.borrow().len();
        let cur = *self.active_index.borrow();
        let next_idx = if cur >= new_len {
            new_len.saturating_sub(1)
        } else if idx < cur {
            cur.saturating_sub(1)
        } else {
            cur
        };
        self.switch_tab(next_idx);
    }

    pub fn reopen_closed_tab(self: &Rc<Self>) {
        let maybe_uri = self.closed_urls.borrow_mut().pop();
        if let Some(uri) = maybe_uri {
            self.open_tab_uri(&uri);
        }
    }

    pub fn submit_omnibox(self: &Rc<Self>, raw: &str) {
        let cfg = self.config.borrow().clone();
        // Keep https_first=false here so BrowserTab::load_uri executes HTTPS-First tracking
        // and honors per-tab HTTP fallback exemptions consistently for omnibox navigations.
        match resolve_omnibox_input(
            raw,
            cfg.default_search_engine,
            cfg.custom_search_template.as_deref(),
            false,
        ) {
            OmniboxResolution::Navigate(url) | OmniboxResolution::Internal(url) => {
                self.navigate_active_or_open(&url);
            }
            OmniboxResolution::Blocked { reason } => {
                self.show_toast(&reason);
            }
        }
    }

    fn navigate_active_or_open(self: &Rc<Self>, url: &str) {
        if let Some(tab) = self.active_tab() {
            tab.load_uri(url);
        } else {
            self.open_tab_uri(url);
        }
    }

    fn refresh_tab_ui(&self, changed_tab_id: u64) {
        let mut active_changed = false;
        {
            let tabs = self.tabs.borrow();
            let active_idx = *self.active_index.borrow();
            for (i, slot) in tabs.iter().enumerate() {
                if slot.tab.tab_id() == changed_tab_id {
                    slot.title_lbl.set_text(&slot.tab.title());
                    slot.favicon_img
                        .set_paintable(slot.tab.favicon_paintable().as_ref());
                    slot.mute_img.set_visible(slot.tab.is_muted());
                    if i == active_idx {
                        active_changed = true;
                    }
                    break;
                }
            }
        }
        if active_changed {
            self.sync_toolbar_to_active_tab();
        }
    }

    fn sync_toolbar_to_active_tab(&self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let uri = tab.uri();
        self.back_btn.set_sensitive(tab.can_go_back());
        self.forward_btn.set_sensitive(tab.can_go_forward());

        if tab.is_loading() {
            self.reload_btn.set_icon_name("process-stop-symbolic");
            self.progress_bar
                .set_fraction(tab.progress().clamp(0.05, 1.0));
            self.progress_bar.set_visible(true);
        } else {
            self.reload_btn.set_icon_name("view-refresh-symbolic");
            self.progress_bar.set_visible(false);
        }

        self.security_icon.set_icon_name(if tab.is_https() {
            Some("channel-secure-symbolic")
        } else {
            Some("channel-insecure-symbolic")
        });

        if !self.omnibox_entry.has_focus() {
            self.omnibox_entry.set_text(&uri);
        }

        let bookmarked = self
            .session
            .borrow()
            .store()
            .is_bookmarked(&uri)
            .unwrap_or(false);
        self.star_btn.set_icon_name(if bookmarked {
            "starred-symbolic"
        } else {
            "non-starred-symbolic"
        });
    }

    fn toggle_bookmark_current(&self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let uri = tab.uri();
        if !uri.starts_with("https://") && !uri.starts_with("http://") {
            self.show_toast("Only HTTP/HTTPS web pages can be bookmarked");
            return;
        }
        let store_res = {
            let sess = self.session.borrow();
            let store = sess.store();
            if store.is_bookmarked(&uri).unwrap_or(false) {
                store.remove_bookmark(&uri).map(|_| false)
            } else {
                store.add_bookmark(&uri, &tab.title()).map(|_| true)
            }
        };
        if let Ok(added) = store_res {
            self.show_toast(if added {
                "Bookmark saved"
            } else {
                "Bookmark removed"
            });
            self.sync_toolbar_to_active_tab();
        }
    }

    fn toggle_adblock(&self) {
        let new_val = {
            let mut cfg = self.config.borrow_mut();
            cfg.adblock_enabled = !cfg.adblock_enabled;
            let _ = cfg.save_atomic(&self.paths.config_file);
            cfg.adblock_enabled
        };
        self.session.borrow().set_adblock_enabled(new_val);
        if new_val {
            self.shield_btn.add_css_class("active-shield");
            self.show_toast("Ad & Tracker Shield enabled");
        } else {
            self.shield_btn.remove_css_class("active-shield");
            self.show_toast("Ad & Tracker Shield paused");
        }
    }

    fn show_find_bar(&self) {
        self.find_revealer.set_reveal_child(true);
        self.find_entry.grab_focus();
    }

    fn hide_find_bar(&self) {
        self.find_revealer.set_reveal_child(false);
        if let Some(tab) = self.active_tab() {
            tab.clear_find();
        }
    }

    fn toggle_fullscreen(&self) {
        if self.window.is_fullscreen() {
            self.window.unfullscreen();
        } else {
            self.window.fullscreen();
        }
    }

    fn show_toast(&self, msg: &str) {
        let gen = self.toast_gen.get().wrapping_add(1);
        self.toast_gen.set(gen);
        self.status_toast.set_text(msg);
        self.status_toast.set_visible(true);
        let weak_lbl = self.status_toast.downgrade();
        let toast_gen = self.toast_gen.clone();
        glib::timeout_add_local_once(std::time::Duration::from_secs(3), move || {
            if toast_gen.get() == gen {
                if let Some(lbl) = weak_lbl.upgrade() {
                    lbl.set_visible(false);
                }
            }
        });
    }

    fn handle_bridge_action(self: &Rc<Self>, src_tab_id: u64, payload: &serde_json::Value) {
        let action = payload
            .get("action")
            .and_then(|v| v.as_str())
            .unwrap_or_default();

        match action {
            "navigate" => {
                if let Some(input) = payload.get("input").and_then(|v| v.as_str()) {
                    self.submit_omnibox(input);
                }
            }
            "remove_bookmark" => {
                if let Some(url) = payload.get("url").and_then(|v| v.as_str()) {
                    let _ = self.session.borrow().store().remove_bookmark(url);
                    self.reload_tab_if_internal(src_tab_id, "banyux://bookmarks/");
                    self.sync_toolbar_to_active_tab();
                }
            }
            "delete_history" => {
                if let Some(id) = payload.get("id").and_then(|v| v.as_i64()) {
                    let _ = self.session.borrow().store().delete_history_entry(id);
                    self.reload_tab_if_internal(src_tab_id, "banyux://history/");
                }
            }
            "clear_history" => {
                let _ = self.session.borrow().store().clear_history();
                self.reload_tab_if_internal(src_tab_id, "banyux://history/");
                self.show_toast("History cleared");
            }
            "open_downloads_dir" => {
                let dl_dir: PathBuf = self.session.borrow().downloads_dir().clone();
                crate::popovers::launch_local_path(&self.window, &dl_dir);
            }
            "save_settings" => {
                {
                    let mut cfg = self.config.borrow_mut();
                    if let Some(slug) = payload
                        .get("default_search_engine")
                        .and_then(|v| v.as_str())
                    {
                        if let Some(engine) = SearchEngineKind::from_slug(slug) {
                            cfg.default_search_engine = engine;
                        }
                    }
                    if let Some(theme_slug) = payload.get("theme").and_then(|v| v.as_str()) {
                        if let Some(theme) = ThemePreference::from_slug(theme_slug) {
                            cfg.theme = theme;
                            apply_browser_theme(theme);
                            for slot in self.tabs.borrow().iter() {
                                slot.tab.apply_theme_to_webview(theme);
                            }
                        }
                    }
                    if let Some(v) = payload.get("https_first").and_then(|v| v.as_bool()) {
                        cfg.https_first = v;
                    }
                    if let Some(v) = payload.get("adblock_enabled").and_then(|v| v.as_bool()) {
                        cfg.adblock_enabled = v;
                        self.session.borrow().set_adblock_enabled(v);
                        if v {
                            self.shield_btn.add_css_class("active-shield");
                        } else {
                            self.shield_btn.remove_css_class("active-shield");
                        }
                    }
                    if let Some(v) = payload.get("restore_session").and_then(|v| v.as_bool()) {
                        cfg.restore_session = v;
                    }
                    let _ = cfg.save_atomic(&self.paths.config_file);
                }
                self.show_toast("Settings saved");
            }
            "switch_profile" | "create_profile" => {
                if let Some(raw_name) = payload.get("profile").and_then(|v| v.as_str()) {
                    if let Some(clean) = sanitize_profile_name(raw_name) {
                        (self.on_spawn_window)(WindowLaunchOptions {
                            initial_urls: Vec::new(),
                            profile_name: Some(clean),
                            is_private: false,
                            maximize: true,
                        });
                    } else {
                        self.show_toast("Invalid profile name");
                    }
                }
            }
            "new_private_window" => {
                (self.on_spawn_window)(WindowLaunchOptions {
                    initial_urls: vec!["banyux://newtab/".to_string()],
                    profile_name: None,
                    is_private: true,
                    maximize: true,
                });
            }
            _ => {}
        }
    }

    fn reload_tab_if_internal(&self, tab_id: u64, route: &str) {
        let target = self
            .tabs
            .borrow()
            .iter()
            .find(|s| s.tab.tab_id() == tab_id)
            .map(|s| s.tab.clone());
        if let Some(tab) = target {
            tab.load_internal_page(route);
        }
    }
}
