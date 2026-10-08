use super::state::{
    App, CookieDialogFocus, EnvironmentEditState, EnvironmentsFocus, Field, HeaderEditState,
    HttpMethod, InputMode, NavItem, SelectableRegion, TextSelection,
};
use super::{
    CollectionView, CollectionsFocus, CommandExecutor, CommandMode, CommandParser, RequestHandler,
};
use crate::models::collection::SavedRequest;
use crate::utils::text::{self, TextEdit};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use log::debug;

pub struct InputHandler;

impl InputHandler {
    /// Insert paste as text, never as a stream of shortcuts or Enter events.
    pub fn handle_paste(app: &mut App, pasted: &str) {
        if pasted.len() > 1024 * 1024 {
            app.command_message = Some("Paste exceeds 1 MiB; use a smaller selection".into());
            return;
        }
        let multiline = app.command_state.mode != CommandMode::Command
            && app.input_mode == InputMode::Editing(Field::RequestBody)
            && !app.cookie_dialog_visible
            && !app.show_environments
            && !app.show_collections
            && !app.show_history
            && !app.save_dialog_visible
            && !app.show_collection_selector
            && !app.show_method_selector
            && !app.history_detail_visible;
        let normalized = pasted.replace("\r\n", "\n").replace('\r', "\n");
        let text: String = normalized
            .chars()
            .filter(|ch| !ch.is_control() || (multiline && matches!(ch, '\n' | '\t')))
            .collect();
        if text.is_empty() {
            return;
        }
        app.command_message = None;
        if app.command_state.mode == CommandMode::Command {
            Self::insert_pasted(
                &mut app.command_state.input,
                &mut app.command_state.cursor,
                &text,
            );
            app.sync_visual_from_command();
            return;
        }
        let target = if app.cookie_dialog_visible {
            (app.cookie_dialog_focus == CookieDialogFocus::Value)
                .then_some((&mut app.cookie_edit_value, &mut app.cookie_edit_cursor))
        } else if app.show_environments {
            match app.environment_edit_state {
                EnvironmentEditState::EditingKey => Some((
                    &mut app.environment_edit_key,
                    &mut app.environment_key_cursor,
                )),
                EnvironmentEditState::EditingValue => Some((
                    &mut app.environment_edit_value,
                    &mut app.environment_value_cursor,
                )),
                EnvironmentEditState::EditingName => Some((
                    &mut app.environment_edit_name,
                    &mut app.environment_name_cursor,
                )),
                _ => None,
            }
        } else if app.show_collections {
            (app.collection_edit_state != crate::app::CollectionEditState::Selecting).then_some((
                &mut app.collection_edit_name,
                &mut app.collection_name_cursor,
            ))
        } else if app.show_history
            || app.save_dialog_visible
            || app.show_method_selector
            || app.show_collection_selector
            || app.history_detail_visible
        {
            None
        } else if app.active_field == Field::Headers
            && app.header_edit_state != HeaderEditState::Selecting
        {
            match app.header_edit_state {
                HeaderEditState::EditingKey => {
                    Some((&mut app.header_edit_key, &mut app.header_key_cursor))
                }
                _ => Some((&mut app.header_edit_value, &mut app.header_value_cursor)),
            }
        } else {
            match app.input_mode {
                InputMode::Editing(Field::Url) => {
                    let cursor = app.cursor_position.min(app.url.chars().count());
                    if let Some(start) = app.selection_start.take() {
                        let start = start.min(app.url.chars().count());
                        app.url
                            .replace_chars(start.min(cursor), start.max(cursor), &text);
                        app.cursor_position = start.min(cursor) + text.chars().count();
                        app.text_selection = None;
                        return;
                    }
                    Some((&mut app.url, &mut app.cursor_position))
                }
                InputMode::Editing(Field::RequestBody) => {
                    app.body_kind = None;
                    Some((&mut app.body, &mut app.cursor_position))
                }
                _ => None,
            }
        };
        if let Some((value, cursor)) = target {
            Self::insert_pasted(value, cursor, &text);
            app.text_selection = None;
        } else {
            app.command_message =
                Some("Select a text field and enter editing mode before pasting".into());
        }
    }

    fn insert_pasted(value: &mut String, cursor: &mut usize, text: &str) {
        *cursor = (*cursor).min(value.chars().count());
        value.insert_text(*cursor, text);
        *cursor += text.chars().count();
    }

    fn copy_text(app: &mut App, text: &str) {
        app.command_message = Some(match app.clipboard.copy(text) {
            Ok(message) => message.to_string(),
            Err(message) => message,
        });
    }

    fn apply_saved_request(app: &mut App, saved: &SavedRequest) -> bool {
        match app.load_saved_request(saved) {
            Ok(()) => true,
            Err(error) => {
                app.command_message = Some(error.to_string());
                false
            }
        }
    }

