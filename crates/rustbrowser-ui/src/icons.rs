// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use gtk4::gdk;
use gtk4::glib;

/// Returns the BANYUX Rust Browser (Beta) SVG vector brand icon.
pub fn banyux_brand_svg() -> &'static str {
    include_str!("../../../resources/icons/hicolor/scalable/apps/org.banyux.RustBrowser.svg")
}

/// Returns a decoded 64x64 `gdk4::Texture` of the BANYUX Rust Browser logo.
pub fn banyux_brand_texture_64() -> Option<gdk::Texture> {
    let png_bytes = include_bytes!(
        "../../../resources/icons/hicolor/64x64/apps/org.banyux.RustBrowser.png"
    );
    let bytes = glib::Bytes::from_static(png_bytes);
    gdk::Texture::from_bytes(&bytes).ok()
}

/// Returns a decoded 16x16 `gdk4::Texture` fallback for internal `banyux://` tabs.
pub fn banyux_brand_texture_16() -> Option<gdk::Texture> {
    let png_bytes = include_bytes!(
        "../../../resources/icons/hicolor/16x16/apps/org.banyux.RustBrowser.png"
    );
    let bytes = glib::Bytes::from_static(png_bytes);
    gdk::Texture::from_bytes(&bytes).ok()
}

/// Builds a crisp fallback tab icon (`gtk4::Image`) using our embedded 16x16 logo.
pub fn build_banyux_favicon_image() -> gtk4::Image {
    let img = if let Some(tex) = banyux_brand_texture_16() {
        gtk4::Image::from_paintable(Some(&tex))
    } else {
        gtk4::Image::from_icon_name("web-browser-symbolic")
    };
    img.set_pixel_size(16);
    img
}
