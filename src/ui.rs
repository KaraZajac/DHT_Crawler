//! TUI: Black Widow layout, Torrents table, key handling, download menu.

use crate::state::{ConnectionStatus, TorrentEntry};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Cell, Clear, Paragraph, Row, Table, TableState, Wrap,
};
use ratatui::Frame;
use std::sync::{Arc, Mutex};

const TABLE_HEADER: &[&str] = &["ID", "Hash", "Name", "Path", "Length", "Ctime", "Click", "Lastac", "Date"];

pub struct App {
    #[allow(dead_code)]
    pub torrents: Arc<Mutex<Vec<TorrentEntry>>>,
    pub connection: ConnectionStatus,
    pub table_state: TableState,
    pub message: String,
    pub show_download_menu: bool,
    pub selected_for_download: Option<TorrentEntry>,
}

impl App {
    pub fn new(torrents: Arc<Mutex<Vec<TorrentEntry>>>, connection: ConnectionStatus) -> Self {
        Self {
            torrents,
            connection,
            table_state: TableState::default(),
            message: String::new(),
            show_download_menu: false,
            selected_for_download: None,
        }
    }

    pub fn next_row(&mut self, len: usize) {
        if len == 0 {
            return;
        }
        let i = self.table_state.selected().unwrap_or(0).min(len.saturating_sub(1));
        let i = (i + 1).min(len.saturating_sub(1));
        self.table_state.select(Some(i));
    }

    pub fn previous_row(&mut self, _len: usize) {
        let i = self.table_state.selected().unwrap_or(0);
        let i = i.saturating_sub(1);
        self.table_state.select(Some(i));
    }

    pub fn select_for_download(&mut self, torrents: &[TorrentEntry]) {
        if let Some(i) = self.table_state.selected() {
            if i < torrents.len() {
                self.selected_for_download = Some(torrents[i].clone());
                self.show_download_menu = true;
            }
        }
    }

    pub fn close_download_menu(&mut self) {
        self.show_download_menu = false;
        self.selected_for_download = None;
    }

    pub fn draw(&mut self, frame: &mut Frame, torrents: &[TorrentEntry]) {
        if !torrents.is_empty() && self.table_state.selected().is_none() {
            self.table_state.select(Some(0));
        }
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(5),
                Constraint::Length(3),
                Constraint::Length(1),
            ])
            .split(frame.area());

        let header_block = Block::default().borders(Borders::ALL);
        let header_inner = header_block.inner(chunks[0]);
        frame.render_widget(header_block, chunks[0]);

        let header_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Min(0),
                Constraint::Length(14),
                Constraint::Length(2),
            ])
            .split(header_inner);

        let version = env!("CARGO_PKG_VERSION");
        let title = Paragraph::new(Line::from(Span::raw(format!("Black Widow v{}", version))));
        frame.render_widget(title, header_chunks[0]);

        let connected = self.connection.get();
        let (bullet, status_text) = if connected {
            ("● ", "connected")
        } else {
            ("○ ", "disconnected")
        };
        let status_style = if connected {
            Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
        };
        let status = Paragraph::new(Line::from(vec![
            Span::styled(bullet, status_style),
            Span::styled(status_text, status_style),
        ]));
        frame.render_widget(status, header_chunks[1]);

        let rows: Vec<Row> = torrents
            .iter()
            .map(|t| {
                Row::new(vec![
                    Cell::from(t.id.to_string()),
                    Cell::from(if t.hash.len() > 12 { format!("{}..", &t.hash[..12]) } else { t.hash.clone() }),
                    Cell::from(t.name.chars().take(25).collect::<String>()),
                    Cell::from(t.path.chars().take(15).collect::<String>()),
                    Cell::from(format_size(t.length)),
                    Cell::from(t.ctime.to_string()),
                    Cell::from(t.click.to_string()),
                    Cell::from(t.lastac.map(|u| u.to_string()).unwrap_or_default()),
                    Cell::from(t.date.to_string()),
                ])
            })
            .collect();

        let widths = [
            Constraint::Length(6),
            Constraint::Length(14),
            Constraint::Length(27),
            Constraint::Length(17),
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Length(6),
            Constraint::Length(8),
            Constraint::Length(12),
        ];
        let table = Table::new(rows, widths)
            .header(
                Row::new(TABLE_HEADER.iter().map(|s| Cell::from(*s).style(Style::default().add_modifier(Modifier::BOLD))))
                    .style(Style::default()),
            )
            .block(Block::default().title(" Torrents ").borders(Borders::ALL))
            .highlight_style(Style::default().add_modifier(Modifier::REVERSED));

        frame.render_stateful_widget(table, chunks[1], &mut self.table_state);

        let status_msg: String = if !self.message.is_empty() {
            self.message.clone()
        } else if !self.connection.get() {
            "Connecting to DHT...".into()
        } else if torrents.is_empty() {
            "Connected. Searching for torrents...".into()
        } else {
            format!("Torrents: {}", torrents.len())
        };
        let status_block = Block::default()
            .title(" status ")
            .borders(Borders::ALL);
        let status_inner = status_block.inner(chunks[2]);
        frame.render_widget(status_block, chunks[2]);
        let msg = Paragraph::new(status_msg).wrap(Wrap { trim: true });
        frame.render_widget(msg, status_inner);

        let help = Paragraph::new(Line::from(vec![
            Span::raw("↑/↓: Select "),
            Span::raw("| Enter: Download menu "),
            Span::raw("| q: Quit"),
        ]));
        frame.render_widget(help, chunks[3]);

        if self.show_download_menu {
            if let Some(ref entry) = self.selected_for_download {
                draw_download_menu(frame, entry);
            }
        }
    }
}

fn format_size(n: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    if n >= GB {
        format!("{:.1}G", n as f64 / GB as f64)
    } else if n >= MB {
        format!("{:.1}M", n as f64 / MB as f64)
    } else if n >= KB {
        format!("{:.1}K", n as f64 / KB as f64)
    } else {
        n.to_string()
    }
}

fn draw_download_menu(frame: &mut Frame, entry: &TorrentEntry) {
    let area = frame.area();
    let popup = centered_rect(area, 50, 8);
    let block = Block::default()
        .title(" Download ")
        .borders(Borders::ALL)
        .style(Style::default().bg(Color::Black));
    frame.render_widget(Clear, popup);
    frame.render_widget(block, popup);

    let inner = Rect {
        x: popup.x + 1,
        y: popup.y + 1,
        width: popup.width.saturating_sub(2),
        height: popup.height.saturating_sub(2),
    };
    let _magnet = format!("magnet:?xt=urn:btih:{}", entry.hash);
    let text = vec![
        Line::from(format!("Name: {}", entry.name.chars().take(40).collect::<String>())),
        Line::from(""),
        Line::from("1. Copy magnet link (to clipboard)"),
        Line::from("2. Download here (add to session with save path)"),
        Line::from(""),
        Line::from("Esc: Close  |  1: Copy magnet  |  2: Download here"),
    ];
    let para = Paragraph::new(text).wrap(Wrap { trim: true });
    frame.render_widget(para, inner);
}

fn centered_rect(area: Rect, percent_x: u16, percent_y: u16) -> Rect {
    let w = area.width * percent_x / 100;
    let h = area.height * percent_y / 100;
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    let y = area.y + (area.height.saturating_sub(h)) / 2;
    Rect { x, y, width: w, height: h }
}
