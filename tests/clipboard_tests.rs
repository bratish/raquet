//! Clipboard actions use terminal output or isolated fakes, never the user's clipboard.
use base64::{engine::general_purpose::STANDARD, Engine};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use raquet::{
    app::{
        clipboard::{ClipboardMode, ClipboardService},
        state::EnvironmentEditState,
        CollectionEditState, CommandMode, CookieDialogFocus, Field, HeaderEditState, InputHandler,
        InputMode,
    },
    models::RequestBodyKind,
    App,
};

#[test]
fn url_paste_replaces_unicode_selection_and_strips_controls() {
    let mut app = App::in_memory();
    app.input_mode = InputMode::Editing(Field::Url);
    app.url = "aé旧z".into();
    app.cursor_position = 1;
    app.selection_start = Some(3);
    InputHandler::handle_paste(&mut app, "新\r\n\t\0\x1b");
    assert_eq!(app.url, "a新z");
    assert_eq!(app.cursor_position, 2);
    assert_eq!(app.selection_start, None);
    assert!(!app.is_loading);
}

#[test]
fn body_paste_keeps_lines_and_tabs_and_invalidates_structured_body() {
    let mut app = App::in_memory();
    app.input_mode = InputMode::Editing(Field::RequestBody);
    app.body = "é!".into();
    app.cursor_position = 1;
    app.body_kind = Some(RequestBodyKind::FormUrlEncoded { fields: vec![] });
    InputHandler::handle_paste(&mut app, "one\r\n\ttwo\rthree\x1b\0");
    assert_eq!(app.body, "éone\n\ttwo\nthree!");
    assert_eq!(app.cursor_position, app.body.chars().count() - 1);
    assert!(app.body_kind.is_none());
}

#[test]
fn empty_filtered_and_oversized_pastes_leave_the_editor_unchanged() {
    let mut app = App::in_memory();
    app.input_mode = InputMode::Editing(Field::RequestBody);
    app.body = "keep".into();
    let kind = RequestBodyKind::FormUrlEncoded { fields: vec![] };
    app.body_kind = Some(kind.clone());
    for text in [String::new(), "\0\x1b".into(), "x".repeat(1024 * 1024 + 1)] {
        InputHandler::handle_paste(&mut app, &text);
        assert_eq!(app.body, "keep");
        assert_eq!(app.body_kind, Some(kind.clone()));
        assert_eq!(app.cursor_position, 0);
    }
    assert!(app.command_message.unwrap().contains("1 MiB"));
}

#[test]
fn command_paste_never_submits_or_runs_shortcuts() {
    let mut app = App::in_memory();
    app.command_state.enter_command_mode(None);
    InputHandler::handle_paste(&mut app, "get https://example.invalid/é\r\n");
    assert_eq!(app.command_state.input, "get https://example.invalid/é");
    assert_eq!(
        app.command_state.cursor,
        app.command_state.input.chars().count()
    );
    assert_eq!(app.command_state.mode, CommandMode::Command);
    assert!(app.command_state.history.is_empty());
    assert!(!app.is_loading);
    app.command_state.clear_input();
    InputHandler::handle_paste(&mut app, "quit\r");
    assert_eq!(app.command_state.input, "quit");
    assert_eq!(app.command_state.mode, CommandMode::Command);
}

#[test]
fn paste_in_normal_mode_or_non_editable_overlay_does_not_trigger_actions() {
    let mut app = App::in_memory();
    let url = app.url.clone();
    InputHandler::handle_paste(&mut app, ":quit\rCEYd");
    assert_eq!(app.url, url);
    assert!(!app.show_collections && !app.show_environments && !app.show_history);
    assert_eq!(app.command_state.mode, CommandMode::Visual);
    app.input_mode = InputMode::Editing(Field::Url);
    app.save_dialog_visible = true;
    InputHandler::handle_paste(&mut app, "wrong field");
    assert_eq!(app.url, url);
    assert!(app.command_message.unwrap().contains("editing mode"));
}

