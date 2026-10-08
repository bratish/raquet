use crate::app::{App, HistoryDetailFocus};
use crate::ui::{
    visual_mode_border_style, visual_mode_focus_style, visual_mode_primary_text_style,
};
use jiff::tz::TimeZone;
use ratatui::{
    prelude::*,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table, TableState},
};

pub fn draw_history(f: &mut Frame, app: &mut App, area: Rect) {
    if app.history_detail_visible {
        draw_history_detail(f, app, area);
    } else {
        draw_history_list(f, app, area);
    }
}

fn draw_history_list(f: &mut Frame, app: &mut App, area: Rect) {
    let history_block = Block::default()
        .title("History (↑↓ navigate, Enter for details, Esc to close)")
        .borders(Borders::ALL)
        .border_style(visual_mode_border_style(crate::app::Field::History, app));

    // Get entries in reverse order (most recent first)
    let entries = app.history.get_entries();
    let mut reversed_entries: Vec<_> = entries.iter().collect();
    reversed_entries.reverse();

    let time_zone = TimeZone::system();
    // Create table rows
    let rows: Vec<Row> = reversed_entries
        .iter()
        .enumerate()
        .map(|(idx, entry)| {
            let is_selected = idx == app.history_selected_index;

            // Status column with color coding
            let status = entry
                .response
                .as_ref()
                .and_then(|r| r.status)
                .map(|s| s.to_string())
                .unwrap_or_else(|| "---".to_string());

            let status_style = if status.starts_with('2') {
                Style::default().fg(Color::Green)
            } else if status.starts_with('3') {
                Style::default().fg(Color::Yellow)
            } else if status.starts_with('4') {
                Style::default().fg(Color::Magenta)
            } else if status.starts_with('5') {
                Style::default().fg(Color::Red)
            } else {
                Style::default().fg(Color::DarkGray)
            };

            // Date/time column (convert UTC to local time)
            let time_str = crate::utils::timestamp::format_history(entry.timestamp, &time_zone);

            // Method column with color coding
            let method_style = match entry.request.method.as_str() {
                "GET" => Style::default().fg(Color::Green),
                "POST" => Style::default().fg(Color::Cyan),
                "PUT" => Style::default().fg(Color::Magenta),
                "PATCH" => Style::default().fg(Color::Magenta),
                "DELETE" => Style::default().fg(Color::Yellow),
                _ => Style::default(),
            };

            // Duration column
            let duration = entry
                .response
                .as_ref()
                .map(|r| format!("{}ms", r.time_ms))
                .unwrap_or_else(|| "---".to_string());

            // Apply selection highlight
            let base_style = if is_selected {
                visual_mode_focus_style(app).add_modifier(Modifier::BOLD)
            } else {
                visual_mode_primary_text_style(app)
            };

            Row::new(vec![
                Cell::from(Span::styled(status, status_style)),
                Cell::from(Span::styled(time_str, base_style)),
                Cell::from(Span::styled(duration, base_style)),
                Cell::from(Span::styled(&entry.request.method, method_style)),
                Cell::from(Span::styled(&entry.request.url, base_style)),
            ])
        })
        .collect();

    let widths = [
        Constraint::Length(6),      // Status
        Constraint::Length(20),     // Date/Time
        Constraint::Length(10),     // Duration
        Constraint::Length(8),      // Method
        Constraint::Percentage(55), // URL
    ];

    let table = Table::new(rows, widths)
        .block(history_block)
        .header(
            Row::new(vec!["Status", "Date/Time", "Duration", "Method", "URL"])
                .style(visual_mode_focus_style(app).add_modifier(Modifier::BOLD))
                .bottom_margin(1),
        )
        .column_spacing(1)
        .row_highlight_style(visual_mode_focus_style(app).add_modifier(Modifier::REVERSED))
        .highlight_spacing(ratatui::widgets::HighlightSpacing::Always);

    let mut state = TableState::default().with_selected(Some(app.history_selected_index));
    f.render_stateful_widget(table, area, &mut state);
}

