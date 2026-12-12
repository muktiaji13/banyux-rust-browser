// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use crate::profile_session::ProfileSession;
use gtk4::gio;
use gtk4::prelude::*;
use rustbrowser_core::config::AppPaths;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

/// Action callbacks dispatched by the hamburger menu popover back to `BrowserWindow`.
pub struct HamburgerCallbacks {
    pub on_new_tab: Box<dyn Fn()>,
    pub on_new_private: Box<dyn Fn()>,
    pub on_open_uri: Box<dyn Fn(&str)>,
    pub on_zoom_out: Box<dyn Fn()>,
    pub on_zoom_reset: Box<dyn Fn()>,
    pub on_zoom_in: Box<dyn Fn()>,
    pub on_find: Box<dyn Fn()>,
    pub on_devtools: Box<dyn Fn()>,
    pub on_fullscreen: Box<dyn Fn()>,
}

/// Container holding the hamburger menu popover and tracking iconized action rows.
pub struct HamburgerMenu {
    pub popover: gtk4::Popover,
    row_icons: Vec<gtk4::Image>,
}

impl HamburgerMenu {
    pub fn all_rows_have_icons(&self) -> bool {
        !self.row_icons.is_empty()
            && self
                .row_icons
                .iter()
                .all(|img| img.icon_name().is_some_and(|n| !n.is_empty()))
    }
}

fn build_icon_row(
    icon_name: &str,
    label_text: &str,
    shortcut: Option<&str>,
) -> (gtk4::Button, gtk4::Image) {
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);

    let label = gtk4::Label::new(Some(label_text));
    label.set_xalign(0.0);
    label.set_hexpand(true);

    row.append(&icon);
    row.append(&label);

    if let Some(sc) = shortcut {
        let sc_lbl = gtk4::Label::new(Some(sc));
        sc_lbl.add_css_class("banyux-menu-shortcut");
        row.append(&sc_lbl);
    }

    let btn = gtk4::Button::builder()
        .child(&row)
        .has_frame(false)
        .build();
    btn.add_css_class("banyux-menu-item");
    (btn, icon)
}

