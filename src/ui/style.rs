use crate::app::{App, CommandMode, Field, HttpMethod, InputMode};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

pub fn style_for_field(field: Field, app: &App) -> Style {
    let theme = app.theme_manager.get_active_theme();
    let is_active = app.active_field == field;
    let is_editing = matches!(app.input_mode, InputMode::Editing(f) if f == field);

    if is_editing {
        theme.focus_style().add_modifier(Modifier::BOLD)
    } else if is_active {
        theme.focus_style()
    } else {
        theme.primary_text()
    }
}

pub fn border_style_for_field(field: Field, app: &App) -> Style {
    let is_active = app.active_field == field;

    if is_active {
        app.theme_manager.get_active_theme().border_style(true)
    } else {
        apply_dimming(Style::default().fg(Color::White))
    }
}

pub fn method_style(method: &HttpMethod, app: &App) -> Style {
    let theme = app.theme_manager.get_active_theme();
    theme.method_style(method.as_str())
}

pub fn status_style(status: u16, app: &App) -> Style {
    let theme = app.theme_manager.get_active_theme();
    theme.status_style(status)
}

pub fn primary_text_style(app: &App) -> Style {
    let theme = app.theme_manager.get_active_theme();
    theme.primary_text()
}

pub fn secondary_text_style(app: &App) -> Style {
    let theme = app.theme_manager.get_active_theme();
    theme.secondary_text()
}

pub fn muted_text_style(app: &App) -> Style {
    let theme = app.theme_manager.get_active_theme();
    theme.muted_text()
}

pub fn selection_style(app: &App) -> Style {
    let theme = app.theme_manager.get_active_theme();
    theme.selection_style()
}

pub fn focus_style(app: &App) -> Style {
    let theme = app.theme_manager.get_active_theme();
    theme.focus_style()
}

/// Check if visual elements should be dimmed (when in command mode)
pub fn should_dim_visual_elements(app: &App) -> bool {
    app.command_state.mode == CommandMode::Command
}

/// Check if command bar should be dimmed (when in visual mode)
pub fn should_dim_command_bar(app: &App) -> bool {
    app.command_state.mode == CommandMode::Visual
}

/// Apply dimming effect to a style by reducing its opacity/brightness
pub fn apply_dimming(style: Style) -> Style {
    // Reduce the brightness by making colors more muted
    match style.fg {
        Some(Color::Rgb(r, g, b)) => {
            // Reduce RGB values by about 50%
            style.fg(Color::Rgb(r / 2, g / 2, b / 2))
        }
        Some(Color::Indexed(i)) => {
            // For indexed colors, use a more muted version
            if i >= 8 {
                style.fg(Color::Indexed(i - 8)) // Use the dimmer version
            } else {
                style.fg(Color::DarkGray)
            }
        }
        Some(color) => {
            // For named colors, map to dimmer equivalents
            let dimmed_color = match color {
                Color::Black => Color::Black,
                Color::Red => Color::DarkGray,
                Color::Green => Color::DarkGray,
                Color::Yellow => Color::DarkGray,
                Color::Blue => Color::DarkGray,
                Color::Magenta => Color::DarkGray,
                Color::Cyan => Color::DarkGray,
                Color::Gray => Color::DarkGray,
                Color::DarkGray => Color::DarkGray,
                Color::LightRed => Color::DarkGray,
                Color::LightGreen => Color::DarkGray,
                Color::LightYellow => Color::DarkGray,
                Color::LightBlue => Color::DarkGray,
                Color::LightMagenta => Color::DarkGray,
                Color::LightCyan => Color::DarkGray,
                Color::White => Color::Gray,
                _ => Color::DarkGray,
            };
            style.fg(dimmed_color)
        }
        None => style.fg(Color::DarkGray),
    }
}

/// Get visual-mode-aware style for borders
pub fn visual_mode_border_style(field: Field, app: &App) -> Style {
    let base_style = border_style_for_field(field, app);
    if should_dim_visual_elements(app) {
        apply_dimming(base_style)
    } else {
        base_style
    }
}

/// Get visual-mode-aware style for primary text
pub fn visual_mode_primary_text_style(app: &App) -> Style {
    let base_style = primary_text_style(app);
    if should_dim_visual_elements(app) {
        apply_dimming(base_style)
    } else {
        base_style
    }
}

