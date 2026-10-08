use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use raquet::app::{CommandMode, Field, InputMode};
use raquet::ui::draw;
use raquet::{App, HttpMethod};
use ratatui::backend::TestBackend;
use ratatui::Terminal;

// Test Helpers

/// Helper to create a key event
fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

/// Helper to type text into the current field
async fn type_text(app: &mut App, text: &str) {
    for ch in text.chars() {
        app.handle_key(key(KeyCode::Char(ch))).await;
    }
}

async fn enter_command_mode(app: &mut App) {
    if app.active_field == raquet::app::Field::Url
        || app.active_field == raquet::app::Field::RequestBody
    {
        app.handle_key(key(KeyCode::Tab)).await;
    }
    app.handle_key(key(KeyCode::Char(':'))).await;
}

/// Render the app and return the buffer as a string
fn render_to_string(app: &mut App, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();

    terminal
        .draw(|f| {
            draw(f, app);
        })
        .unwrap();

    let buffer = terminal.backend().buffer().clone();
    buffer_to_string(&buffer, width, height)
}

fn buffer_to_string(buffer: &ratatui::buffer::Buffer, width: u16, height: u16) -> String {
    let mut result = String::new();
    for y in 0..height {
        for x in 0..width {
            let cell = &buffer[(x, y)];
            result.push_str(cell.symbol());
        }
        result.push('\n');
    }
    result
}

/// Assert that the rendered output contains a specific text
fn assert_contains(rendered: &str, expected: &str) {
    assert!(
        rendered.contains(expected),
        "Expected output to contain '{}'\n\nActual output:\n{}",
        expected,
        rendered
    );
}

// UI Flow Tests

#[test]
fn history_scrolls_to_the_selected_request() {
    let mut app = App::in_memory();
    for i in 0..50 {
        app.history
            .add_entry(
                format!("https://example.com/{i}"),
                HttpMethod::GET,
                Default::default(),
                None,
                None,
            )
            .unwrap();
    }
    app.show_history = true;
    app.active_field = raquet::app::Field::History;
    app.history_selected_index = 49;
    let output = render_to_string(&mut app, 120, 30);
    assert_contains(&output, "https://example.com/0");
}

#[tokio::test]
async fn test_initial_ui_state() {
    let mut app = App::in_memory();
    let output = render_to_string(&mut app, 120, 40);

    // Verify initial UI elements are present
    assert_contains(&output, "URL");
    assert_contains(&output, "Request Header");
    assert_contains(&output, "Request Body");
    assert_contains(&output, "Response Header");
    assert_contains(&output, "Response Body");
    assert_contains(&output, "GET"); // Default method
    assert_contains(&output, "Collections");
    assert_contains(&output, "History");
}

#[tokio::test]
async fn test_navigation_flow() {
    let mut app = App::in_memory();

    // Start at URL field
    let output = render_to_string(&mut app, 120, 40);
    assert_contains(&output, "URL");

    // Press Tab to navigate to Send button
    app.handle_key(key(KeyCode::Tab)).await;
    assert_eq!(app.active_field, raquet::app::Field::SendButton);

    // Continue tabbing through all fields
    app.handle_key(key(KeyCode::Tab)).await; // Save button
    app.handle_key(key(KeyCode::Tab)).await; // Headers
    app.handle_key(key(KeyCode::Tab)).await; // Request Body
    app.handle_key(key(KeyCode::Tab)).await; // Response Headers
    app.handle_key(key(KeyCode::Tab)).await; // Response Cookies
    app.handle_key(key(KeyCode::Tab)).await; // Response Body
    app.handle_key(key(KeyCode::Tab)).await; // Method
    app.handle_key(key(KeyCode::Tab)).await; // Nav Panel
    app.handle_key(key(KeyCode::Tab)).await; // Back to URL

    // Should be back at URL field
    let output = render_to_string(&mut app, 120, 40);
    assert_contains(&output, "URL");
}

#[tokio::test]
async fn test_url_input_flow() {
    let mut app = App::in_memory();

    // Enter editing mode on URL field
    app.handle_key(key(KeyCode::Enter)).await;

    // Type a URL
    type_text(&mut app, "https://api.github.com/users").await;

    // Verify the URL is stored in state
    assert_eq!(app.url, "https://api.github.com/users");

    // Exit editing mode
    app.handle_key(key(KeyCode::Esc)).await;

    // Render and verify URL is displayed
    let output = render_to_string(&mut app, 120, 40);
    assert_contains(&output, "https://api.github.com/users");
}