/// Builds the iconized Firefox-inspired BANYUX main hamburger menu popover.
pub fn build_hamburger_menu(callbacks: HamburgerCallbacks) -> HamburgerMenu {
    let cb = Rc::new(callbacks);
    let popover = gtk4::Popover::new();
    popover.add_css_class("banyux-popover");

    let list = gtk4::Box::new(gtk4::Orientation::Vertical, 3);
    list.set_width_request(255);

    let mut row_icons = Vec::new();

    macro_rules! add_action_row {
        ($icon:expr, $title:expr, $shortcut:expr, $handler:expr) => {{
            let (btn, img) = build_icon_row($icon, $title, $shortcut);
            let pop_weak = popover.downgrade();
            let cb_c = cb.clone();
            btn.connect_clicked(move |_| {
                if let Some(p) = pop_weak.upgrade() {
                    p.popdown();
                }
                ($handler)(&cb_c);
            });
            list.append(&btn);
            row_icons.push(img);
        }};
    }

    add_action_row!("tab-new-symbolic", "New Tab", Some("Ctrl+T"), |c: &Rc<
        HamburgerCallbacks,
    >| {
        (c.on_new_tab)()
    });
    add_action_row!(
        "security-high-symbolic",
        "New Private Window",
        Some("Ctrl+Shift+N"),
        |c: &Rc<HamburgerCallbacks>| (c.on_new_private)()
    );

    list.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    add_action_row!(
        "starred-symbolic",
        "Bookmarks",
        Some("Ctrl+D"),
        |c: &Rc<HamburgerCallbacks>| (c.on_open_uri)("banyux://bookmarks/")
    );
    add_action_row!(
        "document-open-recent-symbolic",
        "History",
        Some("Ctrl+H"),
        |c: &Rc<HamburgerCallbacks>| (c.on_open_uri)("banyux://history/")
    );
    add_action_row!(
        "folder-download-symbolic",
        "Downloads",
        Some("Ctrl+J"),
        |c: &Rc<HamburgerCallbacks>| (c.on_open_uri)("banyux://downloads/")
    );

    list.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    // Compact Zoom bar with symbolic icons
    let zoom_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    zoom_row.set_margin_top(2);
    zoom_row.set_margin_bottom(2);
    let zoom_icon = gtk4::Image::from_icon_name("zoom-fit-best-symbolic");
    zoom_icon.set_pixel_size(16);
    let zoom_lbl = gtk4::Label::new(Some("Zoom"));
    zoom_lbl.set_xalign(0.0);
    zoom_lbl.set_hexpand(true);

    let zoom_out_btn = gtk4::Button::from_icon_name("zoom-out-symbolic");
    zoom_out_btn.add_css_class("banyux-tool-btn");
    let zoom_reset_btn = gtk4::Button::with_label("100%");
    zoom_reset_btn.add_css_class("banyux-tool-btn");
    let zoom_in_btn = gtk4::Button::from_icon_name("zoom-in-symbolic");
    zoom_in_btn.add_css_class("banyux-tool-btn");

    let cb_out = cb.clone();
    zoom_out_btn.connect_clicked(move |_| (cb_out.on_zoom_out)());
    let cb_res = cb.clone();
    zoom_reset_btn.connect_clicked(move |_| (cb_res.on_zoom_reset)());
    let cb_in = cb.clone();
    zoom_in_btn.connect_clicked(move |_| (cb_in.on_zoom_in)());

    zoom_row.append(&zoom_icon);
    zoom_row.append(&zoom_lbl);
    zoom_row.append(&zoom_out_btn);
    zoom_row.append(&zoom_reset_btn);
    zoom_row.append(&zoom_in_btn);
    list.append(&zoom_row);
    row_icons.push(zoom_icon);

    add_action_row!(
        "edit-find-symbolic",
        "Find in Page",
        Some("Ctrl+F"),
        |c: &Rc<HamburgerCallbacks>| (c.on_find)()
    );
    add_action_row!(
        "utilities-terminal-symbolic",
        "Developer Tools",
        Some("F12"),
        |c: &Rc<HamburgerCallbacks>| (c.on_devtools)()
    );
    add_action_row!(
        "view-fullscreen-symbolic",
        "Fullscreen",
        Some("F11"),
        |c: &Rc<HamburgerCallbacks>| (c.on_fullscreen)()
    );

    list.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    add_action_row!(
        "preferences-system-symbolic",
        "Settings",
        None,
        |c: &Rc<HamburgerCallbacks>| (c.on_open_uri)("banyux://settings/")
    );
    add_action_row!(
        "help-about-symbolic",
        "About BANYUX Browser",
        None,
        |c: &Rc<HamburgerCallbacks>| (c.on_open_uri)("banyux://about/")
    );

    popover.set_child(Some(&list));
    popover.set_has_arrow(false);

    HamburgerMenu { popover, row_icons }
}

