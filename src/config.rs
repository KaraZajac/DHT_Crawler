//! Config directory and config.ini loading.
//!
//! Ensures ~/.config/dht_crawler exists and config.ini exists with defaults (passive = true, active = true).

use std::path::PathBuf;

const CONFIG_DIR_NAME: &str = "dht_crawler";
const CONFIG_FILENAME: &str = "config.ini";
const SECTION: &str = "dht_crawler";
const DEFAULT_INI: &str = "[dht_crawler]\npassive = true\nactive = true\nmax_concurrent_magnets = 500\nfind_node_interval_secs = 30\nfind_node_burst_size = 5\n";

/// Discovery mode and limits.
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub passive: bool,
    pub active: bool,
    /// Max number of metadata fetches in flight at once (config.ini: max_concurrent_magnets).
    pub max_concurrent_magnets: usize,
    /// How often to run find_node to refresh the routing table, in seconds (config.ini: find_node_interval_secs).
    pub find_node_interval_secs: u64,
    /// Number of find_node calls per refresh (config.ini: find_node_burst_size). More = faster routing table growth.
    pub find_node_burst_size: usize,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            passive: true,
            active: true,
            max_concurrent_magnets: 500,
            find_node_interval_secs: 30,
            find_node_burst_size: 5,
        }
    }
}

const MAX_CONCURRENT_MAGNETS_MIN: usize = 10;
const MAX_CONCURRENT_MAGNETS_MAX: usize = 2000;
const MAX_CONCURRENT_MAGNETS_DEFAULT: usize = 500;
const FIND_NODE_INTERVAL_SECS_MIN: u64 = 5;
const FIND_NODE_INTERVAL_SECS_MAX: u64 = 600;
const FIND_NODE_INTERVAL_SECS_DEFAULT: u64 = 30;
const FIND_NODE_BURST_SIZE_MIN: usize = 1;
const FIND_NODE_BURST_SIZE_MAX: usize = 20;
const FIND_NODE_BURST_SIZE_DEFAULT: usize = 5;

/// Returns ~/.config/dht_crawler (Unix). Uses HOME env var.
fn config_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).map(|h| {
        h.join(".config").join(CONFIG_DIR_NAME)
    })
}

/// Ensures config directory exists; creates it if not. Returns the directory path or None if HOME is not set.
fn ensure_config_dir() -> Option<PathBuf> {
    let dir = config_dir()?;
    let _ = std::fs::create_dir_all(&dir);
    Some(dir)
}

/// Ensures config.ini exists; if not, writes default content. Returns the config file path.
fn ensure_config_file() -> Option<PathBuf> {
    let dir = ensure_config_dir()?;
    let path = dir.join(CONFIG_FILENAME);
    if !path.exists() {
        let _ = std::fs::write(&path, DEFAULT_INI);
    }
    Some(path)
}

fn parse_bool(s: &str) -> bool {
    match s.trim() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => true,
    }
}

/// Load config from ~/.config/dht_crawler/config.ini. Creates dir and default file if missing.
/// On parse error or missing keys, returns default (passive=true, active=true).
pub fn load_config() -> AppConfig {
    let path = match ensure_config_file() {
        Some(p) => p,
        None => return AppConfig::default(),
    };
    let mut parser = configparser::ini::Ini::new();
    if parser.load(&path).is_err() {
        return AppConfig::default();
    }
    let passive = parser
        .get(SECTION, "passive")
        .as_ref()
        .map(|s| parse_bool(s))
        .unwrap_or(true);
    let active = parser
        .get(SECTION, "active")
        .as_ref()
        .map(|s| parse_bool(s))
        .unwrap_or(true);
    let max_concurrent_magnets = parser
        .get(SECTION, "max_concurrent_magnets")
        .as_ref()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .map(|n| n.clamp(MAX_CONCURRENT_MAGNETS_MIN, MAX_CONCURRENT_MAGNETS_MAX))
        .unwrap_or(MAX_CONCURRENT_MAGNETS_DEFAULT);
    let find_node_interval_secs = parser
        .get(SECTION, "find_node_interval_secs")
        .as_ref()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(|n| n.clamp(FIND_NODE_INTERVAL_SECS_MIN, FIND_NODE_INTERVAL_SECS_MAX))
        .unwrap_or(FIND_NODE_INTERVAL_SECS_DEFAULT);
    let find_node_burst_size = parser
        .get(SECTION, "find_node_burst_size")
        .as_ref()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .map(|n| n.clamp(FIND_NODE_BURST_SIZE_MIN, FIND_NODE_BURST_SIZE_MAX))
        .unwrap_or(FIND_NODE_BURST_SIZE_DEFAULT);
    AppConfig {
        passive,
        active,
        max_concurrent_magnets,
        find_node_interval_secs,
        find_node_burst_size,
    }
}