#[tokio::test]
async fn test_url_field_requires_enter_before_typing() {
    let mut app = App::in_memory();

    app.handle_key(key(KeyCode::Char('x'))).await;

    assert_eq!(app.url, "");
    assert_eq!(app.input_mode, InputMode::Normal);
    assert_eq!(app.active_field, Field::Url);
}

#[tokio::test]
async fn test_url_field_allows_visual_shortcuts() {
    let mut app = App::in_memory();
    app.url = "http://127.0.0.1:8765/health".to_string();

    app.handle_key(key(KeyCode::Char('H'))).await;
    assert_eq!(app.active_field, Field::Headers);

    app.active_field = Field::Url;
    assert!(app.handle_key(key(KeyCode::Char('Q'))).await);
}

#[tokio::test]
async fn test_url_field_allows_command_mode_shortcut() {
    let mut app = App::in_memory();

    app.handle_key(key(KeyCode::Char(':'))).await;

    assert_eq!(app.command_state.mode, CommandMode::Command);
    assert_eq!(app.url, "");
}

#[tokio::test]
async fn test_request_body_requires_enter_before_typing() {
    let mut app = App::in_memory();
    app.active_field = Field::RequestBody;

    app.handle_key(key(KeyCode::Char('x'))).await;
    app.handle_key(key(KeyCode::Backspace)).await;

    assert_eq!(app.body, "");
    assert_eq!(app.input_mode, InputMode::Normal);
    assert_eq!(app.active_field, Field::RequestBody);
}

#[tokio::test]
async fn test_request_body_field_allows_visual_shortcuts() {
    let mut app = App::in_memory();
    app.active_field = Field::RequestBody;

    app.handle_key(key(KeyCode::Char('H'))).await;
    assert_eq!(app.active_field, Field::Headers);

    app.active_field = Field::RequestBody;
    assert!(app.handle_key(key(KeyCode::Char('Q'))).await);
}

#[tokio::test]
async fn test_request_body_field_allows_command_mode_shortcut() {
    let mut app = App::in_memory();
    app.active_field = Field::RequestBody;

    app.handle_key(key(KeyCode::Char(':'))).await;

    assert_eq!(app.command_state.mode, CommandMode::Command);
    assert_eq!(app.body, "");
}

#[tokio::test]
async fn test_request_body_editing_moves_cursor_vertically() {
    let mut app = App::in_memory();
    app.active_field = Field::RequestBody;
    app.input_mode = InputMode::Editing(Field::RequestBody);
    app.body = "abc\nde\nfghi".to_string();
    app.cursor_position = 5;

    app.handle_key(key(KeyCode::Up)).await;
    assert_eq!(app.cursor_position, 1);

    app.handle_key(key(KeyCode::Down)).await;
    assert_eq!(app.cursor_position, 5);

    app.handle_key(key(KeyCode::Down)).await;
    assert_eq!(app.cursor_position, 8);
}

#[tokio::test]
async fn test_method_selection_flow() {
    let mut app = App::in_memory();

    // Navigate to method field
    for _ in 0..8 {
        app.handle_key(key(KeyCode::Tab)).await;
    }

    // Open method selector
    app.handle_key(key(KeyCode::Enter)).await;

    assert!(app.show_method_selector);

    let output = render_to_string(&mut app, 120, 40);
    assert_contains(&output, "GET");
    assert_contains(&output, "POST");
    assert_contains(&output, "PUT");
    assert_contains(&output, "DELETE");
    assert_contains(&output, "PATCH");

    // Select POST (press down once)
    app.handle_key(key(KeyCode::Down)).await;
    app.handle_key(key(KeyCode::Enter)).await;

    assert_eq!(app.method, HttpMethod::POST);
    assert!(!app.show_method_selector);

    // Verify UI shows POST
    let output = render_to_string(&mut app, 120, 40);
    assert_contains(&output, "POST");
}

#[tokio::test]
async fn test_collections_overlay_flow() {
    let mut app = App::in_memory();

    // Navigate to nav panel
    for _ in 0..9 {
        app.handle_key(key(KeyCode::Tab)).await;
    }

    // Select Collections
    app.handle_key(key(KeyCode::Enter)).await;

    assert!(app.show_collections);

    let output = render_to_string(&mut app, 120, 40);
    assert_contains(&output, "Collections");

    // Close collections with Escape
    app.handle_key(key(KeyCode::Esc)).await;

    assert!(!app.show_collections);
}

