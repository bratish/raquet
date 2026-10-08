use crate::app::{App, CommandMode};
use crate::ui::command_mode_style;
use ratatui::{
    prelude::*,
    widgets::{Block, Borders, Paragraph},
};

/// Draw the command line (always visible)
/// Shows derived command in visual mode, editable command input in command mode
pub fn draw_command_line(f: &mut Frame, app: &App, area: Rect) {
    let is_command_mode = app.command_state.mode == CommandMode::Command;

    if is_command_mode {
        // Command mode: show editable input with cursor
        let prompt = format!(":{}", app.command_state.input);
        let before: String = app
            .command_state
            .input
            .chars()
            .take(app.command_state.cursor)
            .collect();
        let cursor_pos = 1 + unicode_width::UnicodeWidthStr::width(before.as_str()); // +1 for the ':'

        // Command mode style with top border
        let style = command_mode_style(app);
        let block = Block::default().borders(Borders::TOP).border_style(style);

        let paragraph = Paragraph::new(prompt).style(style).block(block);

        f.render_widget(paragraph, area);

        // Show cursor
        if cursor_pos < area.width as usize && area.height > 1 {
            // +1 to account for the top border line
            f.set_cursor_position((area.x + cursor_pos as u16, area.y + 1));
        }
    } else {
        // Visual mode: show either the last command result or the derived command
        let has_message = app.command_message.is_some();
        let prompt = if let Some(message) = &app.command_message {
            format!(" {}", message)
        } else {
            let derived_cmd = app.derive_command();
            if derived_cmd.is_empty() {
                ":get".to_string()
            } else {
                format!(":{}", derived_cmd)
            }
        };

        // Muted style for visual mode
        let style = if has_message {
            command_mode_style(app)
        } else {
            visual_mode_status_style(app)
        };
        let block = Block::default().borders(Borders::TOP).border_style(style);

        let paragraph = Paragraph::new(prompt).style(style).block(block);

        f.render_widget(paragraph, area);
    }
}

/// Draw the persistent status bar at the bottom
/// Always shows field-specific keyboard shortcuts with solid background
pub fn draw_status_bar(f: &mut Frame, app: &App, area: Rect) {
    // Get field-specific help text
    let status_text = app.get_status_bar_text();

    // Solid background style for visibility
    let theme = app.theme_manager.get_active_theme();
    let bg_color = crate::ui::Theme::parse_color(&theme.colors.surface);
    let fg_color = crate::ui::Theme::parse_color(&theme.colors.text_primary);
    let key_color = crate::ui::Theme::parse_color(&theme.colors.focus); // Highlight color for keys

    // Parse and style the text - highlight text in brackets
    let mut spans = Vec::new();
    let mut current_text = String::new();
    let mut in_bracket = false;

    for ch in status_text.chars() {
        match ch {
            '[' => {
                // Push any accumulated normal text
                if !current_text.is_empty() {
                    spans.push(Span::styled(
                        current_text.clone(),
                        Style::default().fg(fg_color).bg(bg_color),
                    ));
                    current_text.clear();
                }
                in_bracket = true;
            }
            ']' => {
                // Push the bracketed text with highlight style
                if in_bracket && !current_text.is_empty() {
                    spans.push(Span::styled(
                        format!("[{}]", current_text),
                        Style::default()
                            .fg(key_color)
                            .bg(bg_color)
                            .add_modifier(Modifier::BOLD),
                    ));
                    current_text.clear();
                }
                in_bracket = false;
            }
            _ => {
                current_text.push(ch);
            }
        }
    }

    // Push any remaining text
    if !current_text.is_empty() {
        spans.push(Span::styled(
            current_text,
            Style::default().fg(fg_color).bg(bg_color),
        ));
    }

    let line = Line::from(spans);

    // Right-aligned paragraph with solid background
    let paragraph = Paragraph::new(line)
        .alignment(Alignment::Right)
        .style(Style::default().bg(bg_color));

    f.render_widget(paragraph, area);
}

/// Helper function for visual mode status bar styling
fn visual_mode_status_style(app: &App) -> Style {
    use crate::ui::Theme;
    use ratatui::style::Modifier;

    // Muted, subtle style for visual mode
    let theme = app.theme_manager.get_active_theme();
    Style::default()
        .fg(Theme::parse_color(&theme.colors.text_muted))
        .add_modifier(Modifier::DIM)
}
