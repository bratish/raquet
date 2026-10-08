use crate::app::{App, Field};
use crate::ui::visual_mode_border_style;
use ratatui::{
    prelude::*,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

pub fn draw_response_cookies(f: &mut Frame, app: &mut App, area: Rect) {
    let cookies_block = Block::default()
        .title("Cookies")
        .borders(Borders::ALL)
        .border_style(visual_mode_border_style(Field::ResponseCookies, app));

    let cookies = app
        .response_metadata
        .as_ref()
        .map(|metadata| metadata.response_cookies.clone())
        .unwrap_or_default();

    let visible_height = area.height.saturating_sub(2) as usize;
    if visible_height > 0 {
        let max_scroll = cookies.len().saturating_sub(visible_height) as u16;
        app.response_cookies_scroll = app.response_cookies_scroll.min(max_scroll);
        if cookies.len() <= visible_height {
            app.response_cookies_scroll = 0;
        } else if app.response_cookies_selected_index
            >= app.response_cookies_scroll as usize + visible_height
        {
            app.response_cookies_scroll =
                (app.response_cookies_selected_index - visible_height + 1) as u16;
        } else if app.response_cookies_selected_index < app.response_cookies_scroll as usize {
            app.response_cookies_scroll = app.response_cookies_selected_index as u16;
        }
    } else {
        app.response_cookies_scroll = 0;
    }

    let cookies_lines: Vec<Line> = if cookies.is_empty() {
        vec![Line::from("No cookies set")]
    } else {
        cookies
            .iter()
            .enumerate()
            .map(|(index, cookie)| {
                let display = cookie
                    .split(';')
                    .next()
                    .unwrap_or(cookie)
                    .trim()
                    .to_string();
                let is_selected = app.active_field == Field::ResponseCookies
                    && index == app.response_cookies_selected_index;
                let style = if is_selected {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                Line::from(Span::styled(display, style))
            })
            .collect()
    };

    let cookies_paragraph = Paragraph::new(cookies_lines)
        .block(cookies_block)
        .scroll((app.response_cookies_scroll, 0));

    f.render_widget(cookies_paragraph, area);
}
