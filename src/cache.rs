//! Persist discovered torrents to disk so they survive restarts.
//!
//! Cache file: ~/.config/dht_crawler/cache.json (same dir as config.ini).

use crate::state::TorrentEntry;
use std::path::PathBuf;

const CACHE_FILENAME: &str = "cache.json";
const CONFIG_DIR_NAME: &str = "dht_crawler";

fn cache_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).map(|h| {
        h.join(".config").join(CONFIG_DIR_NAME)
    })
}

fn cache_path() -> Option<PathBuf> {
    cache_dir().map(|d| d.join(CACHE_FILENAME))
}

/// Load cached torrents from disk. Returns empty vec if file is missing or invalid.
pub fn load_cache() -> Vec<TorrentEntry> {
    let path = match cache_path() {
        Some(p) => p,
        None => return Vec::new(),
    };
    let data = match std::fs::read_to_string(&path) {
        Ok(d) => d,
        Err(_) => return Vec::new(),
    };
    match serde_json::from_str(&data) {
        Ok(entries) => entries,
        Err(_) => Vec::new(),
    }
}

/// Save torrent list to disk. Ensures config dir exists. Ignores errors (e.g. read-only fs).
pub fn save_cache(entries: &[TorrentEntry]) {
    let dir = match cache_dir() {
        Some(d) => d,
        None => return,
    };
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(CACHE_FILENAME);
    let data = match serde_json::to_string_pretty(entries) {
        Ok(d) => d,
        Err(_) => return,
    };
    let _ = std::fs::write(path, data);
}
