//! Shared application state: torrent list, connection status, and discovery stats.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

/// One discovered torrent (in-memory; can be persisted to cache).
#[derive(Clone, Debug, Serialize, Deserialize)]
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

/// Discovery stats for the UI: updated by the metadata loop, read by the TUI.
#[derive(Debug)]
pub struct DiscoveryStats {
    pending: AtomicUsize,
    completed: AtomicUsize,
    received: AtomicUsize,
    evicted: AtomicUsize,
    start_secs: AtomicU64,
}

impl DiscoveryStats {
    pub fn new() -> Self {
        Self {
            pending: AtomicUsize::new(0),
            completed: AtomicUsize::new(0),
            received: AtomicUsize::new(0),
            evicted: AtomicUsize::new(0),
            start_secs: AtomicU64::new(0),
        }
    }

    pub fn set_pending(&self, n: usize) {
        self.pending.store(n, Ordering::SeqCst);
    }

    pub fn set_completed(&self, n: usize) {
        self.completed.store(n, Ordering::SeqCst);
    }

    pub fn add_received(&self, delta: usize) {
        self.received.fetch_add(delta, Ordering::SeqCst);
    }

    pub fn add_evicted(&self, delta: usize) {
        self.evicted.fetch_add(delta, Ordering::SeqCst);
    }

    pub fn set_start_secs(&self, secs: u64) {
        self.start_secs.store(secs, Ordering::SeqCst);
    }

    pub fn get_pending(&self) -> usize {
        self.pending.load(Ordering::SeqCst)
    }

    pub fn get_completed(&self) -> usize {
        self.completed.load(Ordering::SeqCst)
    }

    pub fn get_received(&self) -> usize {
        self.received.load(Ordering::SeqCst)
    }

    pub fn get_evicted(&self) -> usize {
        self.evicted.load(Ordering::SeqCst)
    }

    pub fn get_start_secs(&self) -> u64 {
        self.start_secs.load(Ordering::SeqCst)
    }
}