    fn get_requests_in_collection(app: &App, collection_name: &str) -> Vec<SavedRequest> {
        app.collection_manager
            .get_collection(collection_name)
            .map(|collection| {
                collection
                    .requests
                    .iter()
                    .filter_map(|item| match item {
                        crate::models::CollectionItem::Request(request) => Some(request.clone()),
                        crate::models::CollectionItem::Folder(_) => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn get_selected_request(app: &App) -> Option<SavedRequest> {
        let collection_name = app.selected_collection.as_ref()?;
        app.collection_manager
            .get_collection(collection_name)
            .and_then(|collection| collection.requests.get(app.request_selected_index))
            .and_then(|item| match item {
                crate::models::CollectionItem::Request(request) => Some(request.clone()),
                crate::models::CollectionItem::Folder(_) => None,
            })
    }

    fn get_selected_folder_requests(app: &App) -> (Option<String>, Vec<SavedRequest>) {
        let selected = match Self::get_selected_request(app) {
            Some(request) => request,
            None => return (None, Vec::new()),
        };

        let folder = match selected.name.rsplit_once('/') {
            Some((folder, _)) if !folder.is_empty() => folder.to_string(),
            _ => return (None, vec![selected]),
        };

        let collection_name = match app.selected_collection.as_ref() {
            Some(name) => name,
            None => return (Some(folder), Vec::new()),
        };

        let prefix = format!("{folder}/");
        let mut requests: Vec<_> = Self::get_requests_in_collection(app, collection_name)
            .into_iter()
            .filter(|request| request.name.starts_with(&prefix))
            .collect();
        requests.sort_by_key(|r| r.request.folder_run_rank.map_or(u32::MAX, |n| n.get()));

        (Some(folder), requests)
    }

    fn get_response_cookies(app: &App) -> Vec<String> {
        app.response_metadata
            .as_ref()
            .map(|metadata| metadata.response_cookies.clone())
            .unwrap_or_default()
    }

    fn open_cookie_dialog(app: &mut App) {
        if let Some(cookie) = Self::get_response_cookies(app)
            .get(app.response_cookies_selected_index)
            .cloned()
        {
            app.cookie_dialog_visible = true;
            app.response_cookies_detail_visible = true;
            app.cookie_dialog_focus = CookieDialogFocus::Value;
            app.cookie_edit_value = cookie;
            app.cookie_edit_cursor = app.cookie_edit_value.chars().count();
        }
    }

    fn close_cookie_dialog(app: &mut App) {
        app.cookie_dialog_visible = false;
        app.response_cookies_detail_visible = false;
        app.cookie_dialog_focus = CookieDialogFocus::Value;
        app.cookie_edit_value.clear();
        app.cookie_edit_cursor = 0;
    }

    fn save_cookie_dialog(app: &mut App) {
        let Some(metadata) = app.response_metadata.as_mut() else {
            return;
        };

        let cookie_value = app.cookie_edit_value.trim();
        if cookie_value.is_empty() {
            app.command_message = Some("Cookie cannot be empty".to_string());
            return;
        }

        match RequestHandler::upsert_cookie(&metadata.response_url, cookie_value) {
            Ok(()) => match RequestHandler::refresh_stored_cookies(&metadata.response_url) {
                Ok(cookies) => {
                    metadata.response_cookies = cookies;
                    app.response_cookies_selected_index = metadata
                        .response_cookies
                        .iter()
                        .position(|cookie| cookie == cookie_value)
                        .unwrap_or_else(|| metadata.response_cookies.len().saturating_sub(1));
                    app.add_event(format!("Updated cookie {}", cookie_value));
                    Self::close_cookie_dialog(app);
                }
                Err(e) => {
                    app.command_message = Some(e);
                }
            },
            Err(e) => {
                app.command_message = Some(e);
            }
        }
    }

    fn delete_cookie_dialog(app: &mut App) {
        let Some(metadata) = app.response_metadata.as_mut() else {
            return;
        };

        let cookie_value = app.cookie_edit_value.trim().to_string();
        match RequestHandler::delete_cookie(&metadata.response_url, &cookie_value) {
            Ok(()) => match RequestHandler::refresh_stored_cookies(&metadata.response_url) {
                Ok(cookies) => {
                    metadata.response_cookies = cookies;
                    if app.response_cookies_selected_index >= metadata.response_cookies.len() {
                        app.response_cookies_selected_index =
                            metadata.response_cookies.len().saturating_sub(1);
                    }
                    app.add_event(format!("Deleted cookie {}", cookie_value));
                    Self::close_cookie_dialog(app);
                }
                Err(e) => {
                    app.command_message = Some(e);
                }
            },
            Err(e) => {
                app.command_message = Some(e);
            }
        }
    }

    fn handle_cookie_dialog(app: &mut App, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Esc => Self::close_cookie_dialog(app),
            KeyCode::Tab => app.cookie_dialog_focus = app.cookie_dialog_focus.next(),
            KeyCode::BackTab => app.cookie_dialog_focus = app.cookie_dialog_focus.previous(),
            KeyCode::Left => {
                if app.cookie_dialog_focus == CookieDialogFocus::Value {
                    if app.cookie_edit_cursor > 0 {
                        app.cookie_edit_cursor -= 1;
                    }
                } else {
                    app.cookie_dialog_focus = app.cookie_dialog_focus.previous();
                }
            }
            KeyCode::Right => {
                if app.cookie_dialog_focus == CookieDialogFocus::Value {
                    if app.cookie_edit_cursor < app.cookie_edit_value.chars().count() {
                        app.cookie_edit_cursor += 1;
                    }
                } else {
                    app.cookie_dialog_focus = app.cookie_dialog_focus.next();
                }
            }
            KeyCode::Home if app.cookie_dialog_focus == CookieDialogFocus::Value => {
                app.cookie_edit_cursor = 0;
            }
            KeyCode::End if app.cookie_dialog_focus == CookieDialogFocus::Value => {
                app.cookie_edit_cursor = app.cookie_edit_value.chars().count();
            }
            KeyCode::Backspace if app.cookie_dialog_focus == CookieDialogFocus::Value => {
                if app.cookie_edit_cursor > 0 {
                    app.cookie_edit_cursor -= 1;
                    app.cookie_edit_value.remove_char(app.cookie_edit_cursor);
                }
            }
            KeyCode::Delete if app.cookie_dialog_focus == CookieDialogFocus::Value => {
                if app.cookie_edit_cursor < app.cookie_edit_value.chars().count() {
                    app.cookie_edit_value.remove_char(app.cookie_edit_cursor);
                }
            }
            KeyCode::Char(c) if app.cookie_dialog_focus == CookieDialogFocus::Value => {
                app.cookie_edit_value.insert_char(app.cookie_edit_cursor, c);
                app.cookie_edit_cursor += 1;
            }
            KeyCode::Enter => match app.cookie_dialog_focus {
                CookieDialogFocus::Value | CookieDialogFocus::Save => Self::save_cookie_dialog(app),
                CookieDialogFocus::Delete => Self::delete_cookie_dialog(app),
                CookieDialogFocus::Cancel => Self::close_cookie_dialog(app),
            },
            _ => {}
        }

        false
    }

    pub async fn handle_key(app: &mut App, key: KeyEvent) -> bool {
        if key.code == KeyCode::Char('v')
            && key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER)
        {
            match app.clipboard.paste() {
                Ok(text) => Self::handle_paste(app, &text),
                Err(message) => app.command_message = Some(message),
            }
            return false;
        }
        // Handle command mode first
        if app.command_state.mode == CommandMode::Command {
            return Self::handle_command_mode(app, key).await;
        }

        if app.command_message.is_some() {
            app.command_message = None;
        }

        if app.cookie_dialog_visible {
            return Self::handle_cookie_dialog(app, key);
        }

        // Handle global copy shortcut (Ctrl/Cmd+C) for text selection
        let copy_modifier = key.modifiers.contains(KeyModifiers::CONTROL)
            || key.modifiers.contains(KeyModifiers::SUPER);
        if copy_modifier && key.code == KeyCode::Char('c') && app.text_selection.is_some() {
            Self::copy_selected_text(app);
            return false;
        }

        // Check for command mode trigger (: key) in normal mode
        // Allow : directly when not in any overlay and not editing
        if app.input_mode == InputMode::Normal
            && key.code == KeyCode::Char(':')
            && !app.show_environments
            && !app.show_history
            && !app.show_collections
            && !app.save_dialog_visible
            && !app.cookie_dialog_visible
            && !app.show_method_selector
            && app.header_edit_state == HeaderEditState::Selecting
            && !app.history_detail_visible
        {
            // Pre-fill command mode with current visual state
            let derived_command = app.derive_command();
            app.command_state.enter_command_mode(Some(derived_command));
            return false;
        }

        // Clear escape state on any other key press (except ESC which should be handled by overlays first)
        if app.command_state.escape_pressed && key.code != KeyCode::Esc {
            app.command_state.clear_escape();
        }

        match app.input_mode {
            InputMode::Normal => Self::handle_normal_mode(app, key).await,
            InputMode::Editing(field) => Self::handle_editing_mode(app, field, key),
        }
    }

    async fn handle_normal_mode(app: &mut App, key: KeyEvent) -> bool {
        if app.active_field == Field::Headers && app.header_edit_state != HeaderEditState::Selecting
        {
            return Self::handle_header_edit(app, key);
        }
        // Handle environments
        if app.show_environments {
            // Handle ESC first - it should always work to exit or go back
            if key.code == KeyCode::Esc {
                if app.environment_edit_state != EnvironmentEditState::Selecting {
                    app.environment_edit_state = EnvironmentEditState::Selecting;
                } else {
                    // Exit environments overlay
                    app.exit_overlay();
                }
                return false;
            }

            // Check if we're in any editing state
            if app.environment_edit_state != EnvironmentEditState::Selecting {
                // Handle editing-specific keys
                match key.code {
                    KeyCode::Enter => {
                        match app.environment_edit_state {
                            EnvironmentEditState::EditingKey => {
                                app.environment_edit_state = EnvironmentEditState::EditingValue;
                            }
                            EnvironmentEditState::EditingValue => {
                                // Save variable
                                if !app.environment_edit_key.is_empty() {
                                    let old_key = app
                                        .get_ordered_environment_variables(
                                            app.environment_selected_index,
                                        )
                                        .get(app.environment_variable_selected_index)
                                        .map(|(key, _)| key.clone());
                                    if let Err(error) = app.environment_manager.rename_variable(
                                        app.environment_selected_index,
                                        old_key.as_deref(),
                                        &app.environment_edit_key,
                                        &app.environment_edit_value,
                                    ) {
                                        app.command_message = Some(format!("{error:#}"));
                                        return false;
                                    }

                                    // Find the position of the newly added variable
                                    app.environment_variable_selected_index = app
                                        .get_ordered_environment_variables(
                                            app.environment_selected_index,
                                        )
                                        .iter()
                                        .position(|(k, _)| k == &app.environment_edit_key)
                                        .unwrap_or(0);
                                }
                                app.environment_edit_state = EnvironmentEditState::Selecting;
                            }
                            EnvironmentEditState::EditingName => {
                                // Create new environment
                                if !app.environment_edit_name.is_empty() {
                                    match app
                                        .environment_manager
                                        .add_environment(&app.environment_edit_name)
                                    {
                                        Ok(()) => {
                                            app.environment_selected_index =
                                                app.environment_manager.get_environments().len() - 1
                                        }
                                        Err(error) => {
                                            app.command_message = Some(format!("{error:#}"));
                                            return false;
                                        }
                                    }
                                }
                                app.environment_edit_state = EnvironmentEditState::Selecting;
                            }
                            _ => {}
                        }
                        return false;
                    }
                    KeyCode::Char(c) => {
                        // Allow more characters for variable names and values
                        if !c.is_control() {
                            match app.environment_edit_state {
                                EnvironmentEditState::EditingKey => {
                                    app.environment_edit_key
                                        .insert_char(app.environment_key_cursor, c);
                                    app.environment_key_cursor += 1;
                                }
                                EnvironmentEditState::EditingValue => {
                                    app.environment_edit_value
                                        .insert_char(app.environment_value_cursor, c);
                                    app.environment_value_cursor += 1;
                                }
                                EnvironmentEditState::EditingName => {
                                    app.environment_edit_name
                                        .insert_char(app.environment_name_cursor, c);
                                    app.environment_name_cursor += 1;
                                }
                                _ => {}
                            }
                        }
                        return false;
                    }
                    KeyCode::Backspace => {
                        match app.environment_edit_state {
                            EnvironmentEditState::EditingKey => {
                                if app.environment_key_cursor > 0 {
                                    app.environment_key_cursor -= 1;
                                    app.environment_edit_key
                                        .remove_char(app.environment_key_cursor);
                                }
                            }
                            EnvironmentEditState::EditingValue => {
                                if app.environment_value_cursor > 0 {
                                    app.environment_value_cursor -= 1;
                                    app.environment_edit_value
                                        .remove_char(app.environment_value_cursor);
                                }
                            }
                            EnvironmentEditState::EditingName
                                if app.environment_name_cursor > 0 =>
                            {
                                app.environment_name_cursor -= 1;
                                app.environment_edit_name
                                    .remove_char(app.environment_name_cursor);
                            }
                            _ => {}
                        }
                        return false;
                    }
                    KeyCode::Left => {
                        match app.environment_edit_state {
                            EnvironmentEditState::EditingKey => {
                                if app.environment_key_cursor > 0 {
                                    app.environment_key_cursor -= 1;
                                }
                            }
                            EnvironmentEditState::EditingValue => {
                                if app.environment_value_cursor > 0 {
                                    app.environment_value_cursor -= 1;
                                }
                            }
                            EnvironmentEditState::EditingName
                                if app.environment_name_cursor > 0 =>
                            {
                                app.environment_name_cursor -= 1;
                            }
                            _ => {}
                        }
                        return false;
                    }
                    KeyCode::Right => {
                        match app.environment_edit_state {
                            EnvironmentEditState::EditingKey => {
                                if app.environment_key_cursor
                                    < app.environment_edit_key.chars().count()
                                {
                                    app.environment_key_cursor += 1;
                                }
                            }
                            EnvironmentEditState::EditingValue => {
                                if app.environment_value_cursor
                                    < app.environment_edit_value.chars().count()
                                {
                                    app.environment_value_cursor += 1;
                                }
                            }
                            EnvironmentEditState::EditingName
                                if app.environment_name_cursor
                                    < app.environment_edit_name.chars().count() =>
                            {
                                app.environment_name_cursor += 1;
                            }
                            _ => {}
                        }
                        return false;
                    }
                    _ => return false,
                }
            }

            // If not in editing mode, handle normal navigation keys
            match key.code {
                KeyCode::Tab => {
                    // Toggle focus between environment list and variables
                    app.environments_focus = match app.environments_focus {
                        EnvironmentsFocus::List => EnvironmentsFocus::Variables,
                        EnvironmentsFocus::Variables => EnvironmentsFocus::List,
                    };
                    return false;
                }
                KeyCode::Up => {
                    match app.environments_focus {
                        EnvironmentsFocus::List => {
                            if app.environment_selected_index > 0 {
                                app.environment_selected_index -= 1;
                                // Reset variable selection when changing environment
                                app.environment_variable_selected_index = 0;
                            }
                        }
                        EnvironmentsFocus::Variables => {
                            if app.environment_variable_selected_index > 0 {
                                app.environment_variable_selected_index -= 1;
                            }
                        }
                    }
                    return false;
                }
                KeyCode::Down => {
                    match app.environments_focus {
                        EnvironmentsFocus::List => {
                            let envs_len = app.environment_manager.get_environments().len();
                            if envs_len > 0 && app.environment_selected_index < envs_len - 1 {
                                app.environment_selected_index += 1;
                                // Reset variable selection when changing environment
                                app.environment_variable_selected_index = 0;
                            }
                        }
                        EnvironmentsFocus::Variables => {
                            let vars_len = app
                                .get_ordered_environment_variables(app.environment_selected_index)
                                .len();
                            if app.environment_variable_selected_index < vars_len {
                                app.environment_variable_selected_index += 1;
                            }
                        }
                    }
                    return false;
                }
                KeyCode::Char('n') => {
                    match app.environments_focus {
                        EnvironmentsFocus::List => {
                            // Create new environment
                            app.environment_edit_state = EnvironmentEditState::EditingName;
                            app.environment_edit_name = String::new();
                            app.environment_name_cursor = 0;
                        }
                        EnvironmentsFocus::Variables => {
                            // Create new variable in the selected environment
                            if app.environment_edit_state == EnvironmentEditState::Selecting {
                                // Don't create a temporary key - just start editing directly
                                app.environment_edit_state = EnvironmentEditState::EditingKey;
                                app.environment_edit_key = String::new();
                                app.environment_edit_value = String::new();
                                app.environment_key_cursor = 0;
                                app.environment_value_cursor = 0;

                                // Set to add at the end of the list
                                let vars = app.get_ordered_environment_variables(
                                    app.environment_selected_index,
                                );
                                app.environment_variable_selected_index = vars.len();
                            }
                        }
                    }
                    return false;
                }
                KeyCode::Delete | KeyCode::Char('d') => {
                    match app.environments_focus {
                        EnvironmentsFocus::List => {
                            // Delete environment
                            if app.environment_manager.get_environments().len() > 1 {
                                if let Err(error) = app
                                    .environment_manager
                                    .delete_environment(app.environment_selected_index)
                                {
                                    app.command_message = Some(format!("{error:#}"));
                                }
                                if app.environment_selected_index > 0 {
                                    app.environment_selected_index -= 1;
                                }
                            }
                        }
                        EnvironmentsFocus::Variables => {
                            // Delete variable
                            let vars = app
                                .get_ordered_environment_variables(app.environment_selected_index);
                            if app.environment_variable_selected_index < vars.len() {
                                let (key, _) = &vars[app.environment_variable_selected_index];
                                if let Err(error) = app
                                    .environment_manager
                                    .delete_variable(app.environment_selected_index, key)
                                {
                                    app.command_message = Some(format!("{error:#}"));
                                }
                                if app.environment_variable_selected_index > 0 {
                                    app.environment_variable_selected_index -= 1;
                                }
                            }
                        }
                    }
                    return false;
                }
                KeyCode::Char('a') => {
                    if app.environments_focus == EnvironmentsFocus::List
                        && app.environment_edit_state == EnvironmentEditState::Selecting
                    {
                        // Activate the selected environment
                        if let Err(error) = app
                            .environment_manager
                            .set_active_environment(app.environment_selected_index)
                        {
                            app.command_message = Some(format!("{error:#}"));
                        }
                        return false;
                    }
                }
                KeyCode::Enter => {
                    match app.environment_edit_state {
                        EnvironmentEditState::Selecting => {
                            if app.environments_focus == EnvironmentsFocus::Variables {
                                // Start editing a variable
                                let vars = app.get_ordered_environment_variables(
                                    app.environment_selected_index,
                                );
                                if app.environment_variable_selected_index < vars.len() {
                                    let (key, value) =
                                        &vars[app.environment_variable_selected_index];
                                    app.environment_edit_state = EnvironmentEditState::EditingKey;
                                    app.environment_edit_key = key.clone();
                                    app.environment_edit_value = value.clone();
                                    app.environment_key_cursor = key.chars().count();
                                    app.environment_value_cursor = value.chars().count();
                                }
                            } else if app.environments_focus == EnvironmentsFocus::List {
                                // Activate the selected environment
                                if let Err(error) = app
                                    .environment_manager
                                    .set_active_environment(app.environment_selected_index)
                                {
                                    app.command_message = Some(format!("{error:#}"));
                                }
                            }
                        }
                        _ => {
                            // This case is handled above in the editing state section
                        }
                    }
                    return false;
                }
                _ => {}
            }
        }

        // Handle history overlay
        if app.show_history {
            if app.history_detail_visible {
                // Handle detail view
                match key.code {
                    KeyCode::Esc => {
                        app.history_detail_visible = false;
                        return false;
                    }
                    KeyCode::Tab | KeyCode::Left | KeyCode::Right => {
                        app.history_detail_focus = match app.history_detail_focus {
                            crate::app::HistoryDetailFocus::Cancel => {
                                crate::app::HistoryDetailFocus::Use
                            }
                            crate::app::HistoryDetailFocus::Use => {
                                crate::app::HistoryDetailFocus::Cancel
                            }
                        };
                        return false;
                    }
                    KeyCode::Enter => {
                        match app.history_detail_focus {
                            crate::app::HistoryDetailFocus::Cancel => {
                                app.history_detail_visible = false;
                            }
                            crate::app::HistoryDetailFocus::Use => {
                                // Use this history entry
                                let entries = app.history.get_entries();
                                let mut reversed_entries: Vec<_> = entries.iter().collect();
                                reversed_entries.reverse();

                                if let Some(entry) =
                                    reversed_entries.get(app.history_selected_index)
                                {
                                    let request = entry.request.clone();
                                    app.url = request.url;
                                    app.method = HttpMethod::parse(&request.method)
                                        .unwrap_or(HttpMethod::GET);
                                    // Replay the recorded set; new defaults may contain credentials.
                                    app.set_request_headers(request.headers, true);
                                    app.require_resolved_variables = false;
                                    app.encode_url_parameters = false;
                                    app.body = request.body.unwrap_or_default();
                                    app.body_kind = None;
                                    app.show_history = false;
                                    app.history_detail_visible = false;
                                    app.active_field = Field::Url;
                                }
                            }
                        }
                        return false;
                    }
                    _ => {}
                }
            } else {
                // Handle list view
                match key.code {
                    KeyCode::Esc => {
                        app.exit_overlay();
                        return false;
                    }
                    KeyCode::Up => {
                        if app.history_selected_index > 0 {
                            app.history_selected_index -= 1;
                        }
                        return false;
                    }
                    KeyCode::Down => {
                        let len = app.history.get_entries().len();
                        if len > 0 {
                            app.history_selected_index =
                                (app.history_selected_index + 1).min(len - 1);
                        }
                        return false;
                    }
                    KeyCode::Delete | KeyCode::Char('d') => {
                        let len = app.history.get_entries().len();
                        if app.history_selected_index < len {
                            if let Err(error) = app
                                .history
                                .delete_entry(len - 1 - app.history_selected_index)
                            {
                                app.command_message = Some(format!("{error:#}"));
                            }
                            app.history_selected_index = app
                                .history_selected_index
                                .min(app.history.get_entries().len().saturating_sub(1));
                        }
                        return false;
                    }
                    KeyCode::Enter => {
                        // Show detail view
                        app.history_detail_visible = true;
                        app.history_detail_focus = crate::app::HistoryDetailFocus::Cancel;
                        return false;
                    }
                    _ => {}
                }
            }
        }

        // Handle collections
        if app.show_collections {
            // Handle collection name editing mode
            if app.collection_edit_state != crate::app::CollectionEditState::Selecting {
                match key.code {
                    KeyCode::Char(c) => {
                        app.collection_edit_name
                            .insert_char(app.collection_name_cursor, c);
                        app.collection_name_cursor += 1;
                        return false;
                    }
                    KeyCode::Backspace => {
                        if app.collection_name_cursor > 0 {
                            app.collection_edit_name
                                .remove_char(app.collection_name_cursor - 1);
                            app.collection_name_cursor -= 1;
                        }
                        return false;
                    }
                    KeyCode::Delete => {
                        if app.collection_name_cursor < app.collection_edit_name.chars().count() {
                            app.collection_edit_name
                                .remove_char(app.collection_name_cursor);
                        }
                        return false;
                    }
                    KeyCode::Left => {
                        if app.collection_name_cursor > 0 {
                            app.collection_name_cursor -= 1;
                        }
                        return false;
                    }
                    KeyCode::Right => {
                        if app.collection_name_cursor < app.collection_edit_name.chars().count() {
                            app.collection_name_cursor += 1;
                        }
                        return false;
                    }
                    KeyCode::Home => {
                        app.collection_name_cursor = 0;
                        return false;
                    }
                    KeyCode::End => {
                        app.collection_name_cursor = app.collection_edit_name.chars().count();
                        return false;
                    }
                    KeyCode::Enter => {
                        if !app.collection_edit_name.trim().is_empty() {
                            match app.collection_edit_state {
                                crate::app::CollectionEditState::EditingName => {
                                    let new_collection = crate::models::collection::Collection {
                                        info: crate::models::collection::CollectionInfo {
                                            name: app.collection_edit_name.trim().to_string(),
                                            description: "Created collection".to_string(),
                                            created_at: jiff::Timestamp::now(),
                                        },
                                        requests: Vec::new(),
                                    };

                                    match app.collection_manager.save_collection(&new_collection) {
                                        Ok(()) => {
                                            app.selected_collection = Some(new_collection.info.name)
                                        }
                                        Err(error) => {
                                            app.command_message = Some(format!("{error:#}"));
                                            return false;
                                        }
                                    }
                                }
                                crate::app::CollectionEditState::EditingImportPath => {
                                    let import_path = app.collection_edit_name.trim().to_string();
                                    match crate::app::command::CommandExecutor::execute(
                                        app,
                                        crate::app::command::Command::Import {
                                            target: crate::app::command::ImportTarget::Auto {
                                                path: import_path,
                                            },
                                        },
                                    )
                                    .await
                                    {
                                        Ok(message) => {
                                            app.command_message = Some(message);
                                        }
                                        Err(e) => {
                                            app.command_message = Some(format!("Error: {e:#}"));
                                        }
                                    }
                                }
                                crate::app::CollectionEditState::Selecting => {}
                            }
                        }
                        // Reset editing state
                        app.collection_edit_state = crate::app::CollectionEditState::Selecting;
                        app.collection_edit_name.clear();
                        app.collection_name_cursor = 0;
                        return false;
                    }
                    KeyCode::Esc => {
                        // Cancel editing
                        app.collection_edit_state = crate::app::CollectionEditState::Selecting;
                        app.collection_edit_name.clear();
                        app.collection_name_cursor = 0;
                        return false;
                    }
                    _ => return false,
                }
            }

            match key.code {
                KeyCode::Char('n') => {
                    // Enter inline editing mode for new collection name
                    app.collection_edit_state = crate::app::CollectionEditState::EditingName;
                    app.collection_edit_name.clear();
                    app.collection_name_cursor = 0;
                    return false;
                }
                KeyCode::Char('i') => {
                    if app.collection_view == CollectionView::List {
                        app.collection_edit_state =
                            crate::app::CollectionEditState::EditingImportPath;
                        app.collection_edit_name.clear();
                        app.collection_name_cursor = 0;
                    }
                    return false;
                }
                KeyCode::Delete | KeyCode::Char('d') => {
                    if let Some(name) = app
                        .get_ordered_collection_names()
                        .get(app.collection_selected_index)
                        .cloned()
                    {
                        if app.collection_view == CollectionView::List {
                            if let Err(error) = app.collection_manager.delete_collection(&name) {
                                app.command_message = Some(format!("{error:#}"));
                            }
                            app.collection_selected_index = app.collection_selected_index.min(
                                app.collection_manager
                                    .get_collections()
                                    .len()
                                    .saturating_sub(1),
                            );
                        }
                    }
                    return false;
                }
                KeyCode::Char('R') => {
                    let target = if app.collection_view == CollectionView::List {
                        app.get_ordered_collection_names()
                            .get(app.collection_selected_index)
                            .cloned()
                    } else {
                        app.selected_collection.clone()
                    };

                    if let Some(collection_name) = target {
                        let requests = Self::get_requests_in_collection(app, &collection_name);
                        let run_name = format!("collection '{}'", collection_name);
                        app.start_batch(&run_name, requests);
                        app.exit_overlay();
                        app.collection_view = CollectionView::List;
                        app.selected_collection = None;
                        app.active_field = Field::Url;
                    }
                    return false;
                }
                KeyCode::Esc => {
                    match app.collection_view {
                        CollectionView::List => {
                            app.exit_overlay();
                        }
                        CollectionView::Requests => {
                            app.collection_view = CollectionView::List;
                            app.selected_collection = None;
                        }
                    }
                    return false;
                }
                KeyCode::Enter => {
                    if app.collection_view == CollectionView::List {
                        if let Some(collection_name) = app
                            .get_ordered_collection_names()
                            .get(app.collection_selected_index)
                            .cloned()
                        {
                            app.selected_collection = Some(collection_name);
                            app.collection_view = CollectionView::Requests;
                            app.request_selected_index = 0;
                        }
                    } else if let Some(request) = Self::get_selected_request(app) {
                        if !Self::apply_saved_request(app, &request) {
                            return false;
                        }
                        app.exit_overlay();
                        app.collection_view = CollectionView::List;
                        app.selected_collection = None;
                        app.active_field = Field::Url;
                    }
                    return false;
                }
                KeyCode::Char('r') => {
                    if app.collection_view == CollectionView::Requests {
                        if let Some(request) = Self::get_selected_request(app) {
                            if !Self::apply_saved_request(app, &request) {
                                return false;
                            }
                            app.exit_overlay();
                            app.collection_view = CollectionView::List;
                            app.selected_collection = None;
                            app.active_field = Field::Url;
                            app.send_request_async();
                        }
                    }
                    return false;
                }
                KeyCode::Char('f') => {
                    if app.collection_view == CollectionView::Requests {
                        let (folder_name, requests) = Self::get_selected_folder_requests(app);
                        if let Some(folder_name) = folder_name {
                            let run_name = format!("folder '{}'", folder_name);
                            app.start_batch(&run_name, requests);
                            app.exit_overlay();
                            app.collection_view = CollectionView::List;
                            app.selected_collection = None;
                            app.active_field = Field::Url;
                        }
                    }
                    return false;
                }
                KeyCode::Up => {
                    match app.collection_view {
                        CollectionView::List => {
                            if app.collection_selected_index > 0 {
                                app.collection_selected_index -= 1;
                            }
                        }
                        CollectionView::Requests => {
                            if let Some(collection_name) = &app.selected_collection {
                                if app
                                    .collection_manager
                                    .get_collection(collection_name)
                                    .is_some()
                                    && app.request_selected_index > 0
                                {
                                    app.request_selected_index -= 1;
                                }
                            }
                        }
                    }
                    return false;
                }
                KeyCode::Down => {
                    match app.collection_view {
                        CollectionView::List => {
                            let len = app.collection_manager.get_collections().len();
                            if len > 0 {
                                app.collection_selected_index =
                                    (app.collection_selected_index + 1) % len;
                            }
                        }
                        CollectionView::Requests => {
                            if let Some(collection_name) = &app.selected_collection {
                                if let Some(collection) =
                                    app.collection_manager.get_collection(collection_name)
                                {
                                    let len = collection.requests.len();
                                    if len > 0 {
                                        app.request_selected_index =
                                            (app.request_selected_index + 1) % len;
                                    }
                                }
                            }
                        }
                    }
                    return false;
                }
                _ => {}
            }
        }

        // Handle method selector
        if app.show_method_selector {
            match key.code {
                KeyCode::Esc => {
                    app.show_method_selector = false;
                    return false;
                }
                KeyCode::Enter => {
                    let methods = HttpMethod::all();
                    app.method = methods[app.selector_method_index];
                    app.show_method_selector = false;
                    return false;
                }
                KeyCode::Up => {
                    if app.selector_method_index > 0 {
                        app.selector_method_index -= 1;
                    }
                    return false;
                }
                KeyCode::Down => {
                    let methods = HttpMethod::all();
                    app.selector_method_index = (app.selector_method_index + 1) % methods.len();
                    return false;
                }
                _ => return false,
            }
        }

        // Handle save dialog
        if app.save_dialog_visible {
            match key.code {
                KeyCode::Esc => {
                    app.save_dialog_visible = false;
                    return false;
                }
                KeyCode::Enter => {
                    let collection_name = app
                        .get_ordered_collection_names()
                        .get(app.save_dialog_selected_index)
                        .cloned();

                    if let Some(name) = collection_name {
                        if let Err(e) = app.save_to_collection(&name) {
                            app.command_message = Some(format!("Save failed: {e:#}"));
                        }
                    }
                    app.save_dialog_visible = false;
                    return false;
                }
                KeyCode::Up => {
                    if app.save_dialog_selected_index > 0 {
                        app.save_dialog_selected_index -= 1;
                    }
                    return false;
                }
                KeyCode::Down => {
                    let len = app.collection_manager.get_collections().len();
                    if len > 0 {
                        app.save_dialog_selected_index = (app.save_dialog_selected_index + 1) % len;
                    }
                    return false;
                }
                _ => return false,
            }
        }

        // Only handle header-specific keys when Headers field is active
        if app.active_field == Field::Headers {
            match key.code {
                KeyCode::Char('n') => {
                    // Only handle 'n' for new header when not editing
                    if app.header_edit_state == HeaderEditState::Selecting {
                        debug!("Adding new header");
                        app.selected_header_index = app.get_ordered_headers().len();
                        app.header_edit_state = HeaderEditState::EditingKey;
                        app.header_edit_key = String::new();
                        app.header_edit_value = String::new();
                        app.header_key_cursor = 0;
                        app.header_value_cursor = 0;
                    } else {
                        // When editing, insert 'n' into the text
                        match app.header_edit_state {
                            HeaderEditState::EditingKey => {
                                app.header_edit_key.insert_char(app.header_key_cursor, 'n');
                                app.header_key_cursor += 1;
                            }
                            HeaderEditState::EditingValue => {
                                app.header_edit_value
                                    .insert_char(app.header_value_cursor, 'n');
                                app.header_value_cursor += 1;
                            }
                            _ => {}
                        }
                    }
                    return false;
                }
                KeyCode::Delete | KeyCode::Char('d') => {
                    // Only handle 'd' for delete when not editing
                    if app.header_edit_state == HeaderEditState::Selecting {
                        if let Some((key, _)) =
                            app.get_ordered_headers().get(app.selected_header_index)
                        {
                            debug!("Deleting header: {}", key);
                            app.headers.remove(key);
                            app.header_enabled.remove(key);
                            if app.selected_header_index > 0 {
                                app.selected_header_index -= 1;
                            }
                        }
                    } else {
                        // When editing, insert 'd' into the text
                        match app.header_edit_state {
                            HeaderEditState::EditingKey => {
                                app.header_edit_key.insert_char(app.header_key_cursor, 'd');
                                app.header_key_cursor += 1;
                            }
                            HeaderEditState::EditingValue => {
                                app.header_edit_value
                                    .insert_char(app.header_value_cursor, 'd');
                                app.header_value_cursor += 1;
                            }
                            _ => {}
                        }
                    }
                    return false;
                }
                KeyCode::Char(' ') => {
                    if let Some((key, _)) = app.get_ordered_headers().get(app.selected_header_index)
                    {
                        let current_state = app.header_enabled.get(key).copied().unwrap_or(true);
                        app.header_enabled.insert(key.clone(), !current_state);
                        debug!("Toggled header '{}' to {}", key, !current_state);
                    }
                    return false;
                }
                KeyCode::Up => {
                    if app.selected_header_index > 0 {
                        app.selected_header_index -= 1;
                        debug!("Header up: {}", app.selected_header_index);
                    }
                    return false;
                }
                KeyCode::Down => {
                    let total_items = app.get_ordered_headers().len();
                    if app.selected_header_index < total_items.saturating_sub(1) {
                        app.selected_header_index += 1;
                        debug!("Header down: {}/{}", app.selected_header_index, total_items);
                    }
                    return false;
                }
                _ => {}
            }
        }

        // Rest of the normal mode handling...
        match key.code {
            KeyCode::Tab => {
                if app.header_edit_state == HeaderEditState::EditingKey {
                    app.header_edit_state = HeaderEditState::EditingValue;
                    app.header_value_cursor = app.header_edit_value.chars().count();
                } else {
                    let context = app.get_navigation_context();
                    app.active_field = app.active_field.next(context);
                }
                false
            }
            KeyCode::BackTab => {
                if app.header_edit_state == HeaderEditState::EditingValue {
                    app.header_edit_state = HeaderEditState::EditingKey;
                    app.header_key_cursor = app.header_edit_key.chars().count();
                } else {
                    let context = app.get_navigation_context();
                    app.active_field = app.active_field.previous(context);
                    if app.maximized_panel != Some(app.active_field) {
                        app.maximized_panel = None;
                    }
                }
                false
            }
            KeyCode::Char(c) => {
                // Quick navigation shortcuts in Visual mode (main screen only)
                if app.input_mode == InputMode::Normal
                    && !app.show_environments
                    && !app.show_history
                    && !app.show_collections
                    && !app.save_dialog_visible
                    && !app.show_method_selector
                    && app.header_edit_state == HeaderEditState::Selecting
                {
                    if c.eq_ignore_ascii_case(&'c') && Self::is_copyable_field(app.active_field) {
                        Self::copy_field_value(app);
                        return false;
                    }

                    if c.eq_ignore_ascii_case(&'m') && Self::is_maximizable_field(app.active_field)
                    {
                        app.maximized_panel = if app.maximized_panel == Some(app.active_field) {
                            None
                        } else {
                            Some(app.active_field)
                        };
                        return false;
                    }

                    match c.to_ascii_uppercase() {
                        'C' => {
                            // Open Collections overlay
                            app.show_collections = true;
                            app.show_environments = false;
                            app.show_history = false;
                            app.collection_selected_index = 0;
                            app.collections_focus = CollectionsFocus::List;
                            app.active_field = Field::Collections;
                            return false;
                        }
                        'E' => {
                            // Open Environments overlay
                            app.show_environments = true;
                            app.show_collections = false;
                            app.show_history = false;
                            app.environment_selected_index = 0;
                            app.environment_variable_selected_index = 0;
                            app.environments_focus = EnvironmentsFocus::List;
                            app.active_field = Field::Environments;
                            return false;
                        }
                        'Y' => {
                            // Open History overlay
                            app.show_history = true;
                            app.show_collections = false;
                            app.show_environments = false;
                            app.history_selected_index = 0;
                            app.active_field = Field::History;
                            return false;
                        }
                        'Q' => {
                            // Quit
                            return true;
                        }
                        'M' => {
                            // Focus Method field and open selector
                            app.active_field = Field::Method;
                            app.show_method_selector = true;
                            app.selector_method_index = HttpMethod::all()
                                .iter()
                                .position(|&m| m == app.method)
                                .unwrap_or(0);
                            return false;
                        }
                        'U' => {
                            // Focus and edit URL field
                            app.active_field = Field::Url;
                            app.input_mode = InputMode::Editing(Field::Url);
                            app.cursor_position = app.url.chars().count();
                            return false;
                        }
                        'G' => {
                            // Send request immediately
                            if !app.url.is_empty() {
                                debug!("Sending request");
                                app.send_request_async();
                            }
                            return false;
                        }
                        'A' => {
                            // Add request to collection
                            if app.collection_manager.get_collections().is_empty() {
                                let default_collection =
                                    crate::models::collection::create_default_collection();
                                let _ = app.collection_manager.save_collection(&default_collection);
                            }
                            app.save_dialog_visible = true;
                            app.save_dialog_selected_index = 0;
                            app.show_collections = false;
                            return false;
                        }
                        'H' => {
                            // Focus Headers field
                            app.active_field = Field::Headers;
                            return false;
                        }
                        'R' => {
                            // Focus and edit Request Body field
                            app.active_field = Field::RequestBody;
                            app.input_mode = InputMode::Editing(Field::RequestBody);
                            app.cursor_position = app.body.chars().count();
                            return false;
                        }
                        _ => {} // Not a shortcut, continue to header editing
                    }
                }

                // Header editing logic
                match app.header_edit_state {
                    HeaderEditState::EditingKey => {
                        app.header_edit_key.insert_char(app.header_key_cursor, c);
                        app.header_key_cursor += 1;
                    }
                    HeaderEditState::EditingValue => {
                        app.header_edit_value
                            .insert_char(app.header_value_cursor, c);
                        app.header_value_cursor += 1;
                    }
                    _ => {}
                }
                false
            }
            KeyCode::Backspace => {
                match app.header_edit_state {
                    HeaderEditState::EditingKey => {
                        if app.header_key_cursor > 0 {
                            app.header_key_cursor -= 1;
                            app.header_edit_key.remove_char(app.header_key_cursor);
                        }
                    }
                    HeaderEditState::EditingValue if app.header_value_cursor > 0 => {
                        app.header_value_cursor -= 1;
                        app.header_edit_value.remove_char(app.header_value_cursor);
                    }
                    _ => {}
                }
                false
            }
            KeyCode::Esc => {
                if app.active_field == Field::ResponseCookies && app.response_cookies_detail_visible
                {
                    Self::close_cookie_dialog(app);
                    return false;
                }

                if app.header_edit_state != HeaderEditState::Selecting {
                    app.header_edit_state = HeaderEditState::Selecting;
                    app.header_key_cursor = 0;
                    app.header_value_cursor = 0;
                } else if !app.show_environments
                    && !app.show_history
                    && !app.show_collections
                    && !app.save_dialog_visible
                    && !app.show_method_selector
                    && !app.history_detail_visible
                {
                    app.command_state.handle_escape();
                }
                false
            }
            KeyCode::Enter => {
                if app.input_mode == InputMode::Normal && app.active_field == Field::SendButton {
                    if !app.url.is_empty() {
                        debug!("Sending request");
                        app.send_request_async();
                    } else {
                        debug!("Cannot send request: URL is empty");
                    }
                }
                match app.active_field {
                    Field::Url | Field::RequestBody => {
                        app.input_mode = InputMode::Editing(app.active_field);
                        app.cursor_position = match app.active_field {
                            Field::Url => app.url.chars().count(),
                            Field::RequestBody => app.body.chars().count(),
                            _ => 0,
                        };
                    }
                    Field::Headers => {
                        match app.header_edit_state {
                            HeaderEditState::Selecting => {
                                if let Some((key, value)) =
                                    app.get_ordered_headers().get(app.selected_header_index)
                                {
                                    app.header_edit_state = HeaderEditState::EditingKey;
                                    app.header_edit_key = key.clone();
                                    app.header_edit_value = value.clone();
                                    app.header_key_cursor = key.chars().count();
                                    app.header_value_cursor = value.chars().count();
                                }
                            }
                            HeaderEditState::EditingKey => {
                                // Remove the temporary key before moving to value
                                if let Some((key, _)) =
                                    app.get_ordered_headers().get(app.selected_header_index)
                                {
                                    if key.starts_with("zzz_new_header_") {
                                        app.headers.remove(key);
                                    }
                                }
                                app.header_edit_state = HeaderEditState::EditingValue;
                            }
                            HeaderEditState::EditingValue => {
                                if !app.header_edit_key.is_empty() {
                                    app.headers.insert(
                                        app.header_edit_key.clone(),
                                        app.header_edit_value.clone(),
                                    );
                                    app.header_enabled.insert(app.header_edit_key.clone(), true);
                                    // Keep selection on the newly added header
                                    app.selected_header_index = app
                                        .get_ordered_headers()
                                        .iter()
                                        .position(|(k, _)| k == &app.header_edit_key)
                                        .unwrap_or(0);
                                }
                                app.header_edit_state = HeaderEditState::Selecting;
                            }
                        }
                    }
                    Field::NavPanel => match app.nav_selected {
                        NavItem::Collections => {
                            app.show_collections = true;
                            app.show_history = false;
                            app.show_environments = false;
                            app.collections_focus = CollectionsFocus::List;
                            app.collection_selected_index = 0;
                            app.input_mode = InputMode::Normal;
                            app.active_field = Field::Collections;
                        }
                        NavItem::Environments => {
                            app.show_environments = true;
                            app.show_collections = false;
                            app.show_history = false;
                            app.environment_selected_index = 0;
                            app.environment_variable_selected_index = 0;
                            app.environments_focus = EnvironmentsFocus::List;
                            app.input_mode = InputMode::Normal;
                            app.active_field = Field::NavPanel;
                        }
                        NavItem::History => {
                            app.show_history = true;
                            app.show_collections = false;
                            app.show_environments = false;
                            app.history_selected_index = 0;
                            app.input_mode = InputMode::Normal;
                            app.active_field = Field::History;
                        }
                        NavItem::Quit => return true,
                    },
                    Field::History => {
                        // Show detail view
                        app.history_detail_visible = true;
                        app.history_detail_focus = crate::app::HistoryDetailFocus::Cancel;
                    }
                    Field::ResponseCookies => {
                        if !Self::get_response_cookies(app).is_empty() {
                            Self::open_cookie_dialog(app);
                        }
                    }
                    Field::Collections => {
                        if let Some(collection_name) = app
                            .get_ordered_collection_names()
                            .get(app.collection_selected_index)
                            .cloned()
                        {
                            app.selected_collection = Some(collection_name);
                            app.collection_view = CollectionView::Requests;
                            app.request_selected_index = 0;
                        }
                    }
                    Field::Method => {
                        if app.show_method_selector {
                            if let Some(method) = HttpMethod::all().get(app.selector_method_index) {
                                app.method = *method;
                                app.show_method_selector = false;
                            }
                        } else {
                            app.show_method_selector = true;
                            app.selector_method_index = HttpMethod::all()
                                .iter()
                                .position(|&m| m == app.method)
                                .unwrap_or(0);
                        }
                    }
                    Field::SaveButton => {
                        // If no collections exist, create default collection first
                        if app.collection_manager.get_collections().is_empty() {
                            let default_collection =
                                crate::models::collection::create_default_collection();
                            let _ = app.collection_manager.save_collection(&default_collection);
                        }

                        app.save_dialog_visible = true;
                        app.save_dialog_selected_index = 0;
                        app.show_collections = false;
                    }
                    _ => {}
                }
                false
            }
            KeyCode::Up => {
                match app.active_field {
                    Field::Headers => {
                        if app.selected_header_index > 0 {
                            app.selected_header_index -= 1;
                            debug!("Header up: {}", app.selected_header_index);
                        }
                    }
                    Field::Method => {
                        if app.show_method_selector {
                            let methods = HttpMethod::all();
                            if app.selector_method_index > 0 {
                                app.selector_method_index -= 1;
                            } else {
                                app.selector_method_index = methods.len() - 1;
                            }
                        }
                    }
                    Field::NavPanel => {
                        let items = NavItem::all();
                        let current_idx = items
                            .iter()
                            .position(|&item| item == app.nav_selected)
                            .unwrap_or(0);
                        app.nav_selected = items[if current_idx > 0 {
                            current_idx - 1
                        } else {
                            items.len() - 1
                        }];
                    }
                    Field::History => {
                        if app.history_selected_index > 0 {
                            app.history_selected_index -= 1;
                        }
                    }
                    Field::Collections => {
                        if app.collection_selected_index > 0 {
                            app.collection_selected_index -= 1;
                        }
                    }
                    Field::RequestBody => {
                        if app.request_body_scroll > 0 {
                            app.request_body_scroll -= 1;
                        }
                    }
                    Field::ResponseHeaders => {
                        if app.response_headers_scroll > 0 {
                            app.response_headers_scroll -= 1;
                        }
                    }
                    Field::ResponseCookies => {
                        if app.response_cookies_selected_index > 0 {
                            app.response_cookies_selected_index -= 1;
                        }
                    }
                    Field::ResponseBody if app.response_scroll > 0 => {
                        app.response_scroll -= 1;
                    }
                    _ => {}
                }
                false
            }
            KeyCode::Down => {
                match app.active_field {
                    Field::Headers => {
                        // Allow going one past the current headers for the placeholder
                        let total_items = app.get_ordered_headers().len() + 1;
                        if app.selected_header_index < total_items - 1 {
                            app.selected_header_index += 1;
                            debug!("Header down: {}/{}", app.selected_header_index, total_items);
                        }
                    }
                    Field::Method => {
                        if app.show_method_selector {
                            let methods = HttpMethod::all();
                            app.selector_method_index =
                                (app.selector_method_index + 1) % methods.len();
                        }
                    }
                    Field::NavPanel => {
                        let items = NavItem::all();
                        let current_idx = items
                            .iter()
                            .position(|&item| item == app.nav_selected)
                            .unwrap_or(0);
                        app.nav_selected = items[(current_idx + 1) % items.len()];
                    }
                    Field::History => {
                        let len = app.history.get_entries().len();
                        if len > 0 {
                            app.history_selected_index = (app.history_selected_index + 1) % len;
                        }
                    }
                    Field::Collections => {
                        let len = app.collection_manager.get_collections().len();
                        if len > 0 {
                            app.collection_selected_index =
                                (app.collection_selected_index + 1) % len;
                        }
                    }
                    Field::RequestBody => {
                        app.request_body_scroll = app.request_body_scroll.saturating_add(1);
                    }
                    Field::ResponseHeaders => {
                        app.response_headers_scroll = app.response_headers_scroll.saturating_add(1);
                    }
                    Field::ResponseCookies => {
                        let len = Self::get_response_cookies(app).len();
                        if len > 0 {
                            app.response_cookies_selected_index =
                                (app.response_cookies_selected_index + 1).min(len - 1);
                        }
                    }
                    Field::ResponseBody => {
                        app.response_scroll = app.response_scroll.saturating_add(1);
                    }
                    _ => {}
                }
                false
            }
            _ => false,
        }
    }

    fn handle_header_edit(app: &mut App, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Esc => app.header_edit_state = HeaderEditState::Selecting,
            KeyCode::Enter if app.header_edit_state == HeaderEditState::EditingValue => {
                let name = app.header_edit_key.trim().to_string();
                if reqwest::header::HeaderName::from_bytes(name.as_bytes()).is_err()
                    || reqwest::header::HeaderValue::from_str(&app.header_edit_value).is_err()
                {
                    app.command_message = Some("Invalid header name or value".to_string());
                    return false;
                }
                if let Some((previous, _)) =
                    app.get_ordered_headers().get(app.selected_header_index)
                {
                    app.headers.remove(previous);
                    app.header_enabled.remove(previous);
                }
                app.headers
                    .retain(|key, _| !key.eq_ignore_ascii_case(&name));
                app.header_enabled
                    .retain(|key, _| !key.eq_ignore_ascii_case(&name));
                app.headers
                    .insert(name.clone(), app.header_edit_value.clone());
                app.header_enabled.insert(name.clone(), true);
                app.selected_header_index = app
                    .get_ordered_headers()
                    .iter()
                    .position(|(key, _)| key == &name)
                    .unwrap_or(0);
                app.header_edit_state = HeaderEditState::Selecting;
            }
            KeyCode::Enter | KeyCode::Tab => app.header_edit_state = HeaderEditState::EditingValue,
            KeyCode::BackTab => app.header_edit_state = HeaderEditState::EditingKey,
            _ => {
                let (text, cursor) = if app.header_edit_state == HeaderEditState::EditingKey {
                    (&mut app.header_edit_key, &mut app.header_key_cursor)
                } else {
                    (&mut app.header_edit_value, &mut app.header_value_cursor)
                };
                match key.code {
                    KeyCode::Char(ch) if !ch.is_control() => {
                        text.insert_char(*cursor, ch);
                        *cursor += 1;
                    }
                    KeyCode::Left => *cursor = cursor.saturating_sub(1),
                    KeyCode::Right => *cursor = (*cursor + 1).min(text.chars().count()),
                    KeyCode::Home => *cursor = 0,
                    KeyCode::End => *cursor = text.chars().count(),
                    KeyCode::Backspace if *cursor > 0 => {
                        *cursor -= 1;
                        text.remove_char(*cursor);
                    }
                    KeyCode::Delete => text.remove_char(*cursor),
                    _ => {}
                }
            }
        }
        false
    }

    fn move_body_cursor_up(body: &str, cursor_position: usize) -> usize {
        let chars: Vec<char> = body.chars().collect();
        let cursor_position = cursor_position.min(body.chars().count());
        let line_start = chars[..cursor_position]
            .iter()
            .rposition(|&ch| ch == '\n')
            .map(|index| index + 1)
            .unwrap_or(0);

        if line_start == 0 {
            return cursor_position;
        }

        let column = cursor_position - line_start;
        let previous_line_end = line_start - 1;
        let previous_line_start = chars[..previous_line_end]
            .iter()
            .rposition(|&ch| ch == '\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        let previous_line_len = previous_line_end - previous_line_start;

        previous_line_start + column.min(previous_line_len)
    }

    fn move_body_cursor_down(body: &str, cursor_position: usize) -> usize {
        let chars: Vec<char> = body.chars().collect();
        let cursor_position = cursor_position.min(body.chars().count());
        let line_start = chars[..cursor_position]
            .iter()
            .rposition(|&ch| ch == '\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        let column = cursor_position - line_start;
        let line_end = chars[cursor_position..]
            .iter()
            .position(|&ch| ch == '\n')
            .map(|index| cursor_position + index)
            .unwrap_or(body.chars().count());

        if line_end == body.chars().count() {
            return cursor_position;
        }

        let next_line_start = line_end + 1;
        let next_line_end = chars[next_line_start..]
            .iter()
            .position(|&ch| ch == '\n')
            .map(|index| next_line_start + index)
            .unwrap_or(body.chars().count());
        let next_line_len = next_line_end - next_line_start;

        next_line_start + column.min(next_line_len)
    }

    fn handle_editing_mode(app: &mut App, field: Field, key: KeyEvent) -> bool {
        // Handle selection with Shift + Arrow keys
        if field == Field::Url && key.modifiers.contains(KeyModifiers::SHIFT) {
            match key.code {
                KeyCode::Left => {
                    if app.selection_start.is_none() {
                        app.selection_start = Some(app.cursor_position);
                    }
                    if app.cursor_position > 0 {
                        app.cursor_position -= 1;
                    }
                    return false;
                }
                KeyCode::Right => {
                    if app.selection_start.is_none() {
                        app.selection_start = Some(app.cursor_position);
                    }
                    if app.cursor_position < app.url.chars().count() {
                        app.cursor_position += 1;
                    }
                    return false;
                }
                _ => {}
            }
        }

        // Keyboard URL selection is separate from mouse selection.
        if field == Field::Url
            && key.code == KeyCode::Char('c')
            && key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER)
        {
            if let Some(start) = app.selection_start {
                let cursor = app.cursor_position.min(app.url.chars().count());
                let start = start.min(app.url.chars().count());
                let selected =
                    text::slice(&app.url, start.min(cursor), start.max(cursor)).to_string();
                Self::copy_text(app, &selected);
            }
            return false;
        }

        // Clear selection on other keys
        if key.modifiers.is_empty()
            || key.modifiers.contains(KeyModifiers::CONTROL)
            || key.modifiers.contains(KeyModifiers::SUPER)
        {
            app.selection_start = None;
        }

        // Rest of the key handling...
        match key.code {
            KeyCode::Esc => {
                app.input_mode = InputMode::Normal;
                app.selection_start = None;
                app.cursor_position = 0;
                false
            }
            KeyCode::Enter => match field {
                Field::RequestBody => {
                    app.body.insert_char(app.cursor_position, '\n');
                    app.body_kind = None;
                    app.cursor_position += 1;
                    app.headers
                        .insert("Content-Length".to_string(), app.body.len().to_string());
                    false
                }
                _ => {
                    app.input_mode = InputMode::Normal;
                    app.cursor_position = 0;
                    false
                }
            },
            KeyCode::Tab => {
                if field == Field::RequestBody {
                    app.body.insert_text(app.cursor_position, "    ");
                    app.body_kind = None;
                    app.cursor_position += 4;
                    false
                } else {
                    app.input_mode = InputMode::Normal;
                    false
                }
            }
            KeyCode::Char(c) => {
                match field {
                    Field::Url => {
                        app.url.insert_char(app.cursor_position, c);
                        app.cursor_position += 1;
                    }
                    Field::RequestBody => {
                        app.body.insert_char(app.cursor_position, c);
                        app.body_kind = None;
                        app.cursor_position += 1;
                    }
                    _ => {}
                }
                false
            }
            KeyCode::Backspace => {
                match field {
                    Field::Url => {
                        if app.cursor_position > 0 {
                            app.cursor_position -= 1;
                            app.url.remove_char(app.cursor_position);
                        }
                    }
                    Field::RequestBody if app.cursor_position > 0 => {
                        app.cursor_position -= 1;
                        app.body.remove_char(app.cursor_position);
                        app.body_kind = None;
                    }
                    _ => {}
                }
                false
            }
            KeyCode::Right => {
                let max_pos = match field {
                    Field::Url => app.url.chars().count(),
                    Field::RequestBody => app.body.chars().count(),
                    _ => app.cursor_position,
                };
                app.cursor_position = (app.cursor_position + 1).min(max_pos);
                false
            }
            KeyCode::Left => {
                if app.cursor_position > 0 {
                    app.cursor_position -= 1;
                }
                false
            }
            KeyCode::Up if field == Field::RequestBody => {
                app.cursor_position = Self::move_body_cursor_up(&app.body, app.cursor_position);
                false
            }
            KeyCode::Down if field == Field::RequestBody => {
                app.cursor_position = Self::move_body_cursor_down(&app.body, app.cursor_position);
                false
            }
            _ => false,
        }
    }

    async fn handle_command_mode(app: &mut App, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                app.command_state.clear_input();
                false
            }
            KeyCode::Esc => {
                app.command_state.exit_command_mode();
                app.command_message = None;
                false
            }
            KeyCode::Enter => {
                let command_text = app.command_state.input.clone();
                app.command_state.add_to_history(command_text.clone());

                match CommandParser::parse(&command_text) {
                    Ok(command) => {
                        match command {
                            super::Command::Quit => {
                                app.command_state.clear_command();
                                app.command_state.exit_command_mode();
                                return true; // Signal quit
                            }
                            _ => match CommandExecutor::execute(app, command).await {
                                Ok(message) => {
                                    app.command_message = Some(message);
                                }
                                Err(e) => {
                                    app.command_message = Some(format!("Error: {e:#}"));
                                }
                            },
                        }
                    }
                    Err(e) => {
                        app.command_message = Some(format!("Error: {e:#}"));
                    }
                }

                // Clear and exit command mode after successful execution
                app.command_state.clear_command();
                app.command_state.exit_command_mode();
                false
            }
            KeyCode::Up => {
                app.command_state.navigate_history(true);
                app.sync_visual_from_command();
                false
            }
            KeyCode::Down => {
                app.command_state.navigate_history(false);
                app.sync_visual_from_command();
                false
            }
            KeyCode::Left => {
                app.command_state.move_cursor(-1);
                false
            }
            KeyCode::Right => {
                app.command_state.move_cursor(1);
                false
            }
            KeyCode::Home => {
                app.command_state.cursor = 0;
                false
            }
            KeyCode::End => {
                app.command_state.cursor = app.command_state.input.chars().count();
                false
            }
            KeyCode::Backspace => {
                app.command_state.delete_char();
                app.sync_visual_from_command();
                false
            }
            KeyCode::Delete => {
                if app.command_state.cursor < app.command_state.input.chars().count() {
                    app.command_state
                        .input
                        .remove_char(app.command_state.cursor);
                }
                app.sync_visual_from_command();
                false
            }
            KeyCode::Char(c) => {
                app.command_state.insert_char(c);
                app.sync_visual_from_command();
                false
            }
            _ => false,
        }
    }

    pub fn handle_mouse(app: &mut App, mouse: MouseEvent) -> bool {
        debug!(
            "Mouse event: {:?} at ({}, {})",
            mouse.kind, mouse.column, mouse.row
        );

        let x = mouse.column;
        let y = mouse.row;

        // Handle right-click to copy selected text or current field value
        if let MouseEventKind::Down(MouseButton::Right) = mouse.kind {
            Self::update_field_focus_from_bounds(app, x, y);
            if app.text_selection.is_some() {
                Self::copy_selected_text(app);
            } else {
                Self::copy_field_value(app);
            }
            return false;
        }

        // Update hover state for visual feedback
        let url_hit = Self::contains(app.widget_bounds.url_box, x, y);
        let request_body_hit = Self::contains(app.widget_bounds.request_body_box, x, y);
        let response_body_hit = Self::contains(app.widget_bounds.response_body_box, x, y);

        let is_in_text_area = url_hit || request_body_hit || response_body_hit;

        app.hovered_region = if url_hit {
            Some(SelectableRegion::Url)
        } else if request_body_hit {
            Some(SelectableRegion::RequestBody)
        } else if response_body_hit {
            Some(SelectableRegion::ResponseBody)
        } else {
            None
        };

        // Handle mouse down to start text selection
        if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
            if is_in_text_area {
                // Start text selection if clicking in a text area
                Self::start_text_selection(app, x, y);
            } else {
                // Clear selection if clicking outside text areas
                app.text_selection = None;
            }
        }

        // Handle drag events - update text selection
        if let MouseEventKind::Drag(MouseButton::Left) = mouse.kind {
            Self::update_text_selection(app, x, y);
            return false;
        }

        // Handle mouse up - keep selection but update focus
        if let MouseEventKind::Up(MouseButton::Left) = mouse.kind {
            Self::update_field_focus_from_bounds(app, x, y);
            if let Some(selection) = app.text_selection.as_ref() {
                if !selection.is_empty() {
                    Self::copy_selected_text(app);
                }
            }
            return false;
        }

        // Handle left-click for field focus and actions
        if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
            debug!("Left click at x={}, y={}", x, y);

            // Check nav items first
            for (i, &item) in NavItem::all().iter().enumerate() {
                if Self::contains(app.widget_bounds.nav_items[i], x, y) {
                    app.active_field = Field::NavPanel;
                    app.nav_selected = item;

                    // Trigger the nav item action
                    match item {
                        NavItem::Collections => {
                            app.show_collections = !app.show_collections;
                            if app.show_collections {
                                app.show_environments = false;
                                app.show_history = false;
                            }
                        }
                        NavItem::Environments => {
                            app.show_environments = !app.show_environments;
                            if app.show_environments {
                                app.show_collections = false;
                                app.show_history = false;
                            }
                        }
                        NavItem::History => {
                            app.show_history = !app.show_history;
                            if app.show_history {
                                app.show_collections = false;
                                app.show_environments = false;
                            }
                        }
                        NavItem::Quit => {
                            debug!("Quit clicked via mouse");
                            return true;
                        }
                    }
                    return false;
                }
            }

            // Skip main content if any overlay is shown
            if app.show_collections
                || app.show_environments
                || app.show_history
                || app.save_dialog_visible
                || app.cookie_dialog_visible
            {
                return false;
            }

            // Check method box
            if Self::contains(app.widget_bounds.method_box, x, y) {
                app.active_field = Field::Method;
                app.maximized_panel = None;
                app.show_method_selector = true;
                app.selector_method_index = HttpMethod::all()
                    .iter()
                    .position(|&m| m == app.method)
                    .unwrap_or(0);
                return false;
            }

            // Check URL box
            if Self::contains(app.widget_bounds.url_box, x, y) {
                app.active_field = Field::Url;
                app.maximized_panel = None;
                return false;
            }

            // Check Go button
            if Self::contains(app.widget_bounds.go_button, x, y) {
                app.active_field = Field::SendButton;
                app.maximized_panel = None;
                if !app.url.is_empty() {
                    debug!("Go button clicked: Sending request");
                    app.send_request_async();
                }
                return false;
            }

            // Check Add button
            if Self::contains(app.widget_bounds.add_button, x, y) {
                app.active_field = Field::SaveButton;
                app.maximized_panel = None;
                if app.collection_manager.get_collections().is_empty() {
                    let default_collection = crate::models::collection::create_default_collection();
                    let _ = app.collection_manager.save_collection(&default_collection);
                }
                app.save_dialog_visible = true;
                app.save_dialog_selected_index = 0;
                app.show_collections = false;
                return false;
            }

            // Check Headers box
            if Self::contains(app.widget_bounds.headers_box, x, y) {
                app.active_field = Field::Headers;
                if app.maximized_panel != Some(Field::Headers) {
                    app.maximized_panel = None;
                }
                return false;
            }

            // Check Request Body box
            if Self::contains(app.widget_bounds.request_body_box, x, y) {
                app.active_field = Field::RequestBody;
                if app.maximized_panel != Some(Field::RequestBody) {
                    app.maximized_panel = None;
                }
                return false;
            }

            // Check Cookies box
            if Self::contains(app.widget_bounds.response_cookies_box, x, y) {
                let cookies = Self::get_response_cookies(app);
                if !cookies.is_empty() {
                    let inner_y = app.widget_bounds.response_cookies_box.y + 1;
                    if y >= inner_y {
                        let relative = (y - inner_y) as usize;
                        let index = relative + app.response_cookies_scroll as usize;
                        if index < cookies.len() {
                            app.response_cookies_selected_index = index;
                            Self::open_cookie_dialog(app);
                        }
                    }
                }
                app.active_field = Field::ResponseCookies;
                if app.maximized_panel != Some(Field::ResponseCookies) {
                    app.maximized_panel = None;
                }
                return false;
            }

            if Self::contains(app.widget_bounds.response_headers_box, x, y) {
                app.active_field = Field::ResponseHeaders;
                if app.maximized_panel != Some(Field::ResponseHeaders) {
                    app.maximized_panel = None;
                }
                return false;
            }

            if Self::contains(app.widget_bounds.response_body_box, x, y) {
                app.active_field = Field::ResponseBody;
                if app.maximized_panel != Some(Field::ResponseBody) {
                    app.maximized_panel = None;
                }
                return false;
            }

            debug!("Focused field: {:?}", app.active_field);
        }