#[test]
fn header_paste_edits_without_saving_or_injecting_newlines() {
    let mut app = App::in_memory();
    app.active_field = Field::Headers;
    app.header_edit_state = HeaderEditState::EditingValue;
    app.header_edit_value = "ab".into();
    app.header_value_cursor = 1;
    let original = app.headers.clone();
    InputHandler::handle_paste(&mut app, "é\r\nx");
    assert_eq!(app.header_edit_value, "aéxb");
    assert_eq!(app.header_value_cursor, 3);
    assert_eq!(app.headers, original);
    assert_eq!(app.header_edit_state, HeaderEditState::EditingValue);
}

#[test]
fn environment_collection_and_cookie_editors_accept_data_without_saving() {
    let mut app = App::in_memory();
    let environment_count = app.environment_manager.get_environments().len();
    app.show_environments = true;
    app.environment_edit_state = EnvironmentEditState::EditingValue;
    InputHandler::handle_paste(&mut app, "synthetic-token\r\n");
    assert_eq!(app.environment_edit_value, "synthetic-token");
    assert_eq!(
        app.environment_manager.get_environments().len(),
        environment_count
    );
    app.show_environments = false;
    app.show_collections = true;
    app.collection_edit_state = CollectionEditState::EditingImportPath;
    InputHandler::handle_paste(&mut app, "/synthetic/path with spaces.json\n");
    assert_eq!(app.collection_edit_name, "/synthetic/path with spaces.json");
    assert_eq!(
        app.collection_edit_state,
        CollectionEditState::EditingImportPath
    );
    app.cookie_dialog_visible = true;
    app.cookie_dialog_focus = CookieDialogFocus::Value;
    InputHandler::handle_paste(&mut app, "id=synthetic\r\n");
    assert_eq!(app.cookie_edit_value, "id=synthetic");
    assert!(app.cookie_dialog_visible);
}

#[tokio::test]
async fn field_copy_queues_terminal_output_and_paste_failure_is_visible() {
    let mut app = App::in_memory();
    app.clipboard = ClipboardService::new(ClipboardMode::Terminal);
    app.active_field = Field::ResponseBody;
    app.response_display_text = "synthetic é\nresponse".into();
    app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE))
        .await;
    let mut output = Vec::new();
    app.clipboard.flush(&mut output).unwrap();
    assert_eq!(
        output,
        format!(
            "\x1b]52;c;{}\x07",
            STANDARD.encode(&app.response_display_text)
        )
        .as_bytes()
    );
    assert!(app.command_message.as_ref().unwrap().contains("requested"));
    app.command_state.enter_command_mode(None);
    app.handle_key(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::CONTROL))
        .await;
    assert!(app.command_state.input.is_empty());
    assert!(app.command_message.unwrap().contains("local terminal"));
}

#[tokio::test]
async fn in_memory_copy_never_touches_the_real_clipboard() {
    let mut app = App::in_memory();
    app.url = "https://example.invalid/synthetic".into();
    app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE))
        .await;
    assert!(app.command_message.unwrap().contains("disabled"));
    let mut output = Vec::new();
    app.clipboard.flush(&mut output).unwrap();
    assert!(output.is_empty());
}

/// Run only in an isolated X server, never on a user's desktop clipboard.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires RAQUET_TEST_X11=1 and a disposable X11 display"]
fn native_x11_copy_remains_available_to_another_process() {
    assert_eq!(std::env::var("RAQUET_TEST_X11").as_deref(), Ok("1"));
    let mut clipboard = ClipboardService::new(ClipboardMode::Native);
    if let Ok(expected) = std::env::var("RAQUET_TEST_CLIPBOARD_READ") {
        assert_eq!(clipboard.paste().unwrap(), expected);
        return;
    }
    for text in ["raquet-synthetic-first-é", "raquet-synthetic-second"] {
        clipboard.copy(text).unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "native_x11_copy_remains_available_to_another_process",
            ])
            .env("RAQUET_TEST_CLIPBOARD_READ", text)
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "Isolated clipboard reader failed: {}",
            String::from_utf8_lossy(&child.stderr)
        );
    }
}
