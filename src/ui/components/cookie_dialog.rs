use crate::app::{App, CookieDialogFocus};
use crate::ui::{
    visual_mode_border_style, visual_mode_focus_style, visual_mode_primary_text_style,
};
use crate::utils::text::TextEdit;
use ratatui::{
    prelude::*,
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
};

pub fn draw_cookie_dialog(f: &mut Frame, app: &App, area: Rect) {
    if !app.cookie_dialog_visible {
        return;
    }

    let width = area.width.min(76);
    let height = area.height.min(11);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let dialog_area = Rect::new(x, y, width, height);

    f.render_widget(Clear, dialog_area);

    let block = Block::default()
        .title("Cookie Editor")
        .borders(Borders::ALL)
        .border_style(visual_mode_border_style(
            crate::app::Field::ResponseCookies,
            app,
        ));
    f.render_widget(block.clone(), dialog_area);

    let inner = block.inner(dialog_area);
    let inner_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(3),
            Constraint::Length(1),
            Constraint::Length(3),
        ])
        .split(inner);

    let help = Paragraph::new("Edit the cookie value, then Save or Delete it from the jar.");
    f.render_widget(help, inner_chunks[0]);

    let mut cookie_text = app.cookie_edit_value.clone();
    if app.cookie_dialog_focus == CookieDialogFocus::Value {
        let cursor = app.cookie_edit_cursor.min(cookie_text.chars().count());
        cookie_text.insert_char(cursor, '|');
    }

    let value_style = if app.cookie_dialog_focus == CookieDialogFocus::Value {
        visual_mode_focus_style(app).add_modifier(Modifier::BOLD)
    } else {
        visual_mode_primary_text_style(app)
    };

    let value = Paragraph::new(cookie_text)
        .block(Block::default().title("Cookie").borders(Borders::ALL))
        .style(value_style)
        .wrap(ratatui::widgets::Wrap { trim: false });
    f.render_widget(value, inner_chunks[1]);

    let note =
        Paragraph::new("Use Tab or Left/Right to move focus. Enter activates the selected action.");
    f.render_widget(note, inner_chunks[2]);

    let buttons = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(34),
            Constraint::Percentage(33),
            Constraint::Percentage(33),
        ])
        .split(inner_chunks[3]);

    draw_button(
        f,
        app,
        buttons[0],
        "Save",
        app.cookie_dialog_focus == CookieDialogFocus::Save,
    );
    draw_button(
        f,
        app,
        buttons[1],
        "Delete",
        app.cookie_dialog_focus == CookieDialogFocus::Delete,
    );
    draw_button(
        f,
        app,
        buttons[2],
        "Cancel",
        app.cookie_dialog_focus == CookieDialogFocus::Cancel,
    );
}

fn draw_button(f: &mut Frame, app: &App, area: Rect, label: &str, selected: bool) {
    let style = if selected {
        visual_mode_focus_style(app).add_modifier(Modifier::REVERSED | Modifier::BOLD)
    } else {
        visual_mode_primary_text_style(app)
    };

    let button = Paragraph::new(Line::from(Span::raw(label)))
        .block(Block::default().borders(Borders::ALL))
        .style(style)
        .alignment(Alignment::Center);

    f.render_widget(button, area);
}
