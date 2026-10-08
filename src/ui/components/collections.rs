use crate::app::{App, CollectionEditState, CollectionView};
use crate::models::CollectionItem;
use ratatui::{
    prelude::*,
    style::{Color, Modifier, Style},
    text::Span,
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
};

pub fn draw_collections(f: &mut Frame, app: &mut App, area: Rect) {
    match app.collection_view {
        CollectionView::List => {
            // Check if we're editing - need different layout
            let (list_area, editing_area) =
                if app.collection_edit_state != CollectionEditState::Selecting {
                    let chunks = Layout::default()
                        .direction(Direction::Vertical)
                        .constraints([
                            Constraint::Min(0),    // Collection list
                            Constraint::Length(3), // Editing input
                        ])
                        .split(area);
                    (chunks[0], Some(chunks[1]))
                } else {
                    (area, None)
                };

            // Collections list with help text inside
            let collection_names = app.get_ordered_collection_names();
            let mut items =
                vec![
                    ListItem::new("Enter: open | R: run all | n: new | i: import | d: delete")
                        .style(Style::default().fg(Color::DarkGray)),
                ];

            // Add collection items
            items.extend(
                collection_names
                    .iter()
                    .enumerate()
                    .map(|(index, collection_name)| {
                        ListItem::new(format!("{}. {}", index + 1, collection_name))
                    }),
            );

            let list = List::new(items)
                .block(Block::default().title("Collections").borders(Borders::ALL))
                .highlight_style(Style::default().fg(Color::Yellow))
                .highlight_symbol("▶ ");

            f.render_stateful_widget(
                list,
                list_area,
                &mut ListState::default().with_selected(Some(app.collection_selected_index + 1)), // +1 to account for help text
            );

            // Draw inline editing input if in editing mode
            if let Some(edit_area) = editing_area {
                draw_collection_input(f, app, edit_area);
            }
        }
        CollectionView::Requests => {
            if let Some(collection_name) = &app.selected_collection {
                if let Some(collection) = app.collection_manager.get_collection(collection_name) {
                    let mut items = vec![ListItem::new(
                        "Enter: load | r: run | f: run folder | R: run all | Esc: back",
                    )
                    .style(Style::default().fg(Color::DarkGray))];

                    items.extend(collection.requests.iter().enumerate().map(|(index, item)| {
                        match item {
                            CollectionItem::Request(req) => ListItem::new(format!(
                                "{}. {} {}",
                                index + 1,
                                req.request.method,
                                req.name
                            )),
                            CollectionItem::Folder(_) => ListItem::new("📁 Folder"),
                        }
                    }));

                    let list = List::new(items)
                        .block(
                            Block::default()
                                .title(format!("Requests in {}", collection_name))
                                .borders(Borders::ALL),
                        )
                        .highlight_style(Style::default().fg(Color::Yellow))
                        .highlight_symbol("▶ ");

                    f.render_stateful_widget(
                        list,
                        area,
                        &mut ListState::default()
                            .with_selected(Some(app.request_selected_index + 1)),
                    );
                }
            }
        }
    }
}

fn draw_collection_input(f: &mut Frame, app: &App, area: Rect) {
    // Create input text with cursor
    let input_chars: Vec<char> = app.collection_edit_name.chars().collect();
    let cursor_pos = app.collection_name_cursor.min(input_chars.len());

    let mut spans = vec![];

    // Text before cursor
    if cursor_pos > 0 {
        spans.push(Span::raw(
            input_chars[..cursor_pos].iter().collect::<String>(),
        ));
    }

    // Cursor
    if cursor_pos < input_chars.len() {
        spans.push(Span::styled(
            input_chars[cursor_pos].to_string(),
            Style::default().bg(Color::Yellow).fg(Color::Black),
        ));

        // Text after cursor
        if cursor_pos + 1 < input_chars.len() {
            spans.push(Span::raw(
                input_chars[cursor_pos + 1..].iter().collect::<String>(),
            ));
        }
    } else {
        // Cursor at end
        spans.push(Span::styled(" ", Style::default().bg(Color::Yellow)));
    }

    let title = match app.collection_edit_state {
        CollectionEditState::EditingName => "New Collection Name (Enter to save, Esc to cancel)",
        CollectionEditState::EditingImportPath => {
            "Import Collection Path (Enter to import, Esc to cancel)"
        }
        CollectionEditState::Selecting => "",
    };

    let input_block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        );

    let paragraph = Paragraph::new(Line::from(spans))
        .block(input_block)
        .style(Style::default().fg(Color::White));

    f.render_widget(paragraph, area);
}
