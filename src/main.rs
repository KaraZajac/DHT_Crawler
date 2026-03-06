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
        let list = torrents_main.lock().unwrap().clone();
        terminal.draw(|frame| app.draw(frame, &list))?;

        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                if app.show_download_menu {
                    match key.code {
                        KeyCode::Esc => app.close_download_menu(),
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
                            app.message = "Download here: not implemented (use 1 to copy magnet).".to_string();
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
