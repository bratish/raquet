use crate::app::{App, Field, HeaderEditState};
use crate::ui::visual_mode_border_style;
use crate::utils::text::TextEdit;
use ratatui::{
    prelude::*,
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Paragraph},
};

pub fn draw_headers(f: &mut Frame, app: &mut App, area: Rect) {
    let title_style = visual_mode_border_style(Field::Headers, app);
    let header_block = Block::default()
        .title(crate::ui::title_with_mnemonic_styled(
            "Request Header",
            'H',
            app,
            Some(title_style),
        ))
        .borders(Borders::ALL)
        .border_style(title_style);

    let ordered_headers = app.get_ordered_headers();
    let mut lines: Vec<Line> = ordered_headers
        .iter()
        .enumerate()
        .map(|(i, (key, value))| {
            let checkbox = if *app.header_enabled.get(key).unwrap_or(&true) {
                "[✓]"
            } else {
                "[ ]"
            };

            let (key_style, value_style) =
                match (app.header_edit_state, app.selected_header_index == i) {
                    (HeaderEditState::EditingKey, true) => (
                        Style::default()
                            .fg(Color::Yellow)
                            .add_modifier(Modifier::UNDERLINED),
                        Style::default(),
                    ),
                    (HeaderEditState::EditingValue, true) => (
                        Style::default(),
                        Style::default()
                            .fg(Color::Yellow)
                            .add_modifier(Modifier::UNDERLINED),
                    ),
                    (_, true) => (
                        Style::default().fg(Color::Yellow),
                        Style::default().fg(Color::Yellow),
                    ),
                    _ => (Style::default(), Style::default()),
                };

            let key = if app.selected_header_index == i
                && app.header_edit_state != HeaderEditState::Selecting
            {
                &app.header_edit_key
            } else {
                key
            };
            let value = if app.selected_header_index == i
                && app.header_edit_state != HeaderEditState::Selecting
            {
                &app.header_edit_value
            } else {
                value
            };
            Line::from(vec![
                Span::styled(checkbox, Style::default()),
                Span::raw(" "),
                Span::styled(key, key_style),
                Span::raw(": "),
                Span::styled(value, value_style),
            ])
        })
        .collect();

    // Add new header being edited if we're in edit mode and selected_index is at the end
    if app.header_edit_state != HeaderEditState::Selecting
        && app.selected_header_index >= ordered_headers.len()
    {
        let key_text = if app.header_edit_state == HeaderEditState::EditingKey {
            let mut k = app.header_edit_key.clone();
            k.insert_char(app.header_key_cursor, '|');
            k
        } else {
            app.header_edit_key.clone()
        };

        let value_text = if app.header_edit_state == HeaderEditState::EditingValue {
            let mut v = app.header_edit_value.clone();
            v.insert_char(app.header_value_cursor, '|');
            v
        } else {
            app.header_edit_value.clone()
        };

        lines.push(Line::from(vec![
            Span::raw("[✓] "),
            Span::styled(key_text, Style::default().fg(Color::Yellow)),
            Span::raw(": "),
            Span::styled(value_text, Style::default().fg(Color::Yellow)),
        ]));
    }

    // Auto-scroll to keep selected header visible only when content exceeds viewport
    let visible_height = area.height.saturating_sub(2) as usize; // Subtract borders
    if visible_height > 0 {
        let total_lines = lines.len();
        let max_scroll = total_lines.saturating_sub(visible_height) as u16;

        // Clamp stale scroll from previous renders/sizes.
        app.headers_scroll = app.headers_scroll.min(max_scroll);

        if total_lines <= visible_height {
            app.headers_scroll = 0;
        } else if app.selected_header_index >= app.headers_scroll as usize + visible_height {
            app.headers_scroll = (app.selected_header_index - visible_height + 1) as u16;
        } else if app.selected_header_index < app.headers_scroll as usize {
            app.headers_scroll = app.selected_header_index as u16;
        }
    } else {
        app.headers_scroll = 0;
    }

    let headers_paragraph = Paragraph::new(lines)
        .block(header_block)
        .scroll((app.headers_scroll, 0));

    f.render_widget(headers_paragraph, area);
}
