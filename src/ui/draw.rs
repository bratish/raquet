use super::{
    components::{
        draw_collections, draw_command_line, draw_cookie_dialog, draw_environments, draw_headers,
        draw_history, draw_loading_indicator, draw_method_selector, draw_request,
        draw_request_body, draw_response_body, draw_response_cookies, draw_response_headers,
        draw_save_dialog, draw_status_bar,
    },
    get_symbol, status_style, visual_mode_border_style, visual_mode_focus_style,
    visual_mode_primary_text_style,
};
use crate::app::{App, Field, NavItem};
use ratatui::{
    prelude::*,
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, List, ListItem, Paragraph},
};

pub fn draw(f: &mut Frame, app: &mut App) {
    app.widget_bounds = Default::default();
    if f.area().width < 40 || f.area().height < 12 {
        f.render_widget(
            Paragraph::new("Resize the terminal to at least 40 × 12."),
            f.area(),
        );
        return;
    }
    // Calculate bottom area height (command line + status bar)
    let command_height = 2; // Command line (always visible)
    let status_height = 1; // Status bar (always visible)

    // Create overall layout with command line and status bar at bottom
    let overall_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(0),                 // Main content
            Constraint::Length(command_height), // Command line (always)
            Constraint::Length(status_height),  // Status bar (always)
        ])
        .split(f.area());

    let main_area = overall_layout[0];

    // Create main layout with left nav and main content
    let main_layout = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(20), // Left navigation panel
            Constraint::Min(0),     // Main content
        ])
        .split(main_area);

    // Draw navigation panel
    draw_nav_panel(f, app, main_layout[0]);

    if app
        .maximized_panel
        .is_some_and(|field| field != app.active_field)
    {
        app.maximized_panel = None;
    }

    // Determine whether an overlay (collections, environments, history) is active
    let mut overlay_rendered = false;
    if app.show_collections && !app.save_dialog_visible {
        draw_collections(f, app, main_layout[1]);
        overlay_rendered = true;
    } else if app.show_environments {
        draw_environments(f, app, main_layout[1]);
        overlay_rendered = true;
    } else if app.show_history {
        draw_history(f, app, main_layout[1]);
        overlay_rendered = true;
    }

    if !overlay_rendered {
        if let Some(panel) = app.maximized_panel {
            draw_maximized_panel(f, app, main_layout[1], panel);
            if app.cookie_dialog_visible {
                draw_cookie_dialog(f, app, f.area());
            }
            if app.save_dialog_visible {
                draw_save_dialog(f, app, f.area());
            }
            if app.show_method_selector {
                draw_method_selector(f, app, f.area());
            }
            draw_command_line(f, app, overall_layout[1]);
            draw_status_bar(f, app, overall_layout[2]);
            return;
        }

        // Split main content into request and response sections (no header line)
        let content_layout = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Percentage(40), // Request section (40%)
                Constraint::Percentage(60), // Response section (60%)
            ])
            .split(main_layout[1]);

        // Draw request section
        let request_layout = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // URL bar
                Constraint::Min(0),    // Headers and body
            ])
            .margin(1)
            .split(content_layout[0]);

        // Draw URL bar
        draw_request(f, app, request_layout[0]);

        // Split headers and body horizontally
        let request_sections = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(request_layout[1]);

        // Store widget bounds for mouse hit testing
        app.widget_bounds.headers_box = request_sections[0];
        app.widget_bounds.request_body_box = request_sections[1];

        draw_headers(f, app, request_sections[0]);
        draw_request_body(f, app, request_sections[1]);

        // Draw response section with divider and status
        let response_area = {
            let response_block = if let Some(metadata) = &app.response_metadata {
                let status_style = status_style(metadata.status, app);

                let size = if metadata.size_bytes < 1024 {
                    format!("{}B", metadata.size_bytes)
                } else if metadata.size_bytes < 1024 * 1024 {
                    format!("{:.1}KB", metadata.size_bytes as f64 / 1024.0)
                } else {
                    format!("{:.1}MB", metadata.size_bytes as f64 / (1024.0 * 1024.0))
                };

                let status_icon = match metadata.status {
                    200..=299 => get_symbol("success", app),
                    300..=399 => get_symbol("info", app),
                    400..=499 => get_symbol("warning", app),
                    500..=599 => get_symbol("error", app),
                    _ => get_symbol("info", app),
                };

                let sep_count = (content_layout[1].width as usize).saturating_sub(60);

                Block::default()
                    .title(Line::from(vec![
                        Span::raw("─"),
                        Span::raw(" "),
                        Span::styled("Response", visual_mode_primary_text_style(app)),
                        Span::raw(" "),
                        Span::styled("─".repeat(sep_count), visual_mode_primary_text_style(app)),
                        Span::raw(" "),
                        Span::raw("[ "),
                        Span::styled(format!("{} ", status_icon), status_style),
                        Span::styled(format!("{}  ", metadata.status_text), status_style),
                        Span::styled(
                            format!("{}ms  ", metadata.time_ms),
                            visual_mode_primary_text_style(app),
                        ),
                        Span::styled(size, visual_mode_primary_text_style(app)),
                        Span::raw(" ]"),
                    ]))
                    .borders(Borders::TOP)
                    .border_style(visual_mode_primary_text_style(app))
            } else {
                Block::default()
                    .title(Line::from(vec![
                        Span::raw("─"),
                        Span::raw(" "),
                        Span::styled("Response", visual_mode_primary_text_style(app)),
                        Span::raw(" "),
                        Span::styled(
                            "─".repeat((content_layout[1].width as usize).saturating_sub(50)),
                            visual_mode_primary_text_style(app),
                        ),
                    ]))
                    .borders(Borders::TOP)
                    .border_style(visual_mode_primary_text_style(app))
            };

            f.render_widget(response_block.clone(), content_layout[1]);
            response_block.inner(content_layout[1])
        };

        // Split for headers/cookies column and body
        let response_content = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
            .split(response_area);

        // Split the left column vertically for headers and cookies
        let left_column = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(response_content[0]);

        // Store widget bounds for mouse hit testing
        app.widget_bounds.response_headers_box = left_column[0];
        app.widget_bounds.response_cookies_box = left_column[1];
        app.widget_bounds.response_body_box = response_content[1];

        draw_response_headers(f, app, left_column[0]);
        draw_response_cookies(f, app, left_column[1]);

        // Show loading indicator if loading, otherwise show response body
        if app.is_loading {
            draw_loading_indicator(f, app, response_content[1]);
        } else {
            draw_response_body(f, app, response_content[1]);
        }
    }

    // Draw method selector
    if app.show_method_selector {
        draw_method_selector(f, app, f.area());
    }

    // Draw save dialog on top if visible
    if app.save_dialog_visible {
        draw_save_dialog(f, app, f.area());
    }

    if app.cookie_dialog_visible {
        draw_cookie_dialog(f, app, f.area());
    }

    // Draw command line (always visible - shows derived command or editable input)
    draw_command_line(f, app, overall_layout[1]);

    // Draw status bar at the bottom (always visible)
    draw_status_bar(f, app, overall_layout[2]);
}