#[tokio::test]
async fn test_history_overlay_flow() {
    let mut app = App::in_memory();

    // Navigate to nav panel and down to History
    for _ in 0..9 {
        app.handle_key(key(KeyCode::Tab)).await;
    }
    app.handle_key(key(KeyCode::Down)).await;
    app.handle_key(key(KeyCode::Down)).await;
    app.handle_key(key(KeyCode::Enter)).await;

    assert!(app.show_history);

    let output = render_to_string(&mut app, 120, 40);
    assert_contains(&output, "History");

    // Close history with Escape
    app.handle_key(key(KeyCode::Esc)).await;

    assert!(!app.show_history);
}

#[tokio::test]
async fn test_command_mode_flow() {
    let mut app = App::in_memory();

    // Enter command mode with ':'
    enter_command_mode(&mut app).await;

    // Verify we're in command mode by checking state
    // (The command line is rendered at the very bottom and might not be visible in partial renders)
    assert_eq!(app.command_state.mode, raquet::app::CommandMode::Command);
    // The command starts with the current method and URL.
    assert_eq!(app.command_state.input, "get");

    // Type the URL to complete the command
    type_text(&mut app, " http://127.0.0.1:1/get").await;

    // Verify command input
    assert_eq!(app.command_state.input, "get http://127.0.0.1:1/get");

    // Execute command (Enter)
    app.handle_key(key(KeyCode::Enter)).await;

    // Verify URL and method were set
    assert_eq!(app.url, "http://127.0.0.1:1/get");
    assert_eq!(app.method, HttpMethod::GET);

    // Verify we exited command mode
    assert_eq!(app.command_state.mode, raquet::app::CommandMode::Visual);
}

#[tokio::test]
async fn test_header_command_flow() {
    let mut app = App::in_memory();

    // Enter command mode and add a header
    enter_command_mode(&mut app).await;
    // Clear pre-filled command and type new command
    app.command_state.clear_input();
    type_text(&mut app, "header Authorization=Bearer token123").await;
    app.handle_key(key(KeyCode::Enter)).await;

    // Verify header was added
    assert_eq!(
        app.headers.get("Authorization"),
        Some(&"Bearer token123".to_string())
    );

    // Render and check if header is visible
    let output = render_to_string(&mut app, 120, 40);
    assert_contains(&output, "Authorization");
    assert_contains(&output, "Bearer token123");
}

