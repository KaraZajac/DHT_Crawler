//! Shared application state: torrent list and connection status.

use chrono::NaiveDate;
use std::sync::atomic::{AtomicBool, Ordering};

/// One discovered torrent (in-memory only, no DB).
#[derive(Clone, Debug)]
pub struct TorrentEntry {
    pub id: u64,
    pub hash: String,
    pub name: String,
    #[allow(dead_code)]
    pub path: String,
    pub length: u64,
    pub date: NaiveDate,
    /// Number of pieces (from metadata).
    pub pieces: u32,
    /// Number of files (from metadata).
    pub files: usize,
    /// Creation date from torrent if present (e.g. "2024-01-15" or empty).
    pub creation_date: String,
    /// Comment from torrent if present.
    pub comment: String,
}

/// Shared state for the app: torrents list and DHT connection status.
#[derive(Clone)]
#[allow(dead_code)]
pub struct AppState {
    pub torrents: Vec<TorrentEntry>,
    pub connected: bool,
}

#[allow(dead_code)]
impl AppState {
    pub fn new() -> Self {
        Self {
            torrents: Vec::new(),
            connected: false,
        }
    }
}

/// Thread-safe connection status for the spider thread to update.
#[derive(Clone)]
pub struct ConnectionStatus {
    inner: std::sync::Arc<AtomicBool>,
}

impl ConnectionStatus {
    pub fn new() -> Self {
        Self {
            inner: std::sync::Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn set_connected(&self, connected: bool) {
        self.inner.store(connected, Ordering::SeqCst);
    }

    pub fn get(&self) -> bool {
        self.inner.load(Ordering::SeqCst)
    }
}
