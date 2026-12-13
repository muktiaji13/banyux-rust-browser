// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_URL_LEN: usize = 2048;
const MAX_TITLE_LEN: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub visited_at: i64,
    pub visit_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadEntry {
    pub id: i64,
    pub url: String,
    pub dest_path: String,
    pub filename: String,
    pub status: String,
    pub received_bytes: i64,
    pub total_bytes: i64,
    pub error_message: Option<String>,
    pub updated_at: i64,
}

#[derive(Clone)]
pub struct ProfileStore {
    conn: Arc<Mutex<Connection>>,
}

impl ProfileStore {
    pub fn open(db_path: &Path) -> Result<Self, String> {
        let Some(parent) = db_path.parent() else {
            return Err("Database path missing parent".to_string());
        };
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating DB directory: {e}"))?;
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));

        if let Ok(meta) = fs::symlink_metadata(db_path) {
            if meta.file_type().is_symlink() {
                return Err("Refusing to open SQLite DB through a symbolic link".to_string());
            }
        }

        let conn = Connection::open(db_path).map_err(|e| format!("Failed opening DB: {e}"))?;
        let _ = fs::set_permissions(db_path, fs::Permissions::from_mode(0o600));

        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS bookmarks (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 url TEXT NOT NULL UNIQUE,
                 title TEXT NOT NULL,
                 created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS history (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 url TEXT NOT NULL UNIQUE,
                 title TEXT NOT NULL,
                 visited_at INTEGER NOT NULL,
                 visit_count INTEGER NOT NULL DEFAULT 1
             );
             CREATE TABLE IF NOT EXISTS downloads (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 url TEXT NOT NULL,
                 dest_path TEXT NOT NULL,
                 filename TEXT NOT NULL,
                 status TEXT NOT NULL,
                 received_bytes INTEGER NOT NULL DEFAULT 0,
                 total_bytes INTEGER NOT NULL DEFAULT 0,
                 error_message TEXT,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS session_tabs (
                 idx INTEGER PRIMARY KEY,
                 url TEXT NOT NULL,
                 is_active INTEGER NOT NULL DEFAULT 0
             );",
        )
        .map_err(|e| format!("Failed initializing schema: {e}"))?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| format!("In-memory DB failed: {e}"))?;
        conn.execute_batch(
            "CREATE TABLE bookmarks (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL UNIQUE, title TEXT NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE history (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL UNIQUE, title TEXT NOT NULL, visited_at INTEGER NOT NULL, visit_count INTEGER NOT NULL DEFAULT 1);
             CREATE TABLE downloads (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, dest_path TEXT NOT NULL, filename TEXT NOT NULL, status TEXT NOT NULL, received_bytes INTEGER NOT NULL DEFAULT 0, total_bytes INTEGER NOT NULL DEFAULT 0, error_message TEXT, updated_at INTEGER NOT NULL);
             CREATE TABLE session_tabs (idx INTEGER PRIMARY KEY, url TEXT NOT NULL, is_active INTEGER NOT NULL DEFAULT 0);",
        )
        .map_err(|e| format!("In-memory schema failed: {e}"))?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn add_bookmark(&self, url: &str, title: &str) -> Result<(), String> {
        let clean_url = clamp_str(url.trim(), MAX_URL_LEN);
        if clean_url.is_empty() {
            return Err("Empty bookmark URL".to_string());
        }
        let clean_title = clamp_str(
            if title.trim().is_empty() {
                &clean_url
            } else {
                title.trim()
            },
            MAX_TITLE_LEN,
        );
        let now = now_unix_secs();
        let conn = self
            .conn
            .lock()
            .map_err(|_| "DB lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO bookmarks (url, title, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(url) DO UPDATE SET title = excluded.title",
            params![clean_url, clean_title, now],
        )
        .map_err(|e| format!("Bookmark insert failed: {e}"))?;
        Ok(())
    }

    pub fn remove_bookmark(&self, url: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "DB lock poisoned".to_string())?;
        conn.execute("DELETE FROM bookmarks WHERE url = ?1", params![url.trim()])
            .map_err(|e| format!("Bookmark delete failed: {e}"))?;
        Ok(())
    }

    pub fn is_bookmarked(&self, url: &str) -> Result<bool, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "DB lock poisoned".to_string())?;
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM bookmarks WHERE url = ?1",
                params![url.trim()],
                |row| row.get(0),
            )
            .map_err(|e| format!("Bookmark lookup failed: {e}"))?;
        Ok(count > 0)
    }

    pub fn list_bookmarks(&self) -> Result<Vec<BookmarkEntry>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "DB lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, url, title, created_at FROM bookmarks ORDER BY created_at DESC, id DESC LIMIT 500")
            .map_err(|e| format!("Bookmark query failed: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(BookmarkEntry {
                    id: row.get(0)?,
                    url: row.get(1)?,
                    title: row.get(2)?,
                    created_at: row.get(3)?,
                })
            })
            .map_err(|e| format!("Bookmark map failed: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("Bookmark row error: {e}"))?);
        }
        Ok(out)
    }

    pub fn record_visit(&self, url: &str, title: &str) -> Result<(), String> {
        let clean_url = clamp_str(url.trim(), MAX_URL_LEN);
        if clean_url.is_empty() || clean_url.starts_with("banyux://") || clean_url == "about:blank"
        {
            return Ok(());
        }
        let clean_title = clamp_str(
            if title.trim().is_empty() {
                &clean_url
            } else {
                title.trim()
            },
            MAX_TITLE_LEN,
        );
        let now = now_unix_secs();
        let conn = self
            .conn
            .lock()
            .map_err(|_| "DB lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO history (url, title, visited_at, visit_count) VALUES (?1, ?2, ?3, 1)
             ON CONFLICT(url) DO UPDATE SET
               title = excluded.title,
               visited_at = excluded.visited_at,
               visit_count = history.visit_count + 1",
            params![clean_url, clean_title, now],
        )
        .map_err(|e| format!("History record failed: {e}"))?;
        Ok(())
    }

    pub fn list_history(&self, limit: usize) -> Result<Vec<HistoryEntry>, String> {
        let capped = limit.clamp(1, 500) as i64;
        let conn = self
            .conn
            .lock()
            .map_err(|_| "DB lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, url, title, visited_at, visit_count FROM history ORDER BY visited_at DESC, id DESC LIMIT ?1")
            .map_err(|e| format!("History query failed: {e}"))?;
        let rows = stmt
            .query_map(params![capped], |row| {
                Ok(HistoryEntry {
                    id: row.get(0)?,
                    url: row.get(1)?,
                    title: row.get(2)?,
                    visited_at: row.get(3)?,
                    visit_count: row.get(4)?,
                })
            })
            .map_err(|e| format!("History map failed: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("History row error: {e}"))?);
        }
        Ok(out)
    }

    pub fn delete_history_entry(&self, id: i64) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "DB lock poisoned".to_string())?;
        conn.execute("DELETE FROM history WHERE id = ?1", params![id])
            .map_err(|e| format!("History item delete failed: {e}"))?;
        Ok(())
    }

    pub fn clear_history(&self) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "DB lock poisoned".to_string())?;
        conn.execute("DELETE FROM history", [])
            .map_err(|e| format!("History clear failed: {e}"))?;
        Ok(())
    }

    pub fn record_download(
        &self,
        url: &str,
        dest_path: &str,
        filename: &str,
    ) -> Result<i64, String> {
        let now = now_unix_secs();
        let conn = self
            .conn
            .lock()
            .map_err(|_| "DB lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO downloads (url, dest_path, filename, status, received_bytes, total_bytes, updated_at)
             VALUES (?1, ?2, ?3, 'downloading', 0, 0, ?4)",
            params![
                clamp_str(url, MAX_URL_LEN),
                clamp_str(dest_path, 1024),
                clamp_str(filename, 256),
                now
            ],
        )
        .map_err(|e| format!("Download insert failed: {e}"))?;
        Ok(conn.last_insert_rowid())
    }

    pub fn update_download_state(
        &self,
        id: i64,
        status: &str,
        received_bytes: i64,
        total_bytes: i64,
        error_message: Option<&str>,
    ) -> Result<(), String> {
        let now = now_unix_secs();
        let conn = self
            .conn
            .lock()
            .map_err(|_| "DB lock poisoned".to_string())?;
        conn.execute(
            "UPDATE downloads
             SET status = ?1, received_bytes = ?2, total_bytes = ?3, error_message = ?4, updated_at = ?5
             WHERE id = ?6",
            params![status, received_bytes, total_bytes, error_message, now, id],
        )
        .map_err(|e| format!("Download update failed: {e}"))?;
        Ok(())
    }

    pub fn list_downloads(&self, limit: usize) -> Result<Vec<DownloadEntry>, String> {
        let capped = limit.clamp(1, 200) as i64;
        let conn = self
            .conn
            .lock()
            .map_err(|_| "DB lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, url, dest_path, filename, status, received_bytes, total_bytes, error_message, updated_at
                 FROM downloads ORDER BY updated_at DESC, id DESC LIMIT ?1",
            )
            .map_err(|e| format!("Download query failed: {e}"))?;
        let rows = stmt
            .query_map(params![capped], |row| {
                Ok(DownloadEntry {
                    id: row.get(0)?,
                    url: row.get(1)?,
                    dest_path: row.get(2)?,
                    filename: row.get(3)?,
                    status: row.get(4)?,
                    received_bytes: row.get(5)?,
                    total_bytes: row.get(6)?,
                    error_message: row.get(7)?,
                    updated_at: row.get(8)?,
                })
            })
            .map_err(|e| format!("Download map failed: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("Download row error: {e}"))?);
        }
        Ok(out)
    }

    pub fn save_session_tabs(&self, urls: &[String], active_idx: usize) -> Result<(), String> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "DB lock poisoned".to_string())?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("Session tx failed: {e}"))?;
        tx.execute("DELETE FROM session_tabs", [])
            .map_err(|e| format!("Session clear failed: {e}"))?;
        for (idx, u) in urls.iter().take(64).enumerate() {
            let clean = clamp_str(u, MAX_URL_LEN);
            if clean.is_empty() {
                continue;
            }
            let is_act = if idx == active_idx { 1i64 } else { 0i64 };
            tx.execute(
                "INSERT INTO session_tabs (idx, url, is_active) VALUES (?1, ?2, ?3)",
                params![idx as i64, clean, is_act],
            )
            .map_err(|e| format!("Session insert failed: {e}"))?;
        }
        tx.commit()
            .map_err(|e| format!("Session commit failed: {e}"))?;
        Ok(())
    }

    pub fn load_session_tabs(&self) -> Result<(Vec<String>, usize), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "DB lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare("SELECT url, is_active FROM session_tabs ORDER BY idx ASC")
            .map_err(|e| format!("Session query failed: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(|e| format!("Session map failed: {e}"))?;
        let mut urls = Vec::new();
        let mut active_idx = 0usize;
        for (i, item) in rows.enumerate() {
            let (u, is_act) = item.map_err(|e| format!("Session row error: {e}"))?;
            if is_act != 0 {
                active_idx = i;
            }
            urls.push(u);
        }
        Ok((urls, active_idx))
    }
}

fn clamp_str(raw: &str, max_bytes: usize) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_control() && ch != ' ' {
            continue;
        }
        if out.len() + ch.len_utf8() > max_bytes {
            break;
        }
        out.push(ch);
    }
    out
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
