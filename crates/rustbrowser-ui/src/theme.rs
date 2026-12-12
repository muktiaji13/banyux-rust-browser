// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use rustbrowser_core::config::ThemePreference;
use std::cell::RefCell;

thread_local! {
    static ACTIVE_PROVIDER: RefCell<Option<gtk4::CssProvider>> = const { RefCell::new(None) };
}

/// Returns whether dark mode is effectively active for the given preference.
pub fn resolved_is_dark(pref: ThemePreference) -> bool {
    match pref {
        ThemePreference::Dark => true,
        ThemePreference::Light => false,
        ThemePreference::System => gtk4::Settings::default()
            .map(|s| {
                if let Some(pspec) = s.find_property("gtk-interface-color-scheme") {
                    let val = s.property_value("gtk-interface-color-scheme");
                    if let Some(ec) = glib::EnumClass::with_type(pspec.value_type()) {
                        if let Ok(code) = val.get::<i32>() {
                            return ec.value(code).is_some_and(|v| v.nick() == "dark");
                        }
                    }
                }
                s.is_gtk_application_prefer_dark_theme()
            })
            .unwrap_or(true),
    }
}

fn css_for_theme(pref: ThemePreference) -> String {
    let is_light = matches!(pref, ThemePreference::Light);
    let (
        win_bg,
        chrome_bg,
        surface_bg,
        tab_hover,
        tab_active,
        border,
        omnibox_bg,
        omnibox_border,
        text_fg,
        muted_fg,
        accent,
        accent_soft,
    ) = if is_light {
        (
            "#F1F5F9",
            "#E2E8F0",
            "#FFFFFF",
            "#CBD5E1",
            "#FFFFFF",
            "#CBD5E1",
            "#FFFFFF",
            "#94A3B8",
            "#0F172A",
            "#475569",
            "#2563EB",
            "rgba(37, 99, 235, 0.14)",
        )
    } else {
        (
            "#0B1220",
            "#0F172A",
            "#111C2D",
            "#1E293B",
            "#17253B",
            "#243652",
            "#0B1220",
            "#2B4263",
            "#E2E8F0",
            "#94A3B8",
            "#2563EB",
            "rgba(37, 99, 235, 0.22)",
        )
    };

    format!(
        r#"
window.banyux-browser-window {{
  background-color: {win_bg};
  color: {text_fg};
}}

.banyux-header {{
  background-color: {chrome_bg};
  border-bottom: 1px solid {border};
  min-height: 40px;
  padding: 2px 6px 0 6px;
}}

.banyux-header.private-mode {{
  border-bottom-color: #6D28D9;
}}

.banyux-tab-strip {{
  padding: 2px 4px 0 4px;
}}

.banyux-tab {{
  background-color: transparent;
  color: {muted_fg};
  border-radius: 9px 9px 0 0;
  border: 1px solid transparent;
  border-bottom: none;
  padding: 4px 8px;
  min-height: 30px;
  transition: background-color 120ms ease;
}}

.banyux-tab button {{
  background: transparent;
  background-image: none;
  border: none;
  box-shadow: none;
  color: {muted_fg};
  padding: 0 2px;
}}

.banyux-tab label {{
  color: {muted_fg};
}}

.banyux-tab:hover {{
  background-color: {tab_hover};
  color: {text_fg};
}}

.banyux-tab:hover button,
.banyux-tab:hover label {{
  color: {text_fg};
}}

.banyux-tab.active {{
  background-color: {tab_active};
  color: {text_fg};
  border-color: {border};
  box-shadow: inset 0 2px 0 0 {accent};
}}

.banyux-tab.active button,
.banyux-tab.active label {{
  color: {text_fg};
}}

.banyux-header windowcontrols button {{
  background: transparent;
  background-image: none;
  border: none;
  box-shadow: none;
  color: {muted_fg};
  min-width: 26px;
  min-height: 26px;
  border-radius: 6px;
}}

.banyux-header windowcontrols button:hover {{
  background-color: {tab_hover};
  color: {text_fg};
}}

.banyux-tab-title {{
  font-size: 12px;
  font-weight: 500;
}}

.banyux-tab-close {{
  min-width: 20px;
  min-height: 20px;
  padding: 0;
  border-radius: 6px;
  background: transparent;
  border: none;
  color: {muted_fg};
}}

.banyux-tab-close:hover {{
  background-color: {accent_soft};
  color: {text_fg};
}}

.banyux-toolbar {{
  background-color: {surface_bg};
  border-bottom: 1px solid {border};
  padding: 5px 10px;
}}

.banyux-tool-btn,
menubutton.banyux-tool-btn > button {{
  min-width: 30px;
  min-height: 30px;
  padding: 4px 7px;
  border-radius: 8px;
  background: transparent;
  background-image: none;
  box-shadow: none;
  border: 1px solid transparent;
  color: {text_fg};
}}

.banyux-tool-btn:hover,
menubutton.banyux-tool-btn > button:hover,
menubutton.banyux-tool-btn > button:checked {{
  background-color: {tab_hover};
  color: {text_fg};
}}

.banyux-tool-btn.active-shield {{
  color: #38BDF8;
  background-color: {accent_soft};
}}

.banyux-omnibox-box {{
  background-color: {omnibox_bg};
  border: 1px solid {omnibox_border};
  border-radius: 999px;
  padding: 0 10px;
  min-height: 34px;
}}

.banyux-omnibox-box:focus-within {{
  border-color: {accent};
  box-shadow: 0 0 0 2px {accent_soft};
}}

.banyux-omnibox-entry {{
  background: transparent;
  border: none;
  box-shadow: none;
  color: {text_fg};
  font-size: 13px;
  min-height: 30px;
}}

.banyux-omnibox-entry:focus {{
  outline: none;
  box-shadow: none;
}}

.banyux-progress-bar {{
  min-height: 2px;
}}

.banyux-progress-bar trough {{
  min-height: 2px;
  background-color: transparent;
}}

.banyux-progress-bar progress {{
  min-height: 2px;
  background-color: #0EA5E9;
}}

.banyux-find-bar {{
  background-color: {surface_bg};
  border-top: 1px solid {border};
  padding: 6px 12px;
}}

popover.banyux-popover > contents {{
  background-color: {surface_bg};
  color: {text_fg};
  border: 1px solid {border};
  border-radius: 12px;
  padding: 8px;
  box-shadow: 0 10px 26px rgba(2, 6, 23, 0.45);
}}

.banyux-menu-item {{
  background: transparent;
  border: none;
  border-radius: 8px;
  padding: 7px 10px;
  color: {text_fg};
}}

.banyux-menu-item:hover {{
  background-color: {tab_hover};
}}

.banyux-menu-shortcut {{
  color: {muted_fg};
  font-size: 11px;
}}

.banyux-badge-private {{
  background-color: rgba(109, 40, 217, 0.25);
  color: #DDD6FE;
  border: 1px solid rgba(139, 92, 246, 0.45);
  border-radius: 999px;
  padding: 2px 9px;
  font-size: 11px;
  font-weight: 600;
}}

.banyux-status-toast {{
  background-color: {surface_bg};
  border: 1px solid {border};
  border-radius: 8px;
  padding: 4px 10px;
  font-size: 12px;
  color: {muted_fg};
}}

.banyux-find-bar entry {{
  background-color: {omnibox_bg};
  color: {text_fg};
  border: 1px solid {omnibox_border};
  border-radius: 8px;
}}

popover.banyux-popover separator {{
  background-color: {border};
  min-height: 1px;
  margin: 4px 0;
}}

scrollbar trough {{
  background-color: transparent;
}}

scrollbar slider {{
  background-color: {border};
  border-radius: 999px;
  min-width: 6px;
  min-height: 6px;
}}

scrollbar slider:hover {{
  background-color: {accent};
}}

tooltip, tooltip.background {{
  background-color: {surface_bg};
  color: {text_fg};
  border: 1px solid {border};
  border-radius: 8px;
}}
"#
    )
}