/// Get visual-mode-aware style for focus
pub fn visual_mode_focus_style(app: &App) -> Style {
    let base_style = focus_style(app);
    if should_dim_visual_elements(app) {
        apply_dimming(base_style)
    } else {
        base_style
    }
}

/// Get command-mode-aware style for command bar
pub fn command_mode_style(app: &App) -> Style {
    let base_style = focus_style(app);
    if should_dim_command_bar(app) {
        apply_dimming(base_style)
    } else {
        base_style
    }
}

/// Get symbol from current theme
pub fn get_symbol<'a>(symbol_name: &str, app: &'a App) -> &'a str {
    let theme = app.theme_manager.get_active_theme();
    match symbol_name {
        "arrow_right" => &theme.symbols.arrow_right,
        "arrow_left" => &theme.symbols.arrow_left,
        "arrow_up" => &theme.symbols.arrow_up,
        "arrow_down" => &theme.symbols.arrow_down,
        "success" => &theme.symbols.success,
        "error" => &theme.symbols.error,
        "warning" => &theme.symbols.warning,
        "info" => &theme.symbols.info,
        "powerline_right" => &theme.symbols.powerline_right,
        "powerline_left" => &theme.symbols.powerline_left,
        "checkbox_checked" => &theme.symbols.checkbox_checked,
        "checkbox_unchecked" => &theme.symbols.checkbox_unchecked,
        "connected" => &theme.symbols.connected,
        "disconnected" => &theme.symbols.disconnected,
        "loading" => &theme.symbols.loading,
        _ => "",
    }
}

/// Create title with highlighted mnemonic for Visual mode shortcuts
/// If base_style is provided, the mnemonic will inherit that style plus underline
pub fn title_with_mnemonic(text: &str, mnemonic: char, app: &App) -> ratatui::text::Line<'static> {
    title_with_mnemonic_styled(text, mnemonic, app, None)
}

pub fn panel_title_with_actions(
    text: &str,
    mnemonic: Option<char>,
    actions: &[char],
    app: &App,
) -> Line<'static> {
    let mut line = match mnemonic {
        Some(mnemonic) => title_with_mnemonic(text, mnemonic, app),
        None => Line::from(text.to_string()),
    };

    if should_show_panel_chrome_actions(app) {
        for action in actions {
            line.spans.push(Span::raw(" "));
            line.spans.push(Span::styled(
                format!("[{}]", action.to_ascii_uppercase()),
                Style::default()
                    .add_modifier(Modifier::UNDERLINED)
                    .add_modifier(Modifier::BOLD),
            ));
        }
    }

    line
}

/// Create title with highlighted mnemonic using a base style
pub fn title_with_mnemonic_styled(
    text: &str,
    mnemonic: char,
    app: &App,
    base_style: Option<Style>,
) -> ratatui::text::Line<'static> {
    use ratatui::text::{Line, Span};

    // Only highlight in Visual mode (main screen, not editing)
    let should_highlight = should_show_panel_chrome_actions(app);

    if !should_highlight {
        return Line::from(text.to_string());
    }

    let title_style = base_style.unwrap_or_default();

    let upper_mnemonic = mnemonic.to_ascii_uppercase();
    let chars: Vec<char> = text.chars().collect();

    // Find position of mnemonic (case-insensitive)
    let mnemonic_pos = chars
        .iter()
        .position(|&c| c.to_ascii_uppercase() == upper_mnemonic);

    if let Some(pos) = mnemonic_pos {
        let mut spans = Vec::new();

        // Text before mnemonic
        if pos > 0 {
            spans.push(Span::styled(
                chars[..pos].iter().collect::<String>(),
                title_style,
            ));
        }

        // Highlighted mnemonic - inherit base style and add underline
        let mnemonic_style = title_style.add_modifier(Modifier::UNDERLINED);

        spans.push(Span::styled(chars[pos].to_string(), mnemonic_style));

        // Text after mnemonic
        if pos + 1 < chars.len() {
            spans.push(Span::styled(
                chars[pos + 1..].iter().collect::<String>(),
                title_style,
            ));
        }

        Line::from(spans)
    } else {
        Line::from(text.to_string())
    }
}

fn should_show_panel_chrome_actions(app: &App) -> bool {
    app.input_mode == InputMode::Normal
        && !app.show_environments
        && !app.show_history
        && !app.show_collections
        && !app.save_dialog_visible
        && !app.show_method_selector
        && app.header_edit_state == crate::app::HeaderEditState::Selecting
}
