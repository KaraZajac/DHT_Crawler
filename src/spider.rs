//! DHT spider: mainline DHT discovers info hashes, librqbit fetches metadata.
//!
//! ## Passive discovery (get_peers / announce_peer)
//! The mainline (and dht) crates support a `RequestFilter` in server mode, and internally they have
//! `RequestTypeSpecific::GetPeers(GetPeersRequestArguments { info_hash })` and
//! `PutRequestSpecific::AnnouncePeer(AnnouncePeerRequestArguments { info_hash, .. })`. Neither crate
//! re-exports `RequestTypeSpecific` (or `GetPeersRequestArguments`), so we cannot match on
//! `request.request_type` to extract info_hashes in our filter. Until those types are exported (e.g.
//! issue/PR on the crate), we use active discovery only: repeated `get_peers(random_id)` and send
//! hashes that return peers.

use crate::state::{ConnectionStatus, TorrentEntry};
use chrono::Utc;
use librqbit::{AddTorrent, Session};
use mainline::{Dht, Id};
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MAX_CONCURRENT_MAGNETS: usize = 500;
/// Bootstrap nodes to join the Mainline DHT (all point at the same global network).
const DHT_BOOTSTRAP: &[&str] = &[
    "router.bittorrent.com:6881",
    "router.utorrent.com:6881",
    "dht.transmissionbt.com:6881",
    "router.bitcomet.com:6881",
    "dht.libtorrent.org:25401",
];

fn id_to_hex(id: &Id) -> String {
    id.as_bytes()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect::<String>()
}

/// Run the DHT node (mainline) in server mode; discover info hashes by querying get_peers with random ids.
/// Sends discovered hashes (that returned peers) to `tx`.
pub fn run_dht_thread(
    tx: std::sync::mpsc::Sender<String>,
    connection: ConnectionStatus,
) {
    let dht = match Dht::builder()
        .server_mode()
        .bootstrap(DHT_BOOTSTRAP)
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

    let mut seen = HashSet::<[u8; 20]>::new();

    loop {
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

        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Run the metadata fetcher: receive hashes from channel, add to librqbit, push TorrentEntry when metadata is ready.
pub async fn run_metadata_loop(
    rx: std::sync::mpsc::Receiver<String>,
    torrents: Arc<Mutex<Vec<TorrentEntry>>>,
    mut next_id: u64,
) {
    let download_dir = std::env::temp_dir().join("blackwidow_spider");
    let _ = std::fs::create_dir_all(&download_dir);
    let session = match Session::new(download_dir).await {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Session error: {}", e);
            return;
        }
    };

    let mut pending_hashes: HashSet<String> = HashSet::new();
    let mut added_hashes: HashSet<String> = HashSet::new();

    loop {
        while pending_hashes.len() < MAX_CONCURRENT_MAGNETS {
            match rx.try_recv() {
                Ok(hash) => {
                    if pending_hashes.contains(&hash) || added_hashes.contains(&hash) {
                        continue;
                    }
                    let magnet = format!("magnet:?xt=urn:btih:{}", hash);
                    pending_hashes.insert(hash.clone());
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
        let next_id_ref: RefCell<u64> = RefCell::new(next_id);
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
                let id = *next_id_ref.borrow();
                next_id_ref.replace(id + 1);
                let entry = TorrentEntry {
                    id,
                    hash: hash.clone(),
                    name: name.chars().take(200).collect::<String>(),
                    path: String::new(),
                    length,
                    ctime: 0,
                    click: 0,
                    lastac: None,
                    date: Utc::now().date_naive(),
                };
                to_add.borrow_mut().push(entry);
            }
        });

        let new_entries = to_add.into_inner();
        next_id = *next_id_ref.borrow();
        let new_entries: Vec<_> = new_entries
            .into_iter()
            .filter(|e| !added_hashes.contains(&e.hash))
            .collect();
        for e in &new_entries {
            added_hashes.insert(e.hash.clone());
            pending_hashes.remove(&e.hash);
        }
        if !new_entries.is_empty() {
            if let Ok(mut list) = torrents.lock() {
                for e in new_entries {
                    list.push(e);
                }
            }
        }

        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}