        false
    }

    // Helper function to check if a point is inside a Rect
    fn contains(rect: ratatui::layout::Rect, x: u16, y: u16) -> bool {
        x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height
    }

    fn update_field_focus_from_bounds(app: &mut App, x: u16, y: u16) {
        // Skip if any overlay is shown
        if app.show_collections
            || app.show_environments
            || app.show_history
            || app.save_dialog_visible
            || app.cookie_dialog_visible
        {
            return;
        }

        // Check which field the mouse is over (for drag selection)
        if Self::contains(app.widget_bounds.url_box, x, y) {
            app.active_field = Field::Url;
            app.maximized_panel = None;
        } else if Self::contains(app.widget_bounds.headers_box, x, y) {
            app.active_field = Field::Headers;
            if app.maximized_panel != Some(Field::Headers) {
                app.maximized_panel = None;
            }
        } else if Self::contains(app.widget_bounds.request_body_box, x, y) {
            app.active_field = Field::RequestBody;
            if app.maximized_panel != Some(Field::RequestBody) {
                app.maximized_panel = None;
            }
        } else if Self::contains(app.widget_bounds.response_headers_box, x, y) {
            app.active_field = Field::ResponseHeaders;
            if app.maximized_panel != Some(Field::ResponseHeaders) {
                app.maximized_panel = None;
            }
        } else if Self::contains(app.widget_bounds.response_cookies_box, x, y) {
            app.active_field = Field::ResponseCookies;
            if app.maximized_panel != Some(Field::ResponseCookies) {
                app.maximized_panel = None;
            }
        } else if Self::contains(app.widget_bounds.response_body_box, x, y) {
            app.active_field = Field::ResponseBody;
            if app.maximized_panel != Some(Field::ResponseBody) {
                app.maximized_panel = None;
            }
        }
    }

    fn is_maximizable_field(field: Field) -> bool {
        matches!(
            field,
            Field::Headers
                | Field::RequestBody
                | Field::ResponseHeaders
                | Field::ResponseCookies
                | Field::ResponseBody
        )
    }

    fn is_copyable_field(field: Field) -> bool {
        matches!(
            field,
            Field::Method
                | Field::Url
                | Field::Headers
                | Field::RequestBody
                | Field::ResponseHeaders
                | Field::ResponseCookies
                | Field::ResponseBody
        )
    }

    fn get_text_position_from_mouse(
        rect: ratatui::layout::Rect,
        x: u16,
        y: u16,
        text: &str,
    ) -> Option<usize> {
        // Adjust to block inner area (exclude borders)
        if rect.width <= 2 || rect.height <= 2 {
            return None;
        }

        let inner_x = rect.x.saturating_add(1);
        let inner_y = rect.y.saturating_add(1);
        let inner_width = rect.width.saturating_sub(2);
        let inner_height = rect.height.saturating_sub(2);

        if x < inner_x || x >= inner_x + inner_width {
            return None;
        }

        if y < inner_y || y >= inner_y + inner_height {
            return None;
        }

        // Get relative position within the inner rect
        let rel_x = (x - inner_x) as usize;
        let rel_y = (y - inner_y) as usize;

        // For multi-line text, calculate position based on line
        let lines: Vec<&str> = text.split('\n').collect();
        let mut total_chars = 0;

        for (line_idx, line) in lines.iter().enumerate() {
            if line_idx == rel_y {
                // We're on the target line, find character position
                let char_pos = line
                    .chars()
                    .scan(0, |width, ch| {
                        *width += unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
                        Some(*width)
                    })
                    .take_while(|width| *width <= rel_x)
                    .count();
                return Some(total_chars + char_pos);
            }
            total_chars += line.chars().count() + 1; // +1 for newline
        }

        // If we went past all lines, return end of text
        Some(text.chars().count())
    }

    fn start_text_selection(app: &mut App, x: u16, y: u16) {
        // Check which text field the mouse is in
        if let Some(pos) =
            Self::get_text_position_from_mouse(app.widget_bounds.url_box, x, y, &app.url)
        {
            app.text_selection = Some(TextSelection::new(SelectableRegion::Url, pos, pos));
        } else if let Some(pos) =
            Self::get_text_position_from_mouse(app.widget_bounds.request_body_box, x, y, &app.body)
        {
            app.text_selection = Some(TextSelection::new(SelectableRegion::RequestBody, pos, pos));
        } else if !app.response_display_text.is_empty() {
            if let Some(pos) = Self::get_text_position_from_mouse(
                app.widget_bounds.response_body_box,
                x,
                y,
                &app.response_display_text,
            ) {
                app.text_selection =
                    Some(TextSelection::new(SelectableRegion::ResponseBody, pos, pos));
            }
        }
    }

    fn update_text_selection(app: &mut App, x: u16, y: u16) {
        let selection_region = app.text_selection.as_ref().map(|s| s.region);

        if let Some(region) = selection_region {
            let url_bounds = app.widget_bounds.url_box;
            let body_bounds = app.widget_bounds.request_body_box;
            let response_bounds = app.widget_bounds.response_body_box;

            let pos = match region {
                SelectableRegion::Url => {
                    Self::get_text_position_from_mouse(url_bounds, x, y, &app.url)
                }
                SelectableRegion::RequestBody => {
                    Self::get_text_position_from_mouse(body_bounds, x, y, &app.body)
                }
                SelectableRegion::ResponseBody => {
                    if app.response_display_text.is_empty() {
                        None
                    } else {
                        Self::get_text_position_from_mouse(
                            response_bounds,
                            x,
                            y,
                            &app.response_display_text,
                        )
                    }
                }
            };

            if let Some(pos) = pos {
                if let Some(ref mut selection) = app.text_selection {
                    selection.update_end(pos);
                }
            }
        }
    }

    fn copy_selected_text(app: &mut App) {
        if let Some(ref selection) = app.text_selection {
            if !selection.is_empty() {
                let range_len = selection.end.saturating_sub(selection.start);

                let text = match selection.region {
                    SelectableRegion::Url => app
                        .url
                        .chars()
                        .skip(selection.start)
                        .take(range_len)
                        .collect::<String>(),
                    SelectableRegion::RequestBody => app
                        .body
                        .chars()
                        .skip(selection.start)
                        .take(range_len)
                        .collect::<String>(),
                    SelectableRegion::ResponseBody => app
                        .response_display_text
                        .chars()
                        .skip(selection.start)
                        .take(range_len)
                        .collect::<String>(),
                };

                Self::copy_text(app, &text);
            }
        }
    }

    fn copy_field_value(app: &mut App) {
        let value = match app.active_field {
            Field::Method => Some(app.method.as_str().to_string()),
            Field::Url => Some(app.url.clone()),
            Field::RequestBody => Some(app.body.clone()),
            Field::Headers => {
                // Copy all headers as key: value pairs
                let headers_text: Vec<String> = app
                    .headers
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k, v))
                    .collect();
                Some(headers_text.join("\n"))
            }
            Field::ResponseHeaders => app.response_metadata.as_ref().map(|metadata| {
                metadata
                    .response_headers
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k, v))
                    .collect::<Vec<_>>()
                    .join("\n")
            }),
            Field::ResponseCookies => app
                .response_metadata
                .as_ref()
                .map(|metadata| metadata.response_cookies.join("\n")),
            Field::ResponseBody => Some(app.response_display_text.clone()),
            _ => {
                // For response and other fields, copy response body if available
                app.response.clone()
            }
        };

        if let Some(text) = value {
            Self::copy_text(app, &text);
        } else {
            app.command_message = Some("Nothing to copy".into());
        }
    }
}