fn draw_maximized_panel(f: &mut Frame, app: &mut App, area: Rect, panel: Field) {
    let maximized_area = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0)])
        .margin(1)
        .split(area)[0];

    match panel {
        Field::Headers => {
            app.widget_bounds.headers_box = maximized_area;
            draw_headers(f, app, maximized_area);
        }
        Field::RequestBody => {
            app.widget_bounds.request_body_box = maximized_area;
            draw_request_body(f, app, maximized_area);
        }
        Field::ResponseHeaders => {
            app.widget_bounds.response_headers_box = maximized_area;
            draw_response_headers(f, app, maximized_area);
        }
        Field::ResponseCookies => {
            app.widget_bounds.response_cookies_box = maximized_area;
            draw_response_cookies(f, app, maximized_area);
        }
        Field::ResponseBody => {
            app.widget_bounds.response_body_box = maximized_area;
            if app.is_loading {
                draw_loading_indicator(f, app, maximized_area);
            } else {
                draw_response_body(f, app, maximized_area);
            }
        }
        _ => {}
    }
}

fn draw_nav_panel(f: &mut Frame, app: &mut App, area: Rect) {
    // Split left panel: nav items, then remaining space
    let left_panel_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(8), // Nav items (4 items + borders)
            Constraint::Min(0),    // Remaining space for Info + Events
        ])
        .split(area);

    // Draw nav items in top section
    draw_nav_items(f, app, left_panel_layout[0]);

    // Split remaining space in 40/60 ratio to match Request/Response layout
    let info_events_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage(30), // Info box - aligns with Request
            Constraint::Percentage(70), // Events box - aligns with Response
        ])
        .split(left_panel_layout[1]);

    // Draw info box and events box
    draw_env_info_box(f, app, info_events_layout[0]);
    draw_events_box(f, app, info_events_layout[1]);
}

