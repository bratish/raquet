#[cfg(test)]
mod tests {
    use crate::app::{App, Field, NavigationContext};
    use std::collections::HashMap;

    fn create_test_app() -> App {
        App::in_memory()
    }

    #[test]
    fn test_navigation_context_main() {
        let app = create_test_app();
        assert_eq!(app.get_navigation_context(), NavigationContext::Main);
    }

    #[test]
    fn test_navigation_context_collections() {
        let mut app = create_test_app();
        app.show_collections = true;
        assert_eq!(app.get_navigation_context(), NavigationContext::Collections);
    }

    #[test]
    fn test_navigation_context_history() {
        let mut app = create_test_app();
        app.show_history = true;
        assert_eq!(app.get_navigation_context(), NavigationContext::History);
    }

    #[test]
    fn test_navigation_context_environments() {
        let mut app = create_test_app();
        app.show_environments = true;
        assert_eq!(
            app.get_navigation_context(),
            NavigationContext::Environments
        );
    }

    #[test]
    fn test_navigation_context_priority() {
        let mut app = create_test_app();
        // Collections should take precedence over history
        app.show_collections = true;
        app.show_history = true;
        assert_eq!(app.get_navigation_context(), NavigationContext::Collections);
    }

    #[test]
    fn test_exit_overlay() {
        let mut app = create_test_app();
        app.show_collections = true;
        app.show_history = true;
        app.show_environments = true;
        app.active_field = Field::Collections;

        app.exit_overlay();

        assert!(!app.show_collections);
        assert!(!app.show_history);
        assert!(!app.show_environments);
        assert_eq!(app.active_field, Field::NavPanel);
    }

    #[test]
    fn test_apply_request_headers_keeps_defaults_for_sparse_requests() {
        let mut app = create_test_app();
        let default_headers = app.config.app.default_headers.clone();

        app.apply_request_headers(HashMap::new());

        assert_eq!(app.headers.get("Accept"), default_headers.get("Accept"));
        assert_eq!(
            app.headers.get("Accept-Encoding"),
            default_headers.get("Accept-Encoding")
        );
        assert_eq!(
            app.headers.get("Connection"),
            default_headers.get("Connection")
        );
        assert!(app.header_enabled.values().all(|enabled| *enabled));
    }

    #[test]
    fn test_apply_request_headers_overrides_defaults_case_insensitively() {
        let mut app = create_test_app();
        let mut request_headers = HashMap::new();
        request_headers.insert("accept".to_string(), "application/json".to_string());

        app.apply_request_headers(request_headers);

        assert_eq!(
            app.headers.get("accept"),
            Some(&"application/json".to_string())
        );
        assert!(!app.headers.contains_key("Accept"));
        assert_eq!(
            app.headers.get("Accept-Encoding"),
            app.config.app.default_headers.get("Accept-Encoding")
        );
    }

    mod field_navigation_main {
        use super::*;

        #[test]
        fn test_main_navigation_forward() {
            let field = Field::Url;
            assert_eq!(field.next(NavigationContext::Main), Field::SendButton);

            let field = Field::SendButton;
            assert_eq!(field.next(NavigationContext::Main), Field::SaveButton);

            let field = Field::SaveButton;
            assert_eq!(field.next(NavigationContext::Main), Field::Headers);

            let field = Field::Headers;
            assert_eq!(field.next(NavigationContext::Main), Field::RequestBody);

            let field = Field::RequestBody;
            assert_eq!(field.next(NavigationContext::Main), Field::ResponseHeaders);

            let field = Field::ResponseHeaders;
            assert_eq!(field.next(NavigationContext::Main), Field::ResponseCookies);

            let field = Field::ResponseCookies;
            assert_eq!(field.next(NavigationContext::Main), Field::ResponseBody);

            let field = Field::ResponseBody;
            assert_eq!(field.next(NavigationContext::Main), Field::Method);

            let field = Field::Method;
            assert_eq!(field.next(NavigationContext::Main), Field::NavPanel);

            let field = Field::NavPanel;
            assert_eq!(field.next(NavigationContext::Main), Field::Url);
        }

        #[test]
        fn test_main_navigation_backward() {
            let field = Field::Url;
            assert_eq!(field.previous(NavigationContext::Main), Field::NavPanel);

            let field = Field::SendButton;
            assert_eq!(field.previous(NavigationContext::Main), Field::Url);

            let field = Field::SaveButton;
            assert_eq!(field.previous(NavigationContext::Main), Field::SendButton);

            let field = Field::Headers;
            assert_eq!(field.previous(NavigationContext::Main), Field::SaveButton);

            let field = Field::RequestBody;
            assert_eq!(field.previous(NavigationContext::Main), Field::Headers);

            let field = Field::ResponseHeaders;
            assert_eq!(field.previous(NavigationContext::Main), Field::RequestBody);

            let field = Field::ResponseCookies;
            assert_eq!(
                field.previous(NavigationContext::Main),
                Field::ResponseHeaders
            );

            let field = Field::ResponseBody;
            assert_eq!(
                field.previous(NavigationContext::Main),
                Field::ResponseCookies
            );

            let field = Field::Method;
            assert_eq!(field.previous(NavigationContext::Main), Field::ResponseBody);

            let field = Field::NavPanel;
            assert_eq!(field.previous(NavigationContext::Main), Field::Method);
        }