fn draw_history_detail(f: &mut Frame, app: &mut App, area: Rect) {
    // Draw the detail view with Cancel/Use buttons
    let entries = app.history.get_entries();
    let mut reversed_entries: Vec<_> = entries.iter().collect();
    reversed_entries.reverse();

    if let Some(entry) = reversed_entries.get(app.history_selected_index) {
        // Create main layout
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(0),    // Details content
                Constraint::Length(3), // Buttons
            ])
            .split(area);

        // Create details block
        let details_block = Block::default()
            .title(format!(
                "Request Details - {} {}",
                entry.request.method, entry.request.url
            ))
            .borders(Borders::ALL)
            .border_style(visual_mode_border_style(crate::app::Field::History, app));

        // Format details content
        let mut details_text = vec![
            Line::from(vec![
                Span::styled("URL: ", visual_mode_focus_style(app)),
                Span::raw(&entry.request.url),
            ]),
            Line::from(vec![
                Span::styled("Method: ", visual_mode_focus_style(app)),
                Span::raw(&entry.request.method),
            ]),
            Line::from(""),
            Line::from(Span::styled("Headers:", visual_mode_focus_style(app))),
        ];

        // Add headers
        for (key, value) in &entry.request.headers {
            details_text.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(key, visual_mode_primary_text_style(app)),
                Span::raw(": "),
                Span::raw(value),
            ]));
        }

        // Add body if present
        if let Some(body) = &entry.request.body {
            details_text.push(Line::from(""));
            details_text.push(Line::from(Span::styled(
                "Body:",
                visual_mode_focus_style(app),
            )));
            // Limit body display to first 10 lines
            for line in body.lines().take(10) {
                details_text.push(Line::from(format!("  {}", line)));
            }
            if body.lines().count() > 10 {
                details_text.push(Line::from("  ..."));
            }
        }

        // Add response info if present
        if let Some(response) = &entry.response {
            details_text.push(Line::from(""));
            details_text.push(Line::from(Span::styled(
                "Response:",
                visual_mode_focus_style(app),
            )));
            if let Some(status) = response.status {
                details_text.push(Line::from(vec![
                    Span::raw("  Status: "),
                    Span::styled(
                        format!(
                            "{} {}",
                            status,
                            response.status_text.as_ref().unwrap_or(&String::new())
                        ),
                        if (200..300).contains(&status) {
                            Style::default().fg(Color::Green)
                        } else if status >= 400 {
                            Style::default().fg(Color::Red)
                        } else {
                            Style::default().fg(Color::Yellow)
                        },
                    ),
                ]));
            }
            details_text.push(Line::from(format!("  Time: {}ms", response.time_ms)));
            details_text.push(Line::from(format!("  Size: {} bytes", response.size_bytes)));
        }

        let details_paragraph = Paragraph::new(details_text)
            .block(details_block)
            .wrap(ratatui::widgets::Wrap { trim: true });

        f.render_widget(details_paragraph, chunks[0]);

        // Draw buttons
        let button_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(chunks[1]);

        // Cancel button
        let cancel_style = if app.history_detail_focus == HistoryDetailFocus::Cancel {
            visual_mode_focus_style(app).add_modifier(Modifier::REVERSED)
        } else {
            visual_mode_primary_text_style(app)
        };

        let cancel_button = Paragraph::new("Cancel")
            .block(Block::default().borders(Borders::ALL))
            .style(cancel_style)
            .alignment(Alignment::Center);

        f.render_widget(cancel_button, button_chunks[0]);

        // Use button
        let use_style = if app.history_detail_focus == HistoryDetailFocus::Use {
            visual_mode_focus_style(app).add_modifier(Modifier::REVERSED)
        } else {
            visual_mode_primary_text_style(app)
        };

        let use_button = Paragraph::new("Use")
            .block(Block::default().borders(Borders::ALL))
            .style(use_style)
            .alignment(Alignment::Center);

        f.render_widget(use_button, button_chunks[1]);
    }
}
