mod spider;
mod state;
mod ui;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use state::{ConnectionStatus, TorrentEntry};
use ui::App;

/// Save magnet URL to a file; returns status message for the UI.
fn save_magnet_to_file(entry: &TorrentEntry) -> String {
    let magnet = format!("magnet:?xt=urn:btih:{}", entry.hash);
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
        Ok(()) => format!("Saved to {}", path.display()),
        Err(e) => format!("Save failed: {}", e),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    crossterm::terminal::enable_raw_mode()?;
    let mut stdout = io::stdout();
    crossterm::execute!(stdout, crossterm::terminal::EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let torrents: Arc<Mutex<Vec<TorrentEntry>>> = Arc::new(Mutex::new(Vec::new()));
    let torrents_main = Arc::clone(&torrents);
    let connection = ConnectionStatus::new();

    let (tx, rx) = mpsc::channel();
    let tx_dht = tx.clone();
    let conn_dht = connection.clone();
    std::thread::spawn(move || spider::run_dht_thread(tx_dht, conn_dht));

    let torrents_meta = Arc::clone(&torrents);
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        rt.block_on(spider::run_metadata_loop(rx, torrents_meta, 1));
    });

    let mut app = App::new(Arc::clone(&torrents), connection.clone());

    loop {
        let mut list = torrents_main.lock().unwrap().clone();
        list.sort_by_key(|e| e.id);
        terminal.draw(|frame| app.draw(frame, &list))?;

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
                                        let magnet = format!("magnet:?xt=urn:btih:{}", e.hash);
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
                                    _ => {}
                                }
                            }
                            app.close_download_menu();
                        }
                        KeyCode::Char('1') => {
                            if let Some(ref e) = app.selected_for_download {
                                let magnet = format!("magnet:?xt=urn:btih:{}", e.hash);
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
                        _ => {}
                    }
                    continue;
                }
                match key.code {
                    KeyCode::Char('q') => break,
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