/// Applies or hot-swaps the BANYUX Blue / Dark Slate CSS theme on the default GDK display,
/// and syncs GTK color-scheme settings so GTK widgets and WebKit `prefers-color-scheme` match.
pub fn apply_browser_theme(pref: ThemePreference) {
    if let Some(settings) = gtk4::Settings::default() {
        if let Some(pspec) = settings.find_property("gtk-interface-color-scheme") {
            let nick = match pref {
                ThemePreference::Dark => "dark",
                ThemePreference::Light => "light",
                ThemePreference::System => "default",
            };
            if let Some(ec) = glib::EnumClass::with_type(pspec.value_type()) {
                if let Some(val) = ec.to_value_by_nick(nick) {
                    settings.set_property_from_value("gtk-interface-color-scheme", &val);
                }
            }
        } else {
            match pref {
                ThemePreference::Dark => settings.set_gtk_application_prefer_dark_theme(true),
                ThemePreference::Light => settings.set_gtk_application_prefer_dark_theme(false),
                ThemePreference::System => {
                    settings.reset_property("gtk-application-prefer-dark-theme")
                }
            }
        }
    }

    let Some(display) = gdk::Display::default() else {
        return;
    };

    let css = css_for_theme(pref);
    let provider = gtk4::CssProvider::new();
    provider.load_from_data(&css);

    ACTIVE_PROVIDER.with(|slot| {
        let mut guard = slot.borrow_mut();
        if let Some(old) = guard.take() {
            gtk4::style_context_remove_provider_for_display(&display, &old);
        }
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        *guard = Some(provider);
    });
}
