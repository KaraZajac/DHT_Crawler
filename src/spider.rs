//! DHT spider: mainline DHT discovers info hashes (passive + active), librqbit fetches metadata.
//!
//! We receive announcements from the network: a [mainline] RequestFilter (patched fork) captures
//! info_hashes from incoming get_peers and announce_peer requests. Active discovery runs
//! get_peers(random_id) as a fallback.

use crate::state::{ConnectionStatus, TorrentEntry};
use chrono::Utc;
use librqbit::{AddTorrent, Session};
use mainline::{
    GetPeersRequestArguments, Dht, Id, PutRequest, PutRequestSpecific, RequestFilter,
    RequestTypeSpecific, ServerSettings,
};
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

/// RequestFilter that forwards info_hashes from incoming announcements (get_peers and announce_peer) to `tx`.
#[derive(Debug)]
struct PassiveDiscoveryFilter {
    tx: Arc<std::sync::mpsc::Sender<String>>,
}

impl Clone for PassiveDiscoveryFilter {
    fn clone(&self) -> Self {
        Self {
            tx: Arc::clone(&self.tx),
        }
    }
}

impl RequestFilter for PassiveDiscoveryFilter {
    fn allow_request(
        &self,
        request: &mainline::RequestSpecific,
        _from: std::net::SocketAddrV4,
    ) -> bool {
        let info_hash = match &request.request_type {
            RequestTypeSpecific::GetPeers(GetPeersRequestArguments { info_hash }) => info_hash,
            RequestTypeSpecific::Put(PutRequest {
                put_request_type: PutRequestSpecific::AnnouncePeer(args),
                ..
            }) => &args.info_hash,
            _ => return true,
        };
        let _ = self.tx.send(id_to_hex(info_hash));
        true
    }
}

/// Run the DHT node (mainline) in server mode with a filter that captures incoming announcements
/// (get_peers and announce_peer) and sends their info_hashes to `tx`. Also runs active discovery:
/// get_peers(random_id) for hashes that return peers. Sends all discovered hashes to `tx`.
pub fn run_dht_thread(
    tx: std::sync::mpsc::Sender<String>,
    connection: ConnectionStatus,
) {
    let tx = Arc::new(tx);
    let filter: Box<dyn RequestFilter> = Box::new(PassiveDiscoveryFilter { tx: Arc::clone(&tx) });
    let dht = match Dht::builder()
        .server_mode()
        .server_settings(ServerSettings {
            filter,
            ..ServerSettings::default()
        })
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

        // Keep rate modest (~10/sec) to avoid overloading the shared DHT network.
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
        }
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
