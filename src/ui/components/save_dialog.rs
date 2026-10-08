use crate::app::App;
use ratatui::{
    prelude::*,
    style::{Color, Style},
    widgets::{Block, Borders, Clear, List, ListItem, ListState},
};

pub fn draw_save_dialog(f: &mut Frame, app: &App, area: Rect) {
    if !app.save_dialog_visible {
        return;
    }

    let collections = app.get_ordered_collection_names();

    // Create list items
    let items: Vec<ListItem> = if collections.is_empty() {
        vec![ListItem::new("No collections available. Create one first.")]
    } else {
        collections
            .iter()
            .map(|collection| ListItem::new(collection.clone()))
            .collect()
    };

    // Create a simple floating window in the center
    let width = 40.min(area.width);
    let height = 12.min(area.height);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;

    let dialog_area = Rect::new(x, y, width, height);

    let title = format!(
        "Save: {} {}",
        app.method.as_str(),
        if app.url.len() > 25 {
            format!("{}...", app.url.chars().take(25).collect::<String>())
        } else {
            app.url.clone()
        }
    );

    let list = List::new(items)
        .block(Block::default().title(title).borders(Borders::ALL))
        .highlight_style(Style::default().fg(Color::Yellow))
        .highlight_symbol("▶ ");

    // Clear background and render dialog
    f.render_widget(Clear, dialog_area);
    f.render_stateful_widget(
        list,
        dialog_area,
        &mut ListState::default().with_selected(Some(app.save_dialog_selected_index)),
    );
}
