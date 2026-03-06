# Black Widow

**v1.0.1** — A magnet spider that discovers BitTorrent info from the DHT network. Built with Rust and [ratatui](https://ratatui.rs/). No database — discovered torrents are shown in the TUI only.

## Features

- **DHT spider**: Runs a Mainline DHT node in server mode (via a [patched mainline](https://github.com/KaraZajac/mainline) fork). Receives **announcements** from the network: incoming `get_peers` and `announce_peer` requests are captured and their info hashes are added for metadata lookup. Also runs active discovery (`get_peers(random_id)`) as a fallback. Magnets are fed to [librqbit](https://crates.io/crates/librqbit) to fetch metadata.
- **TUI**: Title "Black Widow", status bar shows connection status (dot), and a **Torrents** table with columns: id, hash, name, size, date.
- **Navigation**: Arrow Up/Down to move selection; Enter opens a download menu for the selected torrent.
- **Download menu**: Shows torrent details (Name, Hash, Length, Pieces, Files, Creation Date, Comment) when available. Creation date and comment are parsed from full torrent metadata when present. Actions: **Copy magnet URL** (to clipboard via [arboard](https://crates.io/crates/arboard)), **Save magnet to file**, or **Open in BitTorrent** (opens in default client, e.g. Transmission).
- **Enriched magnets**: When copying or saving, the magnet URI includes optional `dn=` (display name) and `xl=` (exact length) so other clients get name and size before fetching metadata.

## Build and run

```bash
cargo build --release
./target/release/blackwidow
```

## Requirements

- Rust 1.70+
- A network that allows DHT (some networks block BitTorrent)
- **Optional**: Open the DHT port (e.g. UDP 6881) on your router/firewall so the node can receive incoming announcements; otherwise only active discovery is used.

## Keys

- **↑ / ↓**: Select previous/next torrent (or move selection in download menu)
- **Enter**: Open download menu for selected torrent; in menu, run the selected action
- **1**: (in menu) Copy magnet URL to clipboard
- **2**: (in menu) Save magnet to file (current directory, `.magnet` extension)
- **3**: (in menu) Open in BitTorrent (default client)
- **Esc**: (in menu) Close menu
- **q**: Quit
