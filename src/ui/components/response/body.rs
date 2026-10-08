use crate::app::state::{SelectableRegion, TextSelection};
use crate::app::{App, Field};
use crate::ui::visual_mode_border_style;
use ratatui::text::{Line as TLine, Span as TSpan};
use ratatui::{
    prelude::*,
    widgets::{Block, Borders, Paragraph},
};

pub fn draw_response_body(f: &mut Frame, app: &mut App, area: Rect) {
    let mut body_border_style = visual_mode_border_style(Field::ResponseBody, app);

    if app.hovered_region == Some(SelectableRegion::ResponseBody) && app.text_selection.is_none() {
        body_border_style = body_border_style.fg(Color::Cyan);
    }

    let body_block = Block::default()
        .title("Response Body")
        .borders(Borders::ALL)
        .border_style(body_border_style);

    if app.response_display_text.is_empty() {
        let content_type = app
            .response_metadata
            .as_ref()
            .and_then(|metadata| metadata.response_headers.get("content-type"))
            .map(String::as_str)
            .unwrap_or("");
        app.response_display_text = crate::utils::http::format_response_body(
            content_type,
            app.response.as_deref().unwrap_or(""),
        );
    }
    let formatted_body = &app.response_display_text;

    let active_selection = app.text_selection.as_ref().filter(|selection| {
        selection.region == SelectableRegion::ResponseBody && !selection.is_empty()
    });

    let is_json = if let Some(metadata) = &app.response_metadata {
        let content_type = metadata
            .response_headers
            .get("content-type")
            .map(|s| s.as_str())
            .unwrap_or("");
        content_type.contains("application/json")
    } else {
        false
    };

    let paragraph = if let Some(selection) = active_selection {
        if is_json {
            Paragraph::new(colorize_json_with_selection(formatted_body, selection))
                .block(body_block)
                .wrap(ratatui::widgets::Wrap { trim: false })
                .scroll((app.response_scroll, 0))
        } else {
            Paragraph::new(highlight_plain_text(formatted_body, selection))
                .block(body_block)
                .wrap(ratatui::widgets::Wrap { trim: false })
                .scroll((app.response_scroll, 0))
        }
    } else if is_json {
        Paragraph::new(colorize_json(formatted_body))
            .block(body_block)
            .wrap(ratatui::widgets::Wrap { trim: false })
            .scroll((app.response_scroll, 0))
    } else {
        Paragraph::new(formatted_body.as_str())
            .block(body_block)
            .wrap(ratatui::widgets::Wrap { trim: false })
            .scroll((app.response_scroll, 0))
    };

    f.render_widget(paragraph, area);
}

fn highlight_plain_text<'a>(text: &'a str, selection: &TextSelection) -> Vec<TLine<'a>> {
    let mut lines_vec = Vec::new();
    let mut char_index = 0;

    if text.is_empty() {
        return vec![TLine::from(vec![TSpan::raw("")])];
    }

    for line in text.lines() {
        let mut spans = Vec::new();
        for ch in line.chars() {
            let in_selection = char_index >= selection.start && char_index < selection.end;
            if in_selection {
                spans.push(TSpan::styled(
                    ch.to_string(),
                    Style::default().bg(Color::Blue).fg(Color::White),
                ));
            } else {
                spans.push(TSpan::raw(ch.to_string()));
            }
            char_index += 1;
        }

        if char_index >= selection.start && char_index < selection.end {
            spans.push(TSpan::styled(
                " ",
                Style::default().bg(Color::Blue).fg(Color::White),
            ));
        }

        lines_vec.push(TLine::from(spans));
        char_index += 1; // account for newline
    }

    lines_vec
}

// Helper function to colorize each line of a JSON string.
// Keys are colored yellow, and string values are colored green.
fn colorize_json(json_str: &str) -> Vec<TLine<'_>> {
    let mut lines_vec = Vec::new();
    for line in json_str.lines() {
        let mut spans = Vec::new();
        let parts: Vec<&str> = line.split('"').collect();
        for (i, part) in parts.iter().enumerate() {
            if i % 2 == 0 {
                spans.push(TSpan::raw(*part));
            } else {
                // If the part is immediately followed by a colon in the next segment, treat it as a key.
                let style = if i + 1 < parts.len() && parts[i + 1].trim_start().starts_with(':') {
                    Style::default().fg(Color::Yellow)
                } else {
                    Style::default().fg(Color::Green)
                };
                spans.push(TSpan::styled(*part, style));
            }
            if i < parts.len() - 1 {
                spans.push(TSpan::raw("\""));
            }
        }
        lines_vec.push(TLine::from(spans));
    }
    lines_vec
}

fn colorize_json_with_selection<'a>(
    json_str: &'a str,
    selection: &TextSelection,
) -> Vec<TLine<'a>> {
    let mut lines_vec = Vec::new();
    let mut char_index = 0;

    for line in json_str.lines() {
        let mut spans = Vec::new();
        let parts: Vec<&str> = line.split('"').collect();
        for (i, part) in parts.iter().enumerate() {
            if i % 2 == 0 {
                for ch in part.chars() {
                    let in_selection = char_index >= selection.start && char_index < selection.end;
                    if in_selection {
                        spans.push(TSpan::styled(
                            ch.to_string(),
                            Style::default().bg(Color::Blue).fg(Color::White),
                        ));
                    } else {
                        spans.push(TSpan::raw(ch.to_string()));
                    }
                    char_index += 1;
                }
            } else {
                let base_style =
                    if i + 1 < parts.len() && parts[i + 1].trim_start().starts_with(':') {
                        Style::default().fg(Color::Yellow)
                    } else {
                        Style::default().fg(Color::Green)
                    };

                for ch in part.chars() {
                    let in_selection = char_index >= selection.start && char_index < selection.end;
                    let style = if in_selection {
                        base_style.bg(Color::Blue).fg(Color::White)
                    } else {
                        base_style
                    };
                    spans.push(TSpan::styled(ch.to_string(), style));
                    char_index += 1;
                }
            }

            if i < parts.len() - 1 {
                let in_selection = char_index >= selection.start && char_index < selection.end;
                if in_selection {
                    spans.push(TSpan::styled(
                        "\"",
                        Style::default().bg(Color::Blue).fg(Color::White),
                    ));
                } else {
                    spans.push(TSpan::raw("\""));
                }
                char_index += 1;
            }
        }
        lines_vec.push(TLine::from(spans));
        char_index += 1; // newline
    }

    lines_vec
}