fn draw_nav_items(f: &mut Frame, app: &mut App, area: Rect) {
    // Store nav item bounds for mouse hit testing
    // Nav items start at row 1 (after border) and are 1 row each
    for (i, _item) in NavItem::all().iter().enumerate() {
        app.widget_bounds.nav_items[i] = Rect {
            x: area.x,
            y: area.y + 1 + i as u16, // +1 for border, +i for item index
            width: area.width,
            height: 1,
        };
    }

    let nav_items: Vec<ListItem> = NavItem::all()
        .iter()
        .map(|item| {
            let is_selected = *item == app.nav_selected;
            let is_focused = app.active_field == Field::NavPanel;

            let style = if is_selected {
                if is_focused {
                    visual_mode_focus_style(app).add_modifier(Modifier::BOLD)
                } else {
                    visual_mode_focus_style(app)
                }
            } else {
                visual_mode_primary_text_style(app)
            };

            let arrow = if is_selected {
                get_symbol("arrow_right", app)
            } else {
                " "
            };

            // Determine mnemonic for each nav item
            let mnemonic = match item {
                NavItem::Collections => 'C',
                NavItem::Environments => 'E',
                NavItem::History => 'Y', // HistorY
                NavItem::Quit => 'Q',
            };

            // Create line with highlighted mnemonic, passing the parent style
            let item_line =
                crate::ui::title_with_mnemonic_styled(item.as_str(), mnemonic, app, Some(style));

            // Add arrow prefix to the line
            let mut spans = vec![Span::styled(arrow, style), Span::raw(" ")];

            // Apply parent style to all spans that use default style
            spans.extend(item_line.spans.into_iter().map(|span| {
                if span.style == Style::default() {
                    Span::styled(span.content, style)
                } else {
                    span
                }
            }));

            ListItem::new(Line::from(spans))
        })
        .collect();

    let title = Line::from(vec![
        Span::styled(
            "Raquet",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(format!(
            " {}{}",
            get_symbol("arrow_up", app),
            get_symbol("arrow_down", app)
        )),
    ]);

    let nav_list = List::new(nav_items)
        .block(
            Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_style(visual_mode_border_style(Field::NavPanel, app)),
        )
        .highlight_style(visual_mode_focus_style(app));

    f.render_widget(nav_list, area);
}

fn draw_env_info_box(f: &mut Frame, app: &App, area: Rect) {
    let env_text = if let Some(env) = app.environment_manager.get_active_environment() {
        format!(
            "Environment: `{}` \n\n Use {{{{variable}}}} syntax",
            env.name
        )
    } else {
        format!(
            "{} No environment | Use {{{{variable}}}} syntax",
            get_symbol("disconnected", app)
        )
    };

    // Always use dim white color for info text
    let style = Style::default().fg(Color::DarkGray);

    let env_block = Block::default()
        .title(Span::styled(
            "Info",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_style(visual_mode_border_style(Field::NavPanel, app));

    let paragraph = Paragraph::new(env_text)
        .style(style)
        .block(env_block)
        .wrap(ratatui::widgets::Wrap { trim: true });

    f.render_widget(paragraph, area);
}

fn draw_events_box(f: &mut Frame, app: &App, area: Rect) {
    let events_block = Block::default()
        .title(Span::styled(
            "Events",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_style(visual_mode_border_style(Field::NavPanel, app));

    // Use dim color for events text (like Response Headers section)
    let dim_style = Style::default().fg(Color::DarkGray);

    let max_visible_events = area.height.saturating_sub(2) as usize;
    let visible_start = app.request_events.len().saturating_sub(max_visible_events);

    let events_text: Vec<Line> = if app.request_events.is_empty() {
        // No events yet
        vec![Line::from(Span::styled("Ready", dim_style))]
    } else {
        // Show the latest events with bullet points.
        app.request_events
            .iter()
            .skip(visible_start)
            .map(|event| Line::from(Span::styled(format!("• {}", event), dim_style)))
            .collect()
    };

    let paragraph = Paragraph::new(events_text)
        .block(events_block)
        .wrap(ratatui::widgets::Wrap { trim: false });

    f.render_widget(paragraph, area);
}
