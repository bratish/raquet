use crate::app::{App, Field};
use crate::ui::visual_mode_border_style;
use ratatui::{
    prelude::*,
    widgets::{Block, Borders, Paragraph},
};

pub fn draw_response_headers(f: &mut Frame, app: &mut App, area: Rect) {
    let headers_block = Block::default()
        .title("Response Header")
        .borders(Borders::ALL)
        .border_style(visual_mode_border_style(Field::ResponseHeaders, app));

    let headers_text = if let Some(metadata) = &app.response_metadata {
        metadata
            .response_headers
            .iter()
            .map(|(k, v)| format!("{}: {}", k, v))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        String::new()
    };

    let headers_paragraph = Paragraph::new(headers_text)
        .block(headers_block)
        .wrap(ratatui::widgets::Wrap { trim: false })
        .scroll((app.response_headers_scroll, 0));

    f.render_widget(headers_paragraph, area);
}
