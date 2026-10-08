use crate::app::state::{EnvironmentEditState, EnvironmentsFocus};
use crate::app::App;
use crate::utils::text::TextEdit;
use ratatui::{
    prelude::*,
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
};

pub fn draw_environments(f: &mut Frame, app: &mut App, area: Rect) {
    // Split the area into two parts: environment list and variables
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(8), // Environment list
            Constraint::Min(0),    // Variables
        ])
        .split(area);

    // Draw environments list
    draw_environment_list(f, app, chunks[0]);

    // Draw variables for the selected environment
    draw_environment_variables(f, app, chunks[1]);
}

fn draw_environment_list(f: &mut Frame, app: &App, area: Rect) {
    let environments = app.environment_manager.get_environments();

    // Create the list items
    let mut items =
        vec![
            ListItem::new("Press 'n' to add new environment, 'd' to delete, 'a' to activate")
                .style(Style::default().fg(Color::DarkGray)),
        ];

    // Add environment items
    items.extend(environments.iter().map(|env| {
        let prefix = if env.is_active { "✓ " } else { "  " };
        ListItem::new(format!("{}{}", prefix, env.name)).style(if env.is_active {
            Style::default().fg(Color::Green)
        } else {
            Style::default()
        })
    }));

    // If we're editing a new environment name, add it as the last item
    if app.environment_edit_state == EnvironmentEditState::EditingName {
        let name_text = {
            let mut n = app.environment_edit_name.clone();
            n.insert_char(app.environment_name_cursor, '|');
            n
        };

        items.push(ListItem::new(Line::from(Span::styled(
            name_text,
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::UNDERLINED),
        ))));
    }

    // Calculate the selected index before creating the List
    let selected_index = if app.environment_edit_state == EnvironmentEditState::EditingName {
        // Select the last item (new environment input)
        items.len() - 1
    } else {
        // Normal selection + 1 for the help text
        app.environment_selected_index + 1
    };

    let list = List::new(items)
        .block(
            Block::default()
                .title("Environments")
                .borders(Borders::ALL)
                .border_style(if app.environments_focus == EnvironmentsFocus::List {
                    Style::default().fg(Color::Yellow)
                } else {
                    Style::default()
                }),
        )
        .highlight_style(Style::default().fg(Color::Yellow))
        .highlight_symbol("▶ ");

    f.render_stateful_widget(
        list,
        area,
        &mut ListState::default().with_selected(Some(selected_index)),
    );
}

fn draw_environment_variables(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .title("Environment Variables")
        .borders(Borders::ALL)
        .border_style(if app.environments_focus == EnvironmentsFocus::Variables {
            Style::default().fg(Color::Yellow)
        } else {
            Style::default()
        });

    let inner_area = block.inner(area);
    f.render_widget(block, area);

    if app.environment_selected_index >= app.environment_manager.get_environments().len() {
        return;
    }

    // Split the inner area for help text and variable list
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Help text
            Constraint::Min(1),    // Variables list
        ])
        .split(inner_area);

    // Draw help text at the top
    let help_text = "Press 'n' to add new variable, 'd' to delete, Enter to edit";
    f.render_widget(
        Paragraph::new(help_text).style(Style::default().fg(Color::DarkGray)),
        chunks[0],
    );

    // Get ordered variables
    let ordered_vars = app.get_ordered_environment_variables(app.environment_selected_index);

    // Create list items for variables
    let mut items: Vec<ListItem> = ordered_vars
        .iter()
        .enumerate()
        .map(|(i, (key, value))| {
            let (key_style, value_style) = match (
                app.environment_edit_state,
                app.environment_variable_selected_index == i,
            ) {
                (EnvironmentEditState::EditingKey, true) => (
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::UNDERLINED),
                    Style::default(),
                ),
                (EnvironmentEditState::EditingValue, true) => (
                    Style::default(),
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::UNDERLINED),
                ),
                (_, true) => (
                    Style::default().fg(Color::Yellow),
                    Style::default().fg(Color::Yellow),
                ),
                _ => (Style::default(), Style::default()),
            };

            let key = if app.environment_variable_selected_index == i
                && app.environment_edit_state != EnvironmentEditState::Selecting
            {
                &app.environment_edit_key
            } else {
                key
            };
            let value = if app.environment_variable_selected_index == i
                && app.environment_edit_state != EnvironmentEditState::Selecting
            {
                &app.environment_edit_value
            } else {
                value
            };
            ListItem::new(Line::from(vec![
                Span::styled(key, key_style),
                Span::raw(": "),
                Span::styled(value, value_style),
            ]))
        })
        .collect();

    // Add new variable being edited if we're in edit mode and selected_index is at the end
    if app.environment_edit_state != EnvironmentEditState::Selecting
        && app.environment_edit_state != EnvironmentEditState::EditingName
        && app.environment_variable_selected_index >= ordered_vars.len()
    {
        let key_text = if app.environment_edit_state == EnvironmentEditState::EditingKey {
            let mut k = app.environment_edit_key.clone();
            k.insert_char(app.environment_key_cursor, '|');
            k
        } else {
            app.environment_edit_key.clone()
        };

        let value_text = if app.environment_edit_state == EnvironmentEditState::EditingValue {
            let mut v = app.environment_edit_value.clone();
            v.insert_char(app.environment_value_cursor, '|');
            v
        } else {
            app.environment_edit_value.clone()
        };

        items.push(ListItem::new(Line::from(vec![
            Span::styled(key_text, Style::default().fg(Color::Yellow)),
            Span::raw(": "),
            Span::styled(value_text, Style::default().fg(Color::Yellow)),
        ])));
    }

    let variables_list =
        List::new(items).highlight_style(Style::default().add_modifier(Modifier::BOLD));
    f.render_widget(variables_list, chunks[1]);
}
