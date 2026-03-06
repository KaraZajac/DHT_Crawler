# Black Widow

**v1.0.0** — A magnet spider that discovers BitTorrent info from the DHT network. Built with Rust and [ratatui](https://ratatui.rs/). No database — discovered torrents are shown in the TUI only.

## Features

- **DHT spider**: Runs a Mainline DHT node in server mode (via a [patched mainline](https://github.com/KaraZajac/mainline) fork). Receives **announcements** from the network: incoming `get_peers` and `announce_peer` requests are captured and their info hashes are added for metadata lookup. Also runs active discovery (`get_peers(random_id)`) as a fallback. Magnets are fed to [librqbit](https://crates.io/crates/librqbit) to fetch metadata.
- **TUI**: Title "Black Widow", status bar shows connection status (dot), and a **Torrents** table with columns: id, hash, name, size, date.
- **Navigation**: Arrow Up/Down to move selection; Enter opens a download menu for the selected torrent.
- **Download menu**: Copy magnet URL or save magnet to file. Uses the system clipboard (via [arboard](https://crates.io/crates/arboard)).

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

- **↑ / ↓**: Select previous/next torrent
- **Enter**: Open download menu for selected torrent
- **1**: (in menu) Copy magnet URL
- **2**: (in menu) Save magnet to file
- **Esc**: (in menu) Close menu
- **q**: Quit
