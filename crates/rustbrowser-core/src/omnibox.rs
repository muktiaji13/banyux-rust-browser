// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use crate::config::SearchEngineKind;
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OmniboxResolution {
    Navigate(String),
    Internal(String),
    Blocked { reason: String },
}

#[derive(Debug, Default, Clone)]
pub struct HttpsUpgradeTracker {
    pending: HashSet<(u64, String)>,
    exempt: HashSet<(u64, String)>,
    tls_exceptions: HashMap<String, String>,
}

impl HttpsUpgradeTracker {
    pub fn mark_upgraded(&mut self, tab_id: u64, host: &str) {
        let key = (tab_id, host.to_ascii_lowercase());
        if !self.exempt.contains(&key) {
            self.pending.insert(key);
        }
    }

    pub fn is_pending_upgrade(&self, tab_id: u64, host: &str) -> bool {
        self.pending.contains(&(tab_id, host.to_ascii_lowercase()))
    }

    pub fn clear_pending(&mut self, tab_id: u64, host: &str) {
        self.pending.remove(&(tab_id, host.to_ascii_lowercase()));
    }

    pub fn grant_http_fallback(&mut self, tab_id: u64, host: &str) {
        let key = (tab_id, host.to_ascii_lowercase());
        self.pending.remove(&key);
        self.exempt.insert(key);
    }

    pub fn is_http_exempt(&self, tab_id: u64, host: &str) -> bool {
        self.exempt.contains(&(tab_id, host.to_ascii_lowercase()))
    }

    pub fn grant_tls_exception(&mut self, host: &str, pem_or_summary: &str) {
        self.tls_exceptions
            .insert(host.to_ascii_lowercase(), pem_or_summary.to_string());
    }

    pub fn has_tls_exception(&self, host: &str) -> bool {
        self.tls_exceptions.contains_key(&host.to_ascii_lowercase())
    }

    pub fn clear_pending_tab(&mut self, tab_id: u64) {
        self.pending.retain(|(id, _)| *id != tab_id);
    }

    pub fn clear_tab(&mut self, tab_id: u64) {
        self.pending.retain(|(id, _)| *id != tab_id);
        self.exempt.retain(|(id, _)| *id != tab_id);
    }
}

pub fn build_search_url(
    query: &str,
    engine: SearchEngineKind,
    custom_template: Option<&str>,
) -> String {
    let encoded = percent_encode_query(query.trim());
    if engine == SearchEngineKind::Custom {
        if let Some(tpl) = custom_template
            .map(str::trim)
            .filter(|t| t.contains("{query}"))
        {
            if tpl.starts_with("https://") || tpl.starts_with("http://") {
                return tpl.replace("{query}", &encoded);
            }
        }
    }
    match engine {
        SearchEngineKind::Google | SearchEngineKind::Custom => {
            format!("https://www.google.com/search?q={encoded}")
        }
        SearchEngineKind::DuckDuckGo => format!("https://duckduckgo.com/?q={encoded}"),
        SearchEngineKind::Bing => format!("https://www.bing.com/search?q={encoded}"),
        SearchEngineKind::Brave => format!("https://search.brave.com/search?q={encoded}"),
    }
}

pub fn resolve_omnibox_input(
    raw: &str,
    engine: SearchEngineKind,
    custom_template: Option<&str>,
    https_first: bool,
) -> OmniboxResolution {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return OmniboxResolution::Internal("banyux://newtab/".to_string());
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return OmniboxResolution::Blocked {
            reason: "Rejected control characters in address input".to_string(),
        };
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("javascript:")
        || lower.starts_with("vbscript:")
        || lower.starts_with("data:")
    {
        return OmniboxResolution::Blocked {
            reason: "Blocked unsafe URI scheme in address bar".to_string(),
        };
    }

    if lower.starts_with("banyux://") {
        let rest = &trimmed["banyux://".len()..];
        let page = rest
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("newtab")
            .to_ascii_lowercase();
        let canonical = match page.as_str() {
            "" | "newtab" => "banyux://newtab/".to_string(),
            "bookmarks" | "history" | "downloads" | "settings" | "about" => {
                format!("banyux://{page}/")
            }
            _ => "banyux://newtab/".to_string(),
        };
        return OmniboxResolution::Internal(canonical);
    }

    if lower == "about:blank" {
        return OmniboxResolution::Navigate("about:blank".to_string());
    }

    if lower.starts_with("mailto:") || lower.starts_with("tel:") {
        return match is_safe_external_uri(trimmed) {
            Ok(()) => OmniboxResolution::Navigate(trimmed.to_string()),
            Err(reason) => OmniboxResolution::Blocked { reason },
        };
    }

    if lower.starts_with("file://") {
        return OmniboxResolution::Navigate(trimmed.to_string());
    }

    if lower.starts_with("https://") {
        return OmniboxResolution::Navigate(trimmed.to_string());
    }

    if lower.starts_with("http://") {
        let rest = &trimmed["http://".len()..];
        let host = extract_host_from_authority(rest);
        if https_first && !host.is_empty() && !is_local_or_private_host(host) {
            return OmniboxResolution::Navigate(format!("https://{rest}"));
        }
        return OmniboxResolution::Navigate(trimmed.to_string());
    }

    if !trimmed.contains(char::is_whitespace) && looks_like_host_navigation(trimmed) {
        let host = extract_host_from_authority(trimmed);
        let scheme = if https_first && !is_local_or_private_host(host) {
            "https"
        } else {
            "http"
        };
        let suffix = if trimmed.contains('/') || trimmed.contains('?') {
            trimmed.to_string()
        } else {
            format!("{trimmed}/")
        };
        return OmniboxResolution::Navigate(format!("{scheme}://{suffix}"));
    }

    OmniboxResolution::Navigate(build_search_url(trimmed, engine, custom_template))
}

