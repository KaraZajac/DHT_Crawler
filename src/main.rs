mod cache;
mod config;
mod spider;
mod state;
mod ui;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::collections::HashSet;
use std::io;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use state::{ConnectionStatus, DiscoveryStats, TorrentEntry};
use ui::App;

/// Build magnet URI; adds dn= (name) and xl= (length) when present for richer magnets.
fn magnet_uri(entry: &TorrentEntry) -> String {
    let base = format!("magnet:?xt=urn:btih:{}", entry.hash);
    let mut params = Vec::new();
    if !entry.name.trim().is_empty() {
        let encoded = url_encode_simple(entry.name.trim());
        if !encoded.is_empty() {
            params.push(format!("dn={}", encoded));
        }
    }
    if entry.length > 0 {
        params.push(format!("xl={}", entry.length));
    }
    if params.is_empty() {
        base
    } else {
        format!("{}&{}", base, params.join("&"))
    }
}

fn url_encode_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().take(200) {
        match c {
            '&' => out.push_str("%26"),
            '%' => out.push_str("%25"),
            '=' => out.push_str("%3D"),
            ' ' => out.push_str("%20"),
            '?' => out.push_str("%3F"),
            '#' => out.push_str("%23"),
            '+' => out.push_str("%2B"),
            c if c.is_ascii() && !c.is_control() => out.push(c),
            c => out.push_str(&format!("%{:02X}", c as u32)),
        }
    }
    out
}

/// Save magnet URL to a file; returns status message for the UI.
fn save_magnet_to_file(entry: &TorrentEntry) -> String {
    let magnet = magnet_uri(entry);
    let safe_name: String = entry
        .name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' })
        .take(80)
        .collect::<String>()
        .trim()
        .to_string();
    let filename = if safe_name.is_empty() {
        format!("{}.magnet", entry.hash)
    } else {
        format!("{}.magnet", safe_name.replace(' ', "_"))
    };
    let path = std::env::current_dir()
        .unwrap_or_else(|_| std::path::PathBuf::from("."))
        .join(&filename);
    match std::fs::write(&path, &magnet) {
        Ok(()) => format!("Saved to {}", filename),
        Err(e) => format!("Save failed: {}", e),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let app_config = config::load_config();

    crossterm::terminal::enable_raw_mode()?;
    let mut stdout = io::stdout();
    crossterm::execute!(stdout, crossterm::terminal::EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let cached = cache::load_cache();
    let next_id = cached
        .iter()
        .map(|e| e.id)
        .max()
        .map(|n| n + 1)
        .unwrap_or(1);
    let preloaded_hashes: HashSet<String> = cached.iter().map(|e| e.hash.clone()).collect();

    let torrents: Arc<Mutex<Vec<TorrentEntry>>> = Arc::new(Mutex::new(cached));
    let torrents_main = Arc::clone(&torrents);
    let connection = ConnectionStatus::new();
    let discovery_stats = Arc::new(DiscoveryStats::new());

    let (tx, rx) = mpsc::channel();
    let tx_dht = tx.clone();
    let conn_dht = connection.clone();
    let dht_config = spider::DhtDiscoveryConfig {
        passive: app_config.passive,
        active: app_config.active,
        find_node_interval_secs: app_config.find_node_interval_secs,
        find_node_burst_size: app_config.find_node_burst_size,
    };
    std::thread::spawn(move || spider::run_dht_thread(tx_dht, conn_dht, dht_config));

    let torrents_meta = Arc::clone(&torrents);
    let stats_meta = Arc::clone(&discovery_stats);
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        rt.block_on(spider::run_metadata_loop(
            rx,
            torrents_meta,
            next_id,
            app_config.max_concurrent_magnets,
            stats_meta,
            preloaded_hashes,
        ));
    });

    let mut app = App::new(
        Arc::clone(&torrents),
        connection.clone(),
        discovery_stats,
        app_config.max_concurrent_magnets,
        start,
    );

    let mut last_save = Instant::now();
    const SAVE_INTERVAL: Duration = Duration::from_secs(30);

    loop {
        let mut list = torrents_main.lock().unwrap().clone();
        list.sort_by_key(|e| e.id);
        terminal.draw(|frame| app.draw(frame, &list))?;

        if last_save.elapsed() >= SAVE_INTERVAL {
            cache::save_cache(&list);
            last_save = Instant::now();
        }

        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                if app.show_download_menu {
                    match key.code {
                        KeyCode::Esc => app.close_download_menu(),
                        KeyCode::Up => app.download_menu_previous(),
                        KeyCode::Down => app.download_menu_next(),
                        KeyCode::Enter => {
                            if let Some(ref e) = app.selected_for_download {
                                match app.download_menu_index {
                                    0 => {
                                        let magnet = magnet_uri(e);
                                        if let Ok(mut clip) = arboard::Clipboard::new() {
                                            let _ = clip.set_text(&magnet);
                                            app.message = "Magnet link copied.".to_string();
                                        } else {
                                            app.message = format!("Magnet: {}", magnet);
                                        }
                                    }
                                     1 => {
                                        app.message = save_magnet_to_file(e);
                                    }
                                    2 => {
                                        let magnet = magnet_uri(e);
                                        match opener::open(&magnet) {
                                            Ok(()) => app.message = "Opened in default client.".to_string(),
                                            Err(err) => app.message = format!("Open failed: {}", err),
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            app.close_download_menu();
                        }
                        KeyCode::Char('1') => {
                            if let Some(ref e) = app.selected_for_download {
                                let magnet = magnet_uri(e);
                                if let Ok(mut clip) = arboard::Clipboard::new() {
                                    let _ = clip.set_text(&magnet);
                                    app.message = "Magnet link copied.".to_string();
                                } else {
                                    app.message = format!("Magnet: {}", magnet);
                                }
                            }
                            app.close_download_menu();
                        }
                        KeyCode::Char('2') => {
                            if let Some(ref e) = app.selected_for_download {
                                app.message = save_magnet_to_file(e);
                            }
                            app.close_download_menu();
                        }
                        KeyCode::Char('3') => {
                            if let Some(ref e) = app.selected_for_download {
                                let magnet = magnet_uri(e);
                                match opener::open(&magnet) {
                                    Ok(()) => app.message = "Opened in default client.".to_string(),
                                    Err(err) => app.message = format!("Open failed: {}", err),
                                }
                            }
                            app.close_download_menu();
                        }
                        _ => {}
                    }
                    continue;
                }
                match key.code {
                    KeyCode::Char('q') => {
                        let list = torrents_main.lock().unwrap().clone();
                        cache::save_cache(&list);
                        break;
                    }
                    KeyCode::Up => app.previous_row(list.len()),
                    KeyCode::Down => app.next_row(list.len()),
                    KeyCode::Enter => app.select_for_download(&list),
                    _ => {}
                }
            }
        }
    }

    crossterm::terminal::disable_raw_mode()?;
    crossterm::execute!(terminal.backend_mut(), crossterm::terminal::LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    Ok(())
}
