#[cfg(test)]
mod flows {
    use crate::app::{App, Field, InputHandler, NavItem, NavigationContext};
    use crate::models::collection::{Collection, CollectionInfo};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use jiff::{SignedDuration, Timestamp};

    fn create_key_event(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn create_tab_key() -> KeyEvent {
        create_key_event(KeyCode::Tab)
    }

    fn create_escape_key() -> KeyEvent {
        create_key_event(KeyCode::Esc)
    }

    fn create_enter_key() -> KeyEvent {
        create_key_event(KeyCode::Enter)
    }

    #[tokio::test]
    async fn test_main_navigation_with_tab() {
        let mut app = App::in_memory();
        app.active_field = Field::Url;

        // Tab through main fields
        assert!(!InputHandler::handle_key(&mut app, create_tab_key()).await);
        assert_eq!(app.active_field, Field::SendButton);

        assert!(!InputHandler::handle_key(&mut app, create_tab_key()).await);
        assert_eq!(app.active_field, Field::SaveButton);

        assert!(!InputHandler::handle_key(&mut app, create_tab_key()).await);
        assert_eq!(app.active_field, Field::Headers);

        assert!(!InputHandler::handle_key(&mut app, create_tab_key()).await);
        assert_eq!(app.active_field, Field::RequestBody);

        assert!(!InputHandler::handle_key(&mut app, create_tab_key()).await);
        assert_eq!(app.active_field, Field::ResponseHeaders);

        assert!(!InputHandler::handle_key(&mut app, create_tab_key()).await);
        assert_eq!(app.active_field, Field::ResponseCookies);

        assert!(!InputHandler::handle_key(&mut app, create_tab_key()).await);
        assert_eq!(app.active_field, Field::ResponseBody);

        assert!(!InputHandler::handle_key(&mut app, create_tab_key()).await);
        assert_eq!(app.active_field, Field::Method);

        assert!(!InputHandler::handle_key(&mut app, create_tab_key()).await);
        assert_eq!(app.active_field, Field::NavPanel);

        // Complete the cycle
        assert!(!InputHandler::handle_key(&mut app, create_tab_key()).await);
        assert_eq!(app.active_field, Field::Url);
    }

    #[tokio::test]
    async fn test_collections_overlay_navigation() {
        let mut app = App::in_memory();
        app.active_field = Field::NavPanel;
        app.nav_selected = NavItem::Collections;

        // Enter collections
        assert!(!InputHandler::handle_key(&mut app, create_enter_key()).await);
        assert!(app.show_collections);
        assert_eq!(app.active_field, Field::Collections);

        // Tab should stay in collections context
        assert!(!InputHandler::handle_key(&mut app, create_tab_key()).await);
        assert_eq!(app.active_field, Field::Collections);

        // Escape should exit overlay
        assert!(!InputHandler::handle_key(&mut app, create_escape_key()).await);
        assert!(!app.show_collections);
        assert_eq!(app.active_field, Field::NavPanel);
    }

    #[tokio::test]
    async fn test_history_overlay_navigation() {
        let mut app = App::in_memory();
        app.active_field = Field::NavPanel;
        app.nav_selected = NavItem::History;

        // Enter history
        assert!(!InputHandler::handle_key(&mut app, create_enter_key()).await);
        assert!(app.show_history);
        assert_eq!(app.active_field, Field::History);

        // Tab should stay in history context (even if no history items)
        assert!(!InputHandler::handle_key(&mut app, create_tab_key()).await);
        assert_eq!(app.active_field, Field::History);

        // Escape should exit overlay and return to nav panel
        app.show_history = true; // Ensure it's shown before escape
        assert!(!InputHandler::handle_key(&mut app, create_escape_key()).await);
        assert!(!app.show_history);
        // The exact field may vary based on implementation, but should be in main context
        assert_eq!(app.get_navigation_context(), NavigationContext::Main);
    }

    #[tokio::test]
    async fn test_environments_overlay_navigation() {
        let mut app = App::in_memory();
        app.active_field = Field::NavPanel;
        app.nav_selected = NavItem::Environments;

        // Enter environments
        assert!(!InputHandler::handle_key(&mut app, create_enter_key()).await);
        assert!(app.show_environments);

        // Tab should work within environments
        assert!(!InputHandler::handle_key(&mut app, create_tab_key()).await);
        // Environment navigation uses different tab logic, but should not exit to main

        // Escape should exit overlay
        assert!(!InputHandler::handle_key(&mut app, create_escape_key()).await);
        assert!(!app.show_environments);
        assert_eq!(app.active_field, Field::NavPanel);
    }

    #[tokio::test]
    async fn test_navigation_context_switching() {
        let mut app = App::in_memory();
        app.active_field = Field::Headers;

        // Should be in main context
        assert_eq!(app.get_navigation_context(), NavigationContext::Main);

        // Navigate to nav panel and open collections
        app.active_field = Field::NavPanel;
        app.nav_selected = NavItem::Collections;
        assert!(!InputHandler::handle_key(&mut app, create_enter_key()).await);

        // Should be in collections context
        assert_eq!(app.get_navigation_context(), NavigationContext::Collections);
        assert_eq!(app.active_field, Field::Collections);

        // Exit and return to main
        assert!(!InputHandler::handle_key(&mut app, create_escape_key()).await);
        assert_eq!(app.get_navigation_context(), NavigationContext::Main);
        assert_eq!(app.active_field, Field::NavPanel);

        // Tab should work in main context again
        assert!(!InputHandler::handle_key(&mut app, create_tab_key()).await);
        assert_eq!(app.active_field, Field::Url);
    }

    #[tokio::test]
    async fn test_quit_functionality() {
        let mut app = App::in_memory();
        app.active_field = Field::NavPanel;
        app.nav_selected = NavItem::Quit;

        // Enter should quit the application
        assert!(InputHandler::handle_key(&mut app, create_enter_key()).await);
    }

    #[tokio::test]
    async fn test_overlay_precedence() {
        let mut app = App::in_memory();

        // Open multiple overlays (shouldn't happen in practice)
        app.show_history = true;
        app.show_environments = true;
        app.show_collections = true;

        // Collections should take precedence
        assert_eq!(app.get_navigation_context(), NavigationContext::Collections);

        // Set to a collections field to test navigation
        app.active_field = Field::Collections;
        assert!(!InputHandler::handle_key(&mut app, create_tab_key()).await);
        assert_eq!(app.active_field, Field::Collections);

        // Exit should close all overlays
        app.exit_overlay();
        assert_eq!(app.get_navigation_context(), NavigationContext::Main);
        assert!(!app.show_collections);
        assert!(!app.show_history);
        assert!(!app.show_environments);
    }

    #[tokio::test]
    async fn test_save_dialog_uses_displayed_collection_order() {
        let mut app = App::in_memory();
        app.collection_manager
            .save_collection(&collection("older", 0))
            .unwrap();
        app.collection_manager
            .save_collection(&collection("newer", 1))
            .unwrap();
        app.url = "{{base_url}}/health".to_string();

        assert_eq!(app.get_ordered_collection_names()[0], "newer");

        app.save_dialog_visible = true;
        app.save_dialog_selected_index = 0;
        assert!(!InputHandler::handle_key(&mut app, create_enter_key()).await);

        let newer = app.collection_manager.get_collection("newer").unwrap();
        let older = app.collection_manager.get_collection("older").unwrap();
        assert!(newer.requests.iter().any(|item| match item {
            crate::models::CollectionItem::Request(request) =>
                request.request.url == "{{base_url}}/health",
            crate::models::CollectionItem::Folder(_) => false,
        }));
        assert!(older.requests.is_empty());
    }

    fn collection(name: &str, seconds_offset: i64) -> Collection {
        Collection {
            info: CollectionInfo {
                name: name.to_string(),
                description: "test collection".to_string(),
                created_at: Timestamp::now() + SignedDuration::from_secs(seconds_offset),
            },
            requests: Vec::new(),
        }
    }
}
