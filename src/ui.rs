//! TUI: Black Widow layout, Torrents table, key handling, download menu.

use crate::state::{ConnectionStatus, DiscoveryStats, TorrentEntry};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Cell, Clear, Paragraph, Row, Table, TableState, Wrap,
};
use ratatui::Frame;
use std::sync::{Arc, Mutex};
use std::time::Instant;

const TABLE_HEADER: &[&str] = &["ID", "Hash", "Name", "Size", "Date"];

pub struct App {
    #[allow(dead_code)]
    pub torrents: Arc<Mutex<Vec<TorrentEntry>>>,
    pub connection: ConnectionStatus,
    pub discovery_stats: Arc<DiscoveryStats>,
    pub max_concurrent_magnets: usize,
    pub start: Instant,
    pub table_state: TableState,
    pub message: String,
    pub show_download_menu: bool,
    pub selected_for_download: Option<TorrentEntry>,
    /// Index of selected option in download menu (0 = Copy, 1 = Save to file, 2 = Open in BitTorrent).
    pub download_menu_index: usize,
}

impl App {
    pub fn new(
        torrents: Arc<Mutex<Vec<TorrentEntry>>>,
        connection: ConnectionStatus,
        discovery_stats: Arc<DiscoveryStats>,
        max_concurrent_magnets: usize,
        start: Instant,
    ) -> Self {
        Self {
            torrents,
            connection,
            discovery_stats,
            max_concurrent_magnets,
            start,
            table_state: TableState::default(),
            message: String::new(),
            show_download_menu: false,
            selected_for_download: None,
            download_menu_index: 0,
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
                self.download_menu_index = 0;
            }
        }
    }

    pub fn close_download_menu(&mut self) {
        self.show_download_menu = false;
        self.selected_for_download = None;
    }

    pub fn download_menu_next(&mut self) {
        self.download_menu_index = (self.download_menu_index + 1).min(2);
    }

    pub fn download_menu_previous(&mut self) {
        self.download_menu_index = self.download_menu_index.saturating_sub(1);
    }

    pub fn draw(&mut self, frame: &mut Frame, torrents: &[TorrentEntry]) {
        if !torrents.is_empty() && self.table_state.selected().is_none() {
            self.table_state.select(Some(0));
        }
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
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
                Constraint::Length(10),
            ])
            .split(header_inner);

        let version = env!("CARGO_PKG_VERSION");
        let title = Paragraph::new(Line::from(vec![
            Span::styled("Black Widow", Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)),
            Span::styled(format!(" v{}", version), Style::default().fg(Color::DarkGray)),
        ]));
        frame.render_widget(title, header_chunks[0]);

        let elapsed = self.start.elapsed();
        let total_mins = elapsed.as_secs() / 60;
        let hours = total_mins / 60;
        let mins = total_mins % 60;
        let runtime = format!("{}:{:02}", hours, mins);
        let connected = self.connection.get();
        let bullet = if connected { "●" } else { "○" };
        let status_style = if connected {
            Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
        };
        let status = Paragraph::new(Line::from(vec![
            Span::styled(runtime, Style::default().fg(Color::DarkGray)),
            Span::raw(" "),
            Span::styled(bullet, status_style),
        ]));
        frame.render_widget(status, header_chunks[1]);

        let s = &self.discovery_stats;
        let received = s.get_received();
        let start = s.get_start_secs();
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let elapsed_secs = now_secs.saturating_sub(start);
        let rate_str = if start == 0 || elapsed_secs < 60 {
            String::new()
        } else {
            let rate = received as f64 / (elapsed_secs as f64 / 60.0);
            format!(" ({:.1}/min)", rate)
        };
        let stats_block = Block::default()
            .title(Span::styled(" discovery ", Style::default().fg(Color::Cyan)))
            .borders(Borders::ALL);
        let stats_inner = stats_block.inner(chunks[1]);
        frame.render_widget(stats_block, chunks[1]);
        let stats_line = Line::from(vec![
            Span::styled("Pending: ", Style::default().fg(Color::Blue)),
            Span::styled(
                format!("{}/{}", s.get_pending(), self.max_concurrent_magnets),
                Style::default().fg(Color::Blue).add_modifier(Modifier::BOLD),
            ),
            Span::raw(" | "),
            Span::styled("Completed: ", Style::default().fg(Color::Green)),
            Span::styled(
                s.get_completed().to_string(),
                Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
            ),
            Span::raw(" | "),
            Span::styled("From DHT: ", Style::default().fg(Color::Cyan)),
            Span::styled(
                format!("{}{}", received, rate_str),
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
            Span::raw(" | "),
            Span::styled("Evicted: ", Style::default().fg(Color::Yellow)),
            Span::styled(
                s.get_evicted().to_string(),
                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            ),
        ]);
        let stats_para = Paragraph::new(stats_line);
        frame.render_widget(stats_para, stats_inner);

        let rows: Vec<Row> = torrents
            .iter()
            .map(|t| {
                let hash_short = if t.hash.len() > 6 { &t.hash[..6] } else { t.hash.as_str() };
                Row::new(vec![
                    Cell::from(t.id.to_string()),
                    Cell::from(hash_short),
                    Cell::from(t.name.chars().take(76).collect::<String>()),
                    Cell::from(format_size(t.length)),
                    Cell::from(t.date.to_string()),
                ])
            })
            .collect();

        let widths = [
            Constraint::Length(6),
            Constraint::Length(8),
            Constraint::Length(76),
            Constraint::Length(10),
            Constraint::Length(12),
        ];
        let table = Table::new(rows, widths)
            .header(
                Row::new(TABLE_HEADER.iter().map(|s| {
                    Cell::from(*s).style(
                        Style::default()
                            .fg(Color::Magenta)
                            .add_modifier(Modifier::BOLD),
                    )
                }))
                .style(Style::default()),
            )
            .block(
                Block::default()
                    .title(Span::styled(" Torrents ", Style::default().fg(Color::Magenta)))
                    .borders(Borders::ALL),
            )
            .highlight_style(Style::default().add_modifier(Modifier::REVERSED));

        frame.render_stateful_widget(table, chunks[2], &mut self.table_state);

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
            .title(Span::styled(" status ", Style::default().fg(Color::Green)))
            .borders(Borders::ALL);
        let status_inner = status_block.inner(chunks[3]);
        frame.render_widget(status_block, chunks[3]);
        let msg_style = if self.connection.get() && !torrents.is_empty() {
            Style::default().fg(Color::Green)
        } else {
            Style::default()
        };
        let msg = Paragraph::new(Line::from(Span::styled(status_msg, msg_style))).wrap(Wrap { trim: true });
        frame.render_widget(msg, status_inner);

        let help = Paragraph::new(Line::from(vec![
            Span::styled("↑/↓: Select ", Style::default().fg(Color::DarkGray)),
            Span::styled("| Enter: Download menu ", Style::default().fg(Color::DarkGray)),
            Span::styled("| q: Quit", Style::default().fg(Color::DarkGray)),
        ]));
        frame.render_widget(help, chunks[4]);

        if self.show_download_menu {
            if let Some(ref entry) = self.selected_for_download {
                draw_download_menu(frame, entry, self.download_menu_index);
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

fn draw_download_menu(frame: &mut Frame, entry: &TorrentEntry, selected_index: usize) {
    let area = frame.area();
    let popup = centered_rect(area, 70, 20);
    let block = Block::default()
        .title(Span::styled(" Download ", Style::default().fg(Color::Yellow)))
        .borders(Borders::ALL);
    frame.render_widget(Clear, popup);
    frame.render_widget(block, popup);

    let inner = Rect {
        x: popup.x + 1,
        y: popup.y + 1,
        width: popup.width.saturating_sub(2),
        height: popup.height.saturating_sub(2),
    };
    let w = inner.width as usize;
    let truncate = |s: &str, max: usize| -> String {
        let s = s.trim();
        if s.is_empty() { "—".into() } else { s.chars().take(max).collect::<String>() }
    };
    let name_val = truncate(&entry.name, w.saturating_sub(8));
    let hash_val = if entry.hash.len() > w.saturating_sub(8) {
        format!("{}...", &entry.hash[..w.saturating_sub(11)])
    } else {
        entry.hash.clone()
    };
    let creation = if entry.creation_date.is_empty() { "—" } else { entry.creation_date.trim() };
    let comment_val = truncate(&entry.comment, w.saturating_sub(12));

    let label = |s: &str| Span::styled(format!("{}: ", s), Style::default().fg(Color::Cyan));
    let mut lines = vec![
        Line::from(vec![label("Name"), Span::raw(name_val)]),
        Line::from(vec![label("Hash"), Span::raw(hash_val)]),
        Line::from(vec![
            label("Length"),
            Span::styled(format_size(entry.length), Style::default().fg(Color::Green)),
        ]),
        Line::from(vec![label("Pieces"), Span::raw(entry.pieces.to_string())]),
        Line::from(vec![label("Files"), Span::raw(entry.files.to_string())]),
        Line::from(vec![label("Creation Date"), Span::raw(creation.to_string())]),
        Line::from(vec![label("Comment"), Span::raw(comment_val)]),
        Line::from(""),
    ];
    let options = ["Copy magnet URL", "Save magnet to file", "Open in BitTorrent"];
    let row_width = inner.width as usize;
    for (i, label) in options.iter().enumerate() {
        let is_selected = i == selected_index;
        let cursor = if is_selected { "> " } else { "  " };
        let padding = row_width.saturating_sub(cursor.len() + label.len());
        let full_row = format!("{}{}{}", cursor, label, " ".repeat(padding));
        let style = if is_selected {
            Style::default().add_modifier(Modifier::REVERSED)
        } else {
            Style::default()
        };
        lines.push(Line::from(Span::styled(full_row, style)));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "↑/↓ Select  Enter Run  Esc Close",
        Style::default().fg(Color::DarkGray),
    )));
    let para = Paragraph::new(lines).wrap(Wrap { trim: true });
    frame.render_widget(para, inner);
}

fn centered_rect(area: Rect, percent_x: u16, percent_y: u16) -> Rect {
    let w = area.width * percent_x / 100;
    let h = area.height * percent_y / 100;
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    let y = area.y + (area.height.saturating_sub(h)) / 2;
    Rect { x, y, width: w, height: h }
}