/// Populates the Bookmarks quick popover dynamically before opening.
pub fn populate_bookmarks_popover(
    popover: &gtk4::Popover,
    session: &Rc<RefCell<ProfileSession>>,
    on_open_url: Rc<dyn Fn(&str)>,
) {
    popover.add_css_class("banyux-popover");
    popover.set_has_arrow(false);

    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    root.set_width_request(300);

    let header = gtk4::Label::new(Some("Bookmarks"));
    header.set_xalign(0.0);
    header.add_css_class("banyux-tab-title");
    root.append(&header);
    root.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let bookmarks = session
        .borrow()
        .store()
        .list_bookmarks()
        .unwrap_or_default();

    if bookmarks.is_empty() {
        let empty = gtk4::Label::new(Some("No bookmarks yet. Press Ctrl+D on any page."));
        empty.add_css_class("banyux-menu-shortcut");
        empty.set_wrap(true);
        empty.set_xalign(0.0);
        empty.set_margin_top(6);
        empty.set_margin_bottom(6);
        root.append(&empty);
    } else {
        for bm in bookmarks.into_iter().take(12) {
            let (btn, _) = build_icon_row("starred-symbolic", &bm.title, None);
            let url = bm.url;
            let pop_weak = popover.downgrade();
            let open_cb = on_open_url.clone();
            btn.connect_clicked(move |_| {
                if let Some(p) = pop_weak.upgrade() {
                    p.popdown();
                }
                open_cb(&url);
            });
            root.append(&btn);
        }
    }

    root.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    let (manage_btn, _) = build_icon_row("user-bookmarks-symbolic", "Manage All Bookmarks", None);
    let pop_weak = popover.downgrade();
    manage_btn.connect_clicked(move |_| {
        if let Some(p) = pop_weak.upgrade() {
            p.popdown();
        }
        on_open_url("banyux://bookmarks/");
    });
    root.append(&manage_btn);

    popover.set_child(Some(&root));
}

/// Populates the Downloads quick popover with safe executable warning checks.
pub fn populate_downloads_popover(
    popover: &gtk4::Popover,
    session: &Rc<RefCell<ProfileSession>>,
    parent_win: &gtk4::ApplicationWindow,
    on_open_all: Rc<dyn Fn(&str)>,
) {
    popover.add_css_class("banyux-popover");
    popover.set_has_arrow(false);

    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    root.set_width_request(330);

    let header = gtk4::Label::new(Some("Downloads"));
    header.set_xalign(0.0);
    header.add_css_class("banyux-tab-title");
    root.append(&header);
    root.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let active = session.borrow().active_downloads();
    let dl_dir = session.borrow().downloads_dir().clone();

    if active.is_empty() {
        let empty = gtk4::Label::new(Some("No active downloads in this session."));
        empty.add_css_class("banyux-menu-shortcut");
        empty.set_xalign(0.0);
        empty.set_margin_top(6);
        empty.set_margin_bottom(6);
        root.append(&empty);
    } else {
        for item in active.into_iter().take(6) {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
            let icon = gtk4::Image::from_icon_name("folder-download-symbolic");
            icon.set_pixel_size(16);

            let info = gtk4::Box::new(gtk4::Orientation::Vertical, 1);
            info.set_hexpand(true);
            let name_lbl = gtk4::Label::new(Some(&item.filename));
            name_lbl.set_xalign(0.0);
            name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
            let sub = format!("{} ({} B)", item.status, item.received_bytes);
            let sub_lbl = gtk4::Label::new(Some(&sub));
            sub_lbl.set_xalign(0.0);
            sub_lbl.add_css_class("banyux-menu-shortcut");
            info.append(&name_lbl);
            info.append(&sub_lbl);

            row.append(&icon);
            row.append(&info);

            if item.status == "completed" {
                let open_btn = gtk4::Button::with_label("Open");
                open_btn.add_css_class("banyux-tool-btn");
                let dest = item.dest_path.clone();
                let is_exec = item.is_executable;
                let fname = item.filename.clone();
                let win_weak = parent_win.downgrade();
                let pop_weak = popover.downgrade();
                open_btn.connect_clicked(move |_| {
                    if let Some(p) = pop_weak.upgrade() {
                        p.popdown();
                    }
                    let Some(win_c) = win_weak.upgrade() else {
                        return;
                    };
                    if is_exec {
                        let dest_c = dest.clone();
                        let win_dialog = win_c.clone();
                        let alert = gtk4::AlertDialog::builder()
                            .message("Executable File Warning")
                            .detail(format!(
                                "'{fname}' is an executable or installer. Only open files from trusted sources."
                            ))
                            .buttons(["Cancel", "Open File"])
                            .cancel_button(0)
                            .default_button(0)
                            .modal(true)
                            .build();
                        let win_launch = win_dialog.clone();
                        alert.choose(Some(&win_dialog), gio::Cancellable::NONE, move |res| {
                            if res == Ok(1) {
                                launch_local_path(&win_launch, Path::new(&dest_c));
                            }
                        });
                    } else {
                        launch_local_path(&win_c, Path::new(&dest));
                    }
                });
                row.append(&open_btn);
            }
            root.append(&row);
        }
    }

    root.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let (folder_btn, _) = build_icon_row("folder-open-symbolic", "Open Downloads Folder", None);
    let win_folder_weak = parent_win.downgrade();
    let pop_weak = popover.downgrade();
    folder_btn.connect_clicked(move |_| {
        if let Some(p) = pop_weak.upgrade() {
            p.popdown();
        }
        if let Some(win_folder) = win_folder_weak.upgrade() {
            launch_local_path(&win_folder, &dl_dir);
        }
    });
    root.append(&folder_btn);

    let (all_btn, _) = build_icon_row("folder-download-symbolic", "All Downloads History", None);
    let pop_weak = popover.downgrade();
    all_btn.connect_clicked(move |_| {
        if let Some(p) = pop_weak.upgrade() {
            p.popdown();
        }
        on_open_all("banyux://downloads/");
    });
    root.append(&all_btn);

    popover.set_child(Some(&root));
}

