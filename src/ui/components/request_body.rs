use crate::app::state::SelectableRegion;
use crate::app::{App, Field, InputMode};
use crate::ui::visual_mode_border_style;
use ratatui::{
    prelude::*,
    widgets::{Block, Borders, Paragraph},
};

pub fn draw_request_body(f: &mut Frame, app: &mut App, area: Rect) {
    let mut body_border_style = visual_mode_border_style(Field::RequestBody, app);

    // Add subtle visual feedback for hover state
    if app.hovered_region == Some(SelectableRegion::RequestBody) && app.text_selection.is_none() {
        body_border_style = body_border_style.fg(Color::Cyan);
    }

    let body_title = if app.input_mode == InputMode::Editing(Field::RequestBody) {
        "Request Body (edit)"
    } else {
        "Request Body"
    };

    let title_style = visual_mode_border_style(Field::RequestBody, app);
    let body_block = Block::default()
        .title(crate::ui::title_with_mnemonic_styled(
            body_title,
            'R',
            app,
            Some(title_style),
        ))
        .borders(Borders::ALL)
        .border_style(body_border_style);

    let body = if app.input_mode == InputMode::Editing(Field::RequestBody) {
        // Split into lines and render each line with proper cursor highlighting
        let mut lines: Vec<Line> = Vec::new();
        let mut char_index = 0; // Absolute character index in the body string
        let mut cursor_rendered = false; // Track if we've rendered the cursor

        // Iterate through the body string line by line (preserve trailing empty line)
        let body_lines: Vec<&str> = app.body.split('\n').collect();
        let last_index = body_lines.len().saturating_sub(1);
        for (line_index, line_str) in body_lines.iter().enumerate() {
            let mut spans: Vec<Span> = Vec::new();

            // Process each character in this line
            for ch in line_str.chars() {
                if char_index == app.cursor_position {
                    // This character is at the cursor position - highlight it
                    if ch == ' ' {
                        spans.push(Span::styled(
                            "|",
                            Style::default().bg(Color::Yellow).fg(Color::Black),
                        ));
                    } else {
                        spans.push(Span::styled(
                            ch.to_string(),
                            Style::default().bg(Color::Yellow),
                        ));
                    }
                    cursor_rendered = true;
                } else {
                    spans.push(Span::raw(ch.to_string()));
                }
                char_index += 1;
            }

            // After processing the line content, check if cursor is at the end of this line
            // This happens when char_index == app.cursor_position (just after the last character)
            if char_index == app.cursor_position {
                spans.push(Span::styled(
                    "|",
                    Style::default().bg(Color::Yellow).fg(Color::Black),
                ));
                cursor_rendered = true;
            }

            lines.push(Line::from(spans));

            // Move past the newline character between lines
            if line_index < last_index {
                char_index += 1;
            }
        }

        // Handle empty body case (if cursor not already rendered)
        if app.body.is_empty() && !cursor_rendered {
            lines.push(Line::from(vec![Span::styled(
                "|",
                Style::default().bg(Color::Yellow).fg(Color::Black),
            )]));
            cursor_rendered = true;
        }

        // If cursor hasn't been rendered yet, it means it's on a line after the last visible line
        // (e.g., after a trailing newline)
        if !cursor_rendered && app.cursor_position == char_index {
            lines.push(Line::from(vec![Span::styled(
                "|",
                Style::default().bg(Color::Yellow).fg(Color::Black),
            )]));
        }

        Paragraph::new(lines)
    } else if let Some(ref text_selection) = app.text_selection {
        // Handle mouse-based text selection
        if text_selection.region == SelectableRegion::RequestBody && !text_selection.is_empty() {
            let mut lines: Vec<Line> = Vec::new();
            let mut char_index = 0;
            let selection_start = text_selection.start;
            let selection_end = text_selection.end;

            for line_str in app.body.lines() {
                let mut spans: Vec<Span> = Vec::new();

                for ch in line_str.chars() {
                    let in_selection = char_index >= selection_start && char_index < selection_end;
                    if in_selection {
                        spans.push(Span::styled(
                            ch.to_string(),
                            Style::default().bg(Color::Blue).fg(Color::White),
                        ));
                    } else {
                        spans.push(Span::raw(ch.to_string()));
                    }
                    char_index += 1;
                }

                // Handle selection that extends to end of line
                if char_index >= selection_start && char_index < selection_end {
                    spans.push(Span::styled(
                        " ",
                        Style::default().bg(Color::Blue).fg(Color::White),
                    ));
                }

                lines.push(Line::from(spans));
                char_index += 1; // newline
            }

            Paragraph::new(lines)
        } else {
            Paragraph::new(app.body.as_str())
        }
    } else {
        Paragraph::new(app.body.as_str())
    };

    // Store widget bounds for mouse hit testing
    app.widget_bounds.request_body_box = area;

    f.render_widget(
        body.block(body_block)
            .wrap(ratatui::widgets::Wrap { trim: false })
            .scroll((app.request_body_scroll, 0)),
        area,
    );
}
