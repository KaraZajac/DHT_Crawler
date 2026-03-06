# Black Widow

A magnet spider that discovers BitTorrent info from the DHT network. Built with Rust and [ratatui](https://ratatui.rs/). No database — discovered torrents are shown in the TUI only.

## Features

- **DHT spider**: Runs a Mainline DHT node (via [mainline](https://crates.io/crates/mainline)), queries random info hashes with `get_peers`, and adds magnets to a [librqbit](https://crates.io/crates/librqbit) session to fetch metadata.
- **TUI**: Title "Black Widow", status bar shows **connected** or **disconnected**, and a **Torrents** table with columns: id, hash, name, path, length, ctime, click, lastac, date.
- **Navigation**: Arrow Up/Down to move selection; Enter opens a download menu for the selected torrent.
- **Download menu**: Copy magnet link (1) or Download here (2). Copy uses the system clipboard (via [arboard](https://crates.io/crates/arboard)).

## Build and run

```bash
cargo build --release
./target/release/blackwidow
```

## Requirements

- Rust 1.70+
- A network that allows DHT (some networks block BitTorrent)

## Keys

- **↑ / ↓**: Select previous/next torrent
- **Enter**: Open download menu for selected torrent
- **1**: (in menu) Copy magnet link
- **2**: (in menu) Download here (placeholder)
- **Esc**: (in menu) Close menu
- **q**: Quit