        #[test]
        fn test_main_navigation_cycle() {
            let mut field = Field::Url;

            // Test full forward cycle
            field = field.next(NavigationContext::Main); // SendButton
            field = field.next(NavigationContext::Main); // SaveButton
            field = field.next(NavigationContext::Main); // Headers
            field = field.next(NavigationContext::Main); // RequestBody
            field = field.next(NavigationContext::Main); // ResponseHeaders
            field = field.next(NavigationContext::Main); // ResponseCookies
            field = field.next(NavigationContext::Main); // ResponseBody
            field = field.next(NavigationContext::Main); // Method
            field = field.next(NavigationContext::Main); // NavPanel
            field = field.next(NavigationContext::Main); // Url

            assert_eq!(field, Field::Url);
        }

        #[test]
        fn test_fallback_to_main_flow() {
            // Test that overlay fields fallback to main flow in main context
            let field = Field::Collections;
            assert_eq!(field.next(NavigationContext::Main), Field::Url);

            let field = Field::History;
            assert_eq!(field.previous(NavigationContext::Main), Field::NavPanel);
        }
    }

    mod field_navigation_overlays {
        use super::*;

        #[test]
        fn test_collections_navigation_stays_in_context() {
            let field = Field::Collections;
            assert_eq!(
                field.next(NavigationContext::Collections),
                Field::Collections
            );
            assert_eq!(
                field.previous(NavigationContext::Collections),
                Field::Collections
            );

            // Even main fields should stay in collections context
            let field = Field::Url;
            assert_eq!(
                field.next(NavigationContext::Collections),
                Field::Collections
            );
        }

        #[test]
        fn test_history_navigation_stays_in_context() {
            let field = Field::History;
            assert_eq!(field.next(NavigationContext::History), Field::History);
            assert_eq!(field.previous(NavigationContext::History), Field::History);

            // Even main fields should stay in history context
            let field = Field::Method;
            assert_eq!(field.next(NavigationContext::History), Field::History);
        }

        #[test]
        fn test_environments_navigation_stays_in_context() {
            let field = Field::Environments;
            assert_eq!(
                field.next(NavigationContext::Environments),
                Field::Environments
            );
            assert_eq!(
                field.previous(NavigationContext::Environments),
                Field::Environments
            );

            // Even main fields should stay in environments context
            let field = Field::SaveButton;
            assert_eq!(
                field.next(NavigationContext::Environments),
                Field::Environments
            );
        }
    }

    mod flows {
        use super::*;

        #[test]
        fn test_tab_navigation_respects_context() {
            let mut app = create_test_app();
            app.active_field = Field::Url;

            // In main context, should navigate normally
            let context = app.get_navigation_context();
            app.active_field = app.active_field.next(context);
            assert_eq!(app.active_field, Field::SendButton);

            // Switch to collections context
            app.show_collections = true;
            app.active_field = Field::Collections;

            let context = app.get_navigation_context();
            assert_eq!(context, NavigationContext::Collections);

            // Navigation should stay in collections
            app.active_field = app.active_field.next(context);
            assert_eq!(app.active_field, Field::Collections);
        }

        #[test]
        fn test_escape_from_overlay_restores_main_navigation() {
            let mut app = create_test_app();

            // Start in main context
            app.active_field = Field::Headers;
            assert_eq!(app.get_navigation_context(), NavigationContext::Main);

            // Enter collections overlay
            app.show_collections = true;
            app.active_field = Field::Collections;
            assert_eq!(app.get_navigation_context(), NavigationContext::Collections);

            // Exit overlay
            app.exit_overlay();

            // Should be back in main context with focus on nav panel
            assert_eq!(app.get_navigation_context(), NavigationContext::Main);
            assert_eq!(app.active_field, Field::NavPanel);

            // Navigation should work normally again
            let context = app.get_navigation_context();
            app.active_field = app.active_field.next(context);
            assert_eq!(app.active_field, Field::Url);
        }

        #[test]
        fn test_multiple_overlays_precedence() {
            let mut app = create_test_app();

            // Open multiple overlays (this shouldn't happen in practice but test defensive behavior)
            app.show_history = true;
            app.show_environments = true;
            app.show_collections = true;

            // Collections should take precedence
            assert_eq!(app.get_navigation_context(), NavigationContext::Collections);

            // Exit overlay should close all and return to main
            app.exit_overlay();
            assert_eq!(app.get_navigation_context(), NavigationContext::Main);
            assert!(!app.show_collections);
            assert!(!app.show_history);
            assert!(!app.show_environments);
        }
    }

    mod edge_cases {
        use super::*;

        #[test]
        fn test_navigation_from_invalid_field() {
            // Test navigation when active_field doesn't match current context
            let mut app = create_test_app();
            app.show_collections = true;
            app.active_field = Field::Url; // Wrong field for collections context

            let context = app.get_navigation_context();
            let next_field = app.active_field.next(context);

            // Should normalize to collections field
            assert_eq!(next_field, Field::Collections);
        }

        #[test]
        fn test_consistent_context_detection() {
            let mut app = create_test_app();

            // Test that context detection is consistent
            for _ in 0..10 {
                assert_eq!(app.get_navigation_context(), NavigationContext::Main);
            }

            app.show_environments = true;
            for _ in 0..10 {
                assert_eq!(
                    app.get_navigation_context(),
                    NavigationContext::Environments
                );
            }
        }
    }
}