/// Populates the Profiles switcher popover dynamically before opening.
pub fn populate_profiles_popover(
    popover: &gtk4::Popover,
    paths: &AppPaths,
    current_profile: &str,
    is_private: bool,
    on_switch_profile: Rc<dyn Fn(&str)>,
    on_new_private: Rc<dyn Fn()>,
    on_open_settings: Rc<dyn Fn(&str)>,
) {
    popover.add_css_class("banyux-popover");
    popover.set_has_arrow(false);

    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    root.set_width_request(250);

    let title_txt = if is_private {
        "Session: Private Window".to_string()
    } else {
        format!("Profile: {current_profile}")
    };
    let header = gtk4::Label::new(Some(&title_txt));
    header.set_xalign(0.0);
    header.add_css_class("banyux-tab-title");
    root.append(&header);
    root.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    for prof in paths.list_profiles() {
        let marker = if !is_private && prof == current_profile {
            Some("Active")
        } else {
            None
        };
        let (btn, _) = build_icon_row("avatar-default-symbolic", &prof, marker);
        let p_name = prof;
        let pop_weak = popover.downgrade();
        let sw_cb = on_switch_profile.clone();
        btn.connect_clicked(move |_| {
            if let Some(p) = pop_weak.upgrade() {
                p.popdown();
            }
            sw_cb(&p_name);
        });
        root.append(&btn);
    }

    root.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let (priv_btn, _) = build_icon_row(
        "security-high-symbolic",
        "New Private Window",
        Some("Ctrl+Shift+N"),
    );
    let pop_weak = popover.downgrade();
    priv_btn.connect_clicked(move |_| {
        if let Some(p) = pop_weak.upgrade() {
            p.popdown();
        }
        on_new_private();
    });
    root.append(&priv_btn);

    let (mgr_btn, _) = build_icon_row("preferences-system-symbolic", "Manage Profiles", None);
    let pop_weak = popover.downgrade();
    mgr_btn.connect_clicked(move |_| {
        if let Some(p) = pop_weak.upgrade() {
            p.popdown();
        }
        on_open_settings("banyux://settings/");
    });
    root.append(&mgr_btn);

    popover.set_child(Some(&root));
}

pub fn launch_local_path(win: &impl IsA<gtk4::Window>, path: &Path) {
    let file = gio::File::for_path(path);
    let launcher = gtk4::FileLauncher::new(Some(&file));
    launcher.launch(Some(win), gio::Cancellable::NONE, |_| {});
}
