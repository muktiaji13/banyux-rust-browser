// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

pub const APP_ID: &str = "org.banyux.RustBrowser";
pub const APP_NAME: &str = "BANYUX Rust Browser (Beta)";
pub const BIN_NAME: &str = "banyux-rust-browser";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    Dark,
    Light,
    System,
}

impl ThemePreference {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark Slate",
            Self::Light => "Light",
            Self::System => "System",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }

    pub fn from_slug(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SearchEngineKind {
    #[default]
    Google,
    DuckDuckGo,
    Bing,
    Brave,
    Custom,
}

impl SearchEngineKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Bing => "Bing",
            Self::Brave => "Brave Search",
            Self::Custom => "Custom",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::DuckDuckGo => "duckduckgo",
            Self::Bing => "bing",
            Self::Brave => "brave",
            Self::Custom => "custom",
        }
    }

    pub fn from_slug(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "google" => Some(Self::Google),
            "duckduckgo" => Some(Self::DuckDuckGo),
            "bing" => Some(Self::Bing),
            "brave" => Some(Self::Brave),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserConfig {
    pub theme: ThemePreference,
    pub default_search_engine: SearchEngineKind,
    pub custom_search_template: Option<String>,
    pub adblock_enabled: bool,
    pub https_first: bool,
    pub restore_session: bool,
    pub active_profile: String,
    pub home_url: String,
    pub download_dir: Option<PathBuf>,
}

impl Default for BrowserConfig {
    fn default() -> Self {
        Self {
            theme: ThemePreference::Dark,
            default_search_engine: SearchEngineKind::Google,
            custom_search_template: None,
            adblock_enabled: true,
            https_first: true,
            restore_session: true,
            active_profile: "Default".to_string(),
            home_url: "banyux://newtab/".to_string(),
            download_dir: None,
        }
    }
}

impl BrowserConfig {
    pub fn load_or_default(path: &Path) -> Self {
        let Ok(meta) = fs::symlink_metadata(path) else {
            return Self::default();
        };
        if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 512 * 1024 {
            return Self::default();
        }
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut parsed: Self = toml::from_str(&raw).unwrap_or_default();
        if sanitize_profile_name(&parsed.active_profile).is_none() {
            parsed.active_profile = "Default".to_string();
        }
        if parsed.home_url.trim().is_empty() {
            parsed.home_url = "banyux://newtab/".to_string();
        }
        parsed
    }

    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        let Some(parent) = path.parent() else {
            return Err("Config path missing parent directory".to_string());
        };
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating config dir: {e}"))?;
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));

        if let Ok(meta) = fs::symlink_metadata(path) {
            if meta.file_type().is_symlink() {
                return Err("Refusing to write config through a symbolic link".to_string());
            }
        }

        let content =
            toml::to_string_pretty(self).map_err(|e| format!("Serialize error: {e}"))?;
        let tmp_name = format!(
            ".{}.tmp.{}",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("config"),
            std::process::id()
        );
        let tmp_path = parent.join(tmp_name);
        let _ = fs::remove_file(&tmp_path);

        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&tmp_path)
            .map_err(|e| format!("Failed creating temp config: {e}"))?;
        file.write_all(content.as_bytes())
            .map_err(|e| format!("Failed writing temp config: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("Failed syncing temp config: {e}"))?;
        drop(file);

        fs::rename(&tmp_path, path).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            format!("Failed committing atomic config: {e}")
        })?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub home_dir: PathBuf,
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub profiles_dir: PathBuf,
    pub default_downloads_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve_default() -> Self {
        let home_dir = std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));

        let config_root = xdg_or(&home_dir, "XDG_CONFIG_HOME", ".config");
        let data_root = xdg_or(&home_dir, "XDG_DATA_HOME", ".local/share");
        let cache_root = xdg_or(&home_dir, "XDG_CACHE_HOME", ".cache");

        let config_dir = config_root.join("banyux-rust-browser");
        let data_dir = data_root.join("banyux-rust-browser");
        let cache_dir = cache_root.join("banyux-rust-browser");
        let profiles_dir = data_dir.join("profiles");
        let config_file = config_dir.join("config.toml");
        let default_downloads_dir = resolve_xdg_downloads(&home_dir, &config_root);

        Self {
            home_dir,
            config_dir,
            config_file,
            data_dir,
            cache_dir,
            profiles_dir,
            default_downloads_dir,
        }
    }

    pub fn from_test_root(root: &Path) -> Self {
        let config_dir = root.join("config/banyux-rust-browser");
        let data_dir = root.join("data/banyux-rust-browser");
        let cache_dir = root.join("cache/banyux-rust-browser");
        let profiles_dir = data_dir.join("profiles");
        let config_file = config_dir.join("config.toml");
        let default_downloads_dir = root.join("Downloads");
        Self {
            home_dir: root.to_path_buf(),
            config_dir,
            config_file,
            data_dir,
            cache_dir,
            profiles_dir,
            default_downloads_dir,
        }
    }

    pub fn profile_dir(&self, profile: &str) -> PathBuf {
        let clean = sanitize_profile_name(profile).unwrap_or_else(|| "Default".to_string());
        self.profiles_dir.join(clean)
    }

    pub fn profile_cache_dir(&self, profile: &str) -> PathBuf {
        let clean = sanitize_profile_name(profile).unwrap_or_else(|| "Default".to_string());
        self.cache_dir.join("profiles").join(clean)
    }

    pub fn list_profiles(&self) -> Vec<String> {
        let mut out = vec!["Default".to_string()];
        if let Ok(rd) = fs::read_dir(&self.profiles_dir) {
            for entry in rd.flatten() {
                if let Ok(ft) = entry.file_type() {
                    if ft.is_dir() {
                        if let Some(name) = entry.file_name().to_str() {
                            if name != "Default" && sanitize_profile_name(name).is_some() {
                                out.push(name.to_string());
                            }
                        }
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }
}

pub fn sanitize_profile_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 48 {
        return None;
    }
    if trimmed == "." || trimmed == ".." {
        return None;
    }
    if trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn xdg_or(home: &Path, var: &str, suffix: &str) -> PathBuf {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(suffix))
}

fn resolve_xdg_downloads(home: &Path, config_root: &Path) -> PathBuf {
    let user_dirs = config_root.join("user-dirs.dirs");
    if let Ok(raw) = fs::read_to_string(user_dirs) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("XDG_DOWNLOAD_DIR=") {
                let unquoted = rest.trim().trim_matches('"');
                if let Some(rel) = unquoted.strip_prefix("$HOME/") {
                    return home.join(rel);
                }
                if unquoted == "$HOME" {
                    return home.to_path_buf();
                }
                let p = PathBuf::from(unquoted);
                if p.is_absolute() {
                    return p;
                }
            }
        }
    }
    home.join("Downloads")
}
