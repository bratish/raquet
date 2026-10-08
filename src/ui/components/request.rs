use crate::app::state::SelectableRegion;
use crate::app::{App, Field, InputMode};
use crate::ui::{apply_dimming, should_dim_visual_elements};
use ratatui::{
    prelude::*,
    style::{Color, Style},
    widgets::{Block, Borders, Paragraph},
};

pub fn draw_request(f: &mut Frame, app: &mut App, area: Rect) {
    // Top area for URL and buttons
    let top_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(10), // Method
            Constraint::Percentage(78), // URL
            Constraint::Percentage(8),  // Go button
            Constraint::Percentage(4),  // Save button
        ])
        .split(area);

    // Store widget bounds for mouse hit testing
    app.widget_bounds.method_box = top_chunks[0];
    app.widget_bounds.url_box = top_chunks[1];
    app.widget_bounds.go_button = top_chunks[2];
    app.widget_bounds.add_button = top_chunks[3];

    // Draw top row components
    draw_method(f, app, top_chunks[0]);
    draw_url(f, app, top_chunks[1]);
    draw_send_button(f, app, top_chunks[2]);

    // Save button
    let save_button_style = if app.selected_collection.is_some() && !app.is_request_in_collection()
    {
        style_for_field(Field::SaveButton, app).fg(Color::Green)
    } else {
        style_for_field(Field::SaveButton, app)
    };

    let save_block = Block::default()
        .borders(Borders::ALL)
        .border_style(save_button_style);

    let save_button = Paragraph::new(crate::ui::title_with_mnemonic("Add→", 'A', app))
        .block(save_block)
        .style(save_button_style)
        .alignment(Alignment::Center);

    f.render_widget(save_button, top_chunks[3]);
}

fn style_for_field(field: Field, app: &App) -> Style {
    let is_active = app.active_field == field;
    let is_editing = matches!(app.input_mode, InputMode::Editing(f) if f == field);

    let mut style = Style::default();
    if is_active {
        style = style.fg(Color::Yellow);
    }
    if is_editing {
        style = style.add_modifier(Modifier::BOLD);
    }

    // Apply visual mode dimming if in command mode
    if should_dim_visual_elements(app) {
        style = apply_dimming(style);
    }

    style
}

fn draw_method(f: &mut Frame, app: &App, area: Rect) {
    let method_color = app.method.color();

    let border_style = if app.active_field == Field::Method {
        if should_dim_visual_elements(app) {
            apply_dimming(Style::default().fg(method_color))
        } else {
            Style::default().fg(method_color)
        }
    } else {
        style_for_field(Field::Method, app)
    };

    let method_title = "Method";

    let method_block = Block::default()
        .title(crate::ui::title_with_mnemonic(method_title, 'M', app))
        .borders(Borders::ALL)
        .border_style(border_style);

    let method_style = if should_dim_visual_elements(app) {
        apply_dimming(
            Style::default()
                .fg(method_color)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Style::default()
            .fg(method_color)
            .add_modifier(Modifier::BOLD)
    };

    let method = Paragraph::new(app.method.as_str())
        .block(method_block)
        .style(method_style)
        .alignment(Alignment::Center);
    f.render_widget(method, area);
}

fn draw_url(f: &mut Frame, app: &App, area: Rect) {
    let mut url_border_style = style_for_field(Field::Url, app);

    // Add subtle visual feedback for hover state
    if app.hovered_region == Some(SelectableRegion::Url) && app.text_selection.is_none() {
        url_border_style = url_border_style.fg(Color::Cyan);
    }

    let url_block = Block::default()
        .title(crate::ui::title_with_mnemonic("URL", 'U', app))
        .borders(Borders::ALL)
        .border_style(url_border_style);

    let spans = if app.input_mode == InputMode::Editing(Field::Url) {
        let mut styled_spans = Vec::new();

        if let Some(selection_start) = app.selection_start {
            let (start, end) = if selection_start <= app.cursor_position {
                (
                    selection_start.min(app.url.chars().count()),
                    app.cursor_position.min(app.url.chars().count()),
                )
            } else {
                (
                    app.cursor_position.min(app.url.chars().count()),
                    selection_start.min(app.url.chars().count()),
                )
            };

            // Before selection
            if start > 0 {
                styled_spans.push(Span::raw(crate::utils::text::slice(&app.url, 0, start)));
            }

            // Selected text
            let selection_style = if should_dim_visual_elements(app) {
                apply_dimming(Style::default().bg(Color::Gray).fg(Color::Black))
            } else {
                Style::default().bg(Color::Gray).fg(Color::Black)
            };

            styled_spans.push(Span::styled(
                crate::utils::text::slice(&app.url, start, end),
                selection_style,
            ));

            // After selection
            if end < app.url.chars().count() {
                styled_spans.push(Span::raw(crate::utils::text::slice(
                    &app.url,
                    end,
                    app.url.chars().count(),
                )));
            }
        } else {
            // No selection, just cursor
            let url_chars: Vec<char> = app.url.chars().collect();
            let pos = app.cursor_position.min(url_chars.len());

            // Text before cursor
            if pos > 0 {
                styled_spans.push(Span::raw(url_chars[..pos].iter().collect::<String>()));
            }

            // Cursor
            if pos < url_chars.len() {
                styled_spans.push(Span::styled(
                    url_chars[pos].to_string(),
                    Style::default().bg(Color::Yellow),
                ));

                // Text after cursor
                if pos + 1 < url_chars.len() {
                    styled_spans.push(Span::raw(url_chars[pos + 1..].iter().collect::<String>()));
                }
            } else {
                styled_spans.push(Span::styled(" ", Style::default().bg(Color::Yellow)));
            }
        }

        Line::from(styled_spans)
    } else if let Some(ref text_selection) = app.text_selection {
        // Handle mouse-based text selection
        if text_selection.region == SelectableRegion::Url && !text_selection.is_empty() {
            let mut styled_spans = Vec::new();
            let start = text_selection.start.min(app.url.chars().count());
            let end = text_selection.end.min(app.url.chars().count());

            // Before selection
            if start > 0 {
                styled_spans.push(Span::raw(crate::utils::text::slice(&app.url, 0, start)));
            }

            // Selected text
            let selection_style = if should_dim_visual_elements(app) {
                apply_dimming(Style::default().bg(Color::Blue).fg(Color::White))
            } else {
                Style::default().bg(Color::Blue).fg(Color::White)
            };

            styled_spans.push(Span::styled(
                crate::utils::text::slice(&app.url, start, end),
                selection_style,
            ));

            // After selection
            if end < app.url.chars().count() {
                styled_spans.push(Span::raw(crate::utils::text::slice(
                    &app.url,
                    end,
                    app.url.chars().count(),
                )));
            }

            Line::from(styled_spans)
        } else {
            Line::from(app.url.as_str())
        }
    } else {
        Line::from(app.url.as_str())
    };

    let url = Paragraph::new(spans)
        .block(url_block)
        .style(style_for_field(Field::Url, app));

    f.render_widget(url, area);
}

fn draw_send_button(f: &mut Frame, app: &App, area: Rect) {
    let border_style = style_for_field(Field::SendButton, app);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border_style);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let mut text_style = border_style;
    if app.is_loading {
        text_style = text_style
            .bg(Color::Yellow)
            .fg(Color::Black)
            .add_modifier(Modifier::BOLD);
    }

    let send_button = Paragraph::new(crate::ui::title_with_mnemonic("Go", 'G', app))
        .style(text_style)
        .alignment(Alignment::Center);
    f.render_widget(send_button, inner);
}