pub fn is_safe_external_uri(uri: &str) -> Result<(), String> {
    let trimmed = uri.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return Err("Rejected empty or control-character URI".to_string());
    }
    let Some((scheme_raw, payload)) = trimmed.split_once(':') else {
        return Err("Missing URI scheme".to_string());
    };
    let scheme = scheme_raw.to_ascii_lowercase();
    match scheme.as_str() {
        "https" | "http" => {
            if payload.starts_with("//") && payload.len() > 2 {
                Ok(())
            } else {
                Err("Malformed HTTP(S) URI".to_string())
            }
        }
        "mailto" | "tel" => {
            let p = payload.trim();
            if p.is_empty() || p.starts_with('-') || p.contains("--") {
                Err(format!(
                    "Rejected empty or CLI-option-prefixed payload in '{scheme}:' URI"
                ))
            } else {
                Ok(())
            }
        }
        _ => Err(format!(
            "Blocked unsupported external URI scheme '{scheme}'"
        )),
    }
}

pub fn extract_host_from_url(url: &str) -> Option<&str> {
    let (_, after_scheme) = url.split_once("://")?;
    let host = extract_host_from_authority(after_scheme);
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

pub fn is_local_or_private_host(host: &str) -> bool {
    let clean = host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    if clean.is_empty() {
        return false;
    }
    if clean == "localhost" || clean.ends_with(".localhost") || clean.ends_with(".local") {
        return true;
    }
    if let Ok(ip) = clean.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.octets()[0] == 100 && (v4.octets()[1] & 0xC0) == 0x40
            }
            IpAddr::V6(v6) => {
                v6.is_loopback()
                    || ((v6.segments()[0] & 0xfe00) == 0xfc00)
                    || ((v6.segments()[0] & 0xffc0) == 0xfe80)
            }
        };
    }
    false
}

fn extract_host_from_authority(authority_and_path: &str) -> &str {
    let auth = authority_and_path
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let auth_no_user = auth.rsplit('@').next().unwrap_or(auth);
    if auth_no_user.starts_with('[') {
        if let Some(end) = auth_no_user.find(']') {
            return &auth_no_user[1..end];
        }
    }
    auth_no_user.split(':').next().unwrap_or("")
}

fn looks_like_host_navigation(input: &str) -> bool {
    let authority = input.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return false;
    }
    let host = extract_host_from_authority(authority);
    if host.eq_ignore_ascii_case("localhost") || host.parse::<IpAddr>().is_ok() {
        return true;
    }
    if let Some((_prefix, tld)) = host.rsplit_once('.') {
        !tld.is_empty()
            && tld.len() >= 2
            && !host.starts_with('.')
            && !host.ends_with('.')
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            && tld.chars().any(|c| c.is_ascii_alphabetic())
    } else {
        false
    }
}

fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push('+'),
            other => {
                out.push('%');
                out.push(hex_upper(other >> 4));
                out.push(hex_upper(other & 0x0F));
            }
        }
    }
    out
}

fn hex_upper(v: u8) -> char {
    match v {
        0..=9 => (b'0' + v) as char,
        10..=15 => (b'A' + (v - 10)) as char,
        _ => '0',
    }
}
