//! DHT spider: mainline DHT discovers info hashes (passive + active), librqbit fetches metadata.
//!
//! How the DHT works here: we contact DHT_BOOTSTRAP nodes once at startup to get an initial
//! routing table. We do not keep re-querying bootstrap nodes (they are just the door in).
//! After that, every get_peers and find_node request uses nodes from our routing table, and
//! responses from the network add more nodes to that table. We periodically call find_node
//! to refresh and expand the routing table so we don't rely only on the initial bootstrap.

use crate::state::{ConnectionStatus, DiscoveryStats, TorrentEntry};
use chrono::Utc;
use librqbit::{AddTorrent, Session};
use mainline::{
    GetPeersRequestArguments, Dht, Id, PutRequest, PutRequestSpecific, RequestFilter,
    RequestTypeSpecific, ServerSettings,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Evict hashes that have been waiting for metadata longer than this (treat as failed), so we free slots for new ones.
const PENDING_TIMEOUT: Duration = Duration::from_secs(300); // 5 minutes

/// Controls whether to use passive discovery (incoming get_peers/announce_peer) and/or active discovery (get_peers(random_id) loop),
/// and how often to run find_node to refresh the routing table.
#[derive(Clone)]
pub struct DhtDiscoveryConfig {
    pub passive: bool,
    pub active: bool,
    /// Run find_node this often (seconds) to refresh/expand the routing table. Only used when active discovery is on.
    pub find_node_interval_secs: u64,
    /// Number of find_node calls per refresh (burst). Only used when active discovery is on.
    pub find_node_burst_size: usize,
}

/// Bootstrap nodes to join the Mainline DHT (all point at the same global network).
const DHT_BOOTSTRAP: &[&str] = &[
    "router.bittorrent.com:6881",
    "router.utorrent.com:6881",
    "dht.transmissionbt.com:6881",
    "router.bitcomet.com:6881",
    "dht.libtorrent.org:25401",
    "dht.aelitis.com:6881",
];

fn id_to_hex(id: &Id) -> String {
    id.as_bytes()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect::<String>()
}

/// Parse root-level creation date and comment from full torrent bytes (when present).
/// When metadata is from magnet/DHT, torrent_bytes may be info-only so this often returns empty.
fn parse_root_metadata(torrent_bytes: &[u8]) -> (String, String) {
    let root = match librqbit::torrent_from_bytes::<librqbit::ByteBufOwned>(torrent_bytes) {
        Ok(r) => r,
        Err(_) => return (String::new(), String::new()),
    };
    let creation_date = root
        .creation_date
        .map(|ts| {
            chrono::DateTime::from_timestamp(ts as i64, 0)
                .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_else(|| ts.to_string())
        })
        .unwrap_or_default();
    let comment = root
        .comment
        .as_ref()
        .map(|c| c.to_string())
        .unwrap_or_default();
    (creation_date, comment)
}

/// RequestFilter that optionally forwards info_hashes from incoming announcements to `tx`.
/// When `tx` is None, passive discovery is disabled (no hashes sent).
#[derive(Debug)]
struct PassiveDiscoveryFilter {
    tx: Option<Arc<std::sync::mpsc::Sender<String>>>,
}

impl Clone for PassiveDiscoveryFilter {
    fn clone(&self) -> Self {
        Self {
            tx: self.tx.clone(),
        }
    }
}

impl RequestFilter for PassiveDiscoveryFilter {
    fn allow_request(
        &self,
        request: &mainline::RequestSpecific,
        _from: std::net::SocketAddrV4,
    ) -> bool {
        let Some(ref tx) = self.tx else { return true };
        let info_hash = match &request.request_type {
            RequestTypeSpecific::GetPeers(GetPeersRequestArguments { info_hash }) => info_hash,
            RequestTypeSpecific::Put(PutRequest {
                put_request_type: PutRequestSpecific::AnnouncePeer(args),
                ..
            }) => &args.info_hash,
            _ => return true,
        };
        let _ = tx.send(id_to_hex(info_hash));
        true
    }
}

/// Run the DHT node (mainline) in server mode. If config.passive, captures incoming
/// get_peers/announce_peer and sends info_hashes to `tx`. If config.active, runs get_peers(random_id)
/// loop. Either or both can be enabled via config.
pub fn run_dht_thread(
    tx: std::sync::mpsc::Sender<String>,
    connection: ConnectionStatus,
    config: DhtDiscoveryConfig,
) {
    let tx_opt: Option<Arc<std::sync::mpsc::Sender<String>>> = if config.passive {
        Some(Arc::new(tx.clone()))
    } else {
        None
    };
    let filter: Box<dyn RequestFilter> = Box::new(PassiveDiscoveryFilter { tx: tx_opt });
    /// Timeout for get_peers/find_node so we don't block forever on unresponsive networks.
    const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
    let dht = match Dht::builder()
        .server_mode()
        .server_settings(ServerSettings {
            filter,
            ..ServerSettings::default()
        })
        .bootstrap(DHT_BOOTSTRAP)
        .request_timeout(REQUEST_TIMEOUT)
        .build()
    {
        Ok(d) => d,
        Err(e) => {
            eprintln!("DHT build error: {}", e);
            return;
        }
    };

    dht.bootstrapped();
    connection.set_connected(true);

    if !config.active {
        // Passive-only: keep thread and DHT alive so we keep receiving.
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    }

    let mut seen = HashSet::<[u8; 20]>::new();
    let find_node_interval = Duration::from_secs(config.find_node_interval_secs);
    let mut last_find_node = Instant::now();

    loop {
        if last_find_node.elapsed() >= find_node_interval {
            for _ in 0..config.find_node_burst_size {
                let _ = dht.find_node(Id::random());
            }
            last_find_node = Instant::now();
        }

        let random_id = Id::random();
        let id_bytes = *random_id.as_bytes();
        if seen.contains(&id_bytes) {
            continue;
        }
        seen.insert(id_bytes);
        if seen.len() > 50_000 {
            seen.clear();
        }

        let peers: Vec<_> = dht.get_peers(random_id).collect();
        if !peers.is_empty() {
            let hash = id_to_hex(&random_id);
            let _ = tx.send(hash);
        }

        // Keep rate modest (~10/sec) to avoid overloading the shared DHT network.
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Run the metadata fetcher: receive hashes from channel, add to librqbit, push TorrentEntry when metadata is ready.
/// Preloaded hashes (e.g. from cache) are treated as already added so we don't re-fetch their metadata.
pub async fn run_metadata_loop(
    rx: std::sync::mpsc::Receiver<String>,
    torrents: Arc<Mutex<Vec<TorrentEntry>>>,
    mut next_id: u64,
    max_concurrent_magnets: usize,
    stats: Arc<DiscoveryStats>,
    preloaded_hashes: std::collections::HashSet<String>,
) {
    let download_dir = std::env::temp_dir().join("dht_crawler_spider");
    let _ = std::fs::create_dir_all(&download_dir);
    let session = match Session::new(download_dir).await {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Session error: {}", e);
            return;
        }
    };

    stats.set_start_secs(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    );

    let mut pending_hashes: HashSet<String> = HashSet::new();
    let mut pending_since: HashMap<String, Instant> = HashMap::new();
    let mut added_hashes: HashSet<String> = preloaded_hashes;
    stats.set_completed(added_hashes.len());

    loop {
        // Evict hashes that have been pending too long (no metadata) so we free slots for new ones.
        let now = Instant::now();
        let before_retain = pending_hashes.len();
        pending_hashes.retain(|hash| {
            let keep = pending_since
                .get(hash)
                .map(|t| now.saturating_duration_since(*t) < PENDING_TIMEOUT)
                .unwrap_or(true);
            if !keep {
                pending_since.remove(hash);
            }
            keep
        });
        let evicted_timeout = before_retain.saturating_sub(pending_hashes.len());
        if evicted_timeout > 0 {
            stats.add_evicted(evicted_timeout);
        }

        // Drain channel: accept new hashes. When at cap, evict the oldest pending (discard stuck lookup) so we keep crawling.
        loop {
            match rx.try_recv() {
                Ok(hash) => {
                    if pending_hashes.contains(&hash) || added_hashes.contains(&hash) {
                        continue;
                    }
                    if pending_hashes.len() >= max_concurrent_magnets {
                        if let Some((oldest_hash, _)) = pending_since.iter().min_by_key(|(_, t)| *t) {
                            let oldest = oldest_hash.clone();
                            pending_hashes.remove(&oldest);
                            pending_since.remove(&oldest);
                            stats.add_evicted(1);
                        }
                    }
                    let magnet = format!("magnet:?xt=urn:btih:{}", hash);
                    pending_hashes.insert(hash.clone());
                    pending_since.insert(hash.clone(), Instant::now());
                    stats.add_received(1);
                    let session = Arc::clone(&session);
                    tokio::spawn(async move {
                        let _ = session.add_torrent(AddTorrent::from_url(magnet), None).await;
                    });
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
            }
        }

        let to_add: RefCell<Vec<TorrentEntry>> = RefCell::new(Vec::new());
        session.with_torrents(|iter| {
            for (_idx, tor) in iter {
                let hash = hex::encode(tor.shared.info_hash.0);
                let meta_guard = tor.metadata.load();
                let meta = match meta_guard.as_ref().map(|a| a.as_ref()) {
                    Some(m) => m,
                    None => continue,
                };
                let name = meta
                    .name
                    .clone()
                    .unwrap_or_else(|| {
                        meta.info
                            .name
                            .as_ref()
                            .map(|n: &librqbit::ByteBufOwned| n.to_string())
                            .unwrap_or_default()
                    });
                let length = meta.lengths.total_length();
                let pieces_len = meta.info.pieces.as_ref().len();
                let pieces = (pieces_len / 20) as u32; // each piece hash is 20 bytes
                let files = meta.file_infos.len();
                let (creation_date, comment) = parse_root_metadata(meta.torrent_bytes.as_ref());
                let entry = TorrentEntry {
                    id: 0, // assigned below for new entries only
                    hash: hash.clone(),
                    name: name.chars().take(200).collect::<String>(),
                    path: String::new(),
                    length,
                    date: Utc::now().date_naive(),
                    pieces,
                    files,
                    creation_date,
                    comment,
                };
                to_add.borrow_mut().push(entry);
            }
        });

        let to_add = to_add.into_inner();
        let new_entries: Vec<_> = to_add
            .into_iter()
            .filter(|e| !added_hashes.contains(&e.hash))
            .collect();
        for e in &new_entries {
            added_hashes.insert(e.hash.clone());
            pending_hashes.remove(&e.hash);
            pending_since.remove(&e.hash);
        }
        stats.set_pending(pending_hashes.len());
        stats.set_completed(added_hashes.len());
        let new_count = new_entries.len();
        if new_count > 0 {
            let start_id = next_id;
            if let Ok(mut list) = torrents.lock() {
                for (i, e) in new_entries.into_iter().enumerate() {
                    let id = start_id + i as u64;
                    list.push(TorrentEntry { id, ..e });
                }
            }
            next_id += new_count as u64;
        }

        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}
