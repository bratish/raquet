use crate::app::App;
use crate::ui::focus_style;
use ratatui::{prelude::*, widgets::*};

/// Draw loading spinner with elapsed time
pub fn draw_loading_indicator(f: &mut Frame, app: &App, area: Rect) {
    if !app.is_loading {
        return;
    }

    // Calculate elapsed time for animation
    let elapsed = app
        .loading_start_time
        .map(|start| start.elapsed().as_millis())
        .unwrap_or(0);

    // Spinner frames (Braille dot spinner)
    let frames = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    let frame_idx = (elapsed / 100) % frames.len() as u128;
    let spinner = frames[frame_idx as usize];

    // Calculate elapsed seconds
    let elapsed_secs = elapsed / 1000;

    // Loading text with spinner and time
    let loading_text = if elapsed_secs > 0 {
        format!("{} Sending request... ({}s)", spinner, elapsed_secs)
    } else {
        format!("{} Sending request...", spinner)
    };

    let paragraph = Paragraph::new(loading_text)
        .style(focus_style(app).add_modifier(Modifier::BOLD))
        .alignment(Alignment::Center);

    f.render_widget(paragraph, area);
}