#[tokio::test]
async fn test_complete_request_flow() {
    let mut app = App::in_memory();

    // Step 1: Set method to POST via command
    enter_command_mode(&mut app).await;
    // Clear pre-filled command and type new command
    app.command_state.clear_input();
    type_text(&mut app, "post http://127.0.0.1:1/post").await;
    app.handle_key(key(KeyCode::Enter)).await;

    // Step 2: Add headers via command
    app.handle_key(key(KeyCode::Char(':'))).await;
    // Clear pre-filled command (now "post http://127.0.0.1:1/post")
    app.command_state.clear_input();
    type_text(&mut app, "header Content-Type=application/json").await;
    app.handle_key(key(KeyCode::Enter)).await;

    // Step 3: Add request body
    app.active_field = Field::RequestBody;
    app.input_mode = InputMode::Normal;
    app.handle_key(key(KeyCode::Enter)).await;
    type_text(&mut app, r#"{"test": "data"}"#).await;
    app.handle_key(key(KeyCode::Esc)).await;

    // Verify all state is correct before "sending"
    assert_eq!(app.method, HttpMethod::POST);
    assert_eq!(app.url, "http://127.0.0.1:1/post");
    assert_eq!(
        app.headers.get("Content-Type"),
        Some(&"application/json".to_string())
    );
    assert_eq!(app.body, r#"{"test": "data"}"#);

    // Render final state
    let output = render_to_string(&mut app, 120, 40);
    assert_contains(&output, "POST");
    assert_contains(&output, "http://127.0.0.1:1/post");
    assert_contains(&output, "Content-Type");
    assert_contains(&output, "application/json");
    assert_contains(&output, r#"{"test": "data"}"#);
}

#[tokio::test]
async fn test_environment_overlay_flow() {
    let mut app = App::in_memory();

    // Navigate to nav panel
    for _ in 0..9 {
        app.handle_key(key(KeyCode::Tab)).await;
    }

    // Select Environments (down once from Collections)
    app.handle_key(key(KeyCode::Down)).await;
    app.handle_key(key(KeyCode::Enter)).await;

    assert!(app.show_environments);

    let output = render_to_string(&mut app, 120, 40);
    assert_contains(&output, "Environments");

    // Close environments with Escape
    app.handle_key(key(KeyCode::Esc)).await;

    assert!(!app.show_environments);
}

// Snapshot Tests (Optional - for regression testing)

#[tokio::test]
async fn test_snapshot_initial_state() {
    let mut app = App::in_memory();
    let output = render_to_string(&mut app, 100, 30);

    // Use insta to create a snapshot
    insta::assert_snapshot!("initial_ui_state", output);
}

#[tokio::test]
async fn test_snapshot_method_selector() {
    let mut app = App::in_memory();

    // Open method selector
    for _ in 0..8 {
        app.handle_key(key(KeyCode::Tab)).await;
    }
    app.handle_key(key(KeyCode::Enter)).await;

    let output = render_to_string(&mut app, 100, 30);
    insta::assert_snapshot!("method_selector_open", output);
}

#[tokio::test]
async fn test_snapshot_collections_overlay() {
    let mut app = App::in_memory();

    // Open collections
    for _ in 0..9 {
        app.handle_key(key(KeyCode::Tab)).await;
    }
    app.handle_key(key(KeyCode::Enter)).await;

    let output = render_to_string(&mut app, 100, 30);
    insta::assert_snapshot!("collections_overlay", output);
}

// Regression Tests for UI Consistency

#[tokio::test]
async fn test_ui_consistency_after_navigation_cycle() {
    let mut app = App::in_memory();

    let initial = render_to_string(&mut app, 120, 40);

    // Complete a full navigation cycle
    for _ in 0..10 {
        app.handle_key(key(KeyCode::Tab)).await;
    }

    let after_cycle = render_to_string(&mut app, 120, 40);

    // UI should be identical after a complete cycle
    assert_eq!(
        initial, after_cycle,
        "UI should be unchanged after complete navigation cycle"
    );
}

#[tokio::test]
async fn test_ui_consistency_overlay_close() {
    let mut app = App::in_memory();

    // Open and close collections
    for _ in 0..9 {
        app.handle_key(key(KeyCode::Tab)).await;
    }
    app.handle_key(key(KeyCode::Enter)).await;
    app.handle_key(key(KeyCode::Esc)).await;

    // Navigate back to URL
    app.handle_key(key(KeyCode::Tab)).await;

    let after_overlay = render_to_string(&mut app, 120, 40);

    // UI should be restored after closing overlay
    // Check that the collections overlay is closed (not the nav item which is always visible)
    assert_contains(&after_overlay, "URL");
    assert!(
        !app.show_collections,
        "Collections overlay should be closed"
    );
}

#[tokio::test]
async fn test_command_mode_visual_feedback() {
    let mut app = App::in_memory();

    // Not in command mode
    assert_eq!(app.command_state.mode, raquet::app::CommandMode::Visual);

    // Enter command mode
    enter_command_mode(&mut app).await;
    assert_eq!(app.command_state.mode, raquet::app::CommandMode::Command);

    // Cancel command mode
    app.handle_key(key(KeyCode::Esc)).await;
    assert_eq!(app.command_state.mode, raquet::app::CommandMode::Visual);
}

#[test]
fn small_terminals_and_dialogs_render_without_panics() {
    for (width, height) in [(1, 1), (20, 5), (40, 12), (80, 24)] {
        let mut app = App::in_memory();
        for dialog in 0..4 {
            app.show_method_selector = dialog == 1;
            app.save_dialog_visible = dialog == 2;
            app.cookie_dialog_visible = dialog == 3;
            render_to_string(&mut app, width, height);
        }
    }
}

#[tokio::test]
async fn header_value_editor_accepts_spaces_and_colons() {
    let mut app = App::in_memory();
    app.active_field = raquet::app::Field::Headers;
    app.handle_key(key(KeyCode::Char('n'))).await;
    type_text(&mut app, "X-Example").await;
    app.handle_key(key(KeyCode::Enter)).await;
    type_text(&mut app, "value: two words").await;
    let output = render_to_string(&mut app, 120, 40);
    assert_contains(&output, "value: two words");
    app.handle_key(key(KeyCode::Enter)).await;
    assert_eq!(app.headers["X-Example"], "value: two words");
}
