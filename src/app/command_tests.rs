#[cfg(test)]
mod tests {
    use crate::app::command::*;
    use crate::app::App;
    use crate::data::importers::ImportFormat;
    use std::path::PathBuf;
    use tokio::sync::Mutex;

    static IMPORT_TEST_LOCK: Mutex<()> = Mutex::const_new(());

    fn fixture_path(name: &str) -> String {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("importers")
            .join(name)
            .to_string_lossy()
            .to_string()
    }

    #[test]
    fn test_command_state_lifecycle() {
        let mut state = CommandState::default();

        // Should start in visual mode
        assert_eq!(state.mode, CommandMode::Visual);
        assert!(state.input.is_empty());
        assert_eq!(state.cursor, 0);

        // Enter command mode
        state.enter_command_mode(None);
        assert_eq!(state.mode, CommandMode::Command);
        assert!(state.input.is_empty());
        assert_eq!(state.cursor, 0);

        // Exit command mode
        state.exit_command_mode();
        assert_eq!(state.mode, CommandMode::Visual);
        assert!(state.input.is_empty());
        assert_eq!(state.cursor, 0);
    }

    #[test]
    fn test_command_input_manipulation() {
        let mut state = CommandState::default();
        state.enter_command_mode(None);

        // Insert characters
        state.insert_char('h');
        state.insert_char('e');
        state.insert_char('l');
        state.insert_char('p');
        assert_eq!(state.input, "help");
        assert_eq!(state.cursor, 4);

        // Move cursor
        state.move_cursor(-2);
        assert_eq!(state.cursor, 2);

        // Insert character at cursor position
        state.insert_char('l');
        assert_eq!(state.input, "hellp");
        assert_eq!(state.cursor, 3);

        // Delete character
        state.delete_char();
        assert_eq!(state.input, "help");
        assert_eq!(state.cursor, 2);

        // Clear input
        state.clear_input();
        assert!(state.input.is_empty());
        assert_eq!(state.cursor, 0);
    }

    #[test]
    fn test_command_history() {
        let mut state = CommandState::default();

        // Add commands to history
        state.add_to_history("get https://api.example.com".to_string());
        state.add_to_history("post https://api.example.com".to_string());
        state.add_to_history("help".to_string());

        assert_eq!(state.history.len(), 3);

        // Navigate history up
        state.navigate_history(true);
        assert_eq!(state.input, "help");
        assert_eq!(state.history_index, Some(2));

        // Navigate history up again
        state.navigate_history(true);
        assert_eq!(state.input, "post https://api.example.com");
        assert_eq!(state.history_index, Some(1));

        // Navigate history down
        state.navigate_history(false);
        assert_eq!(state.input, "help");
        assert_eq!(state.history_index, Some(2));

        // Navigate history down past end
        state.navigate_history(false);
        assert_eq!(state.input, "");
        assert_eq!(state.history_index, None);
    }

    #[test]
    fn test_command_parsing_http_methods() {
        // Test GET command
        let cmd = CommandParser::parse("get https://api.example.com").unwrap();
        match cmd {
            Command::Get { url } => assert_eq!(url, "https://api.example.com"),
            _ => panic!("Expected Get command"),
        }

        // Test POST command
        let cmd = CommandParser::parse("post https://api.example.com").unwrap();
        match cmd {
            Command::Post { url } => assert_eq!(url, "https://api.example.com"),
            _ => panic!("Expected Post command"),
        }

        // Test shortcuts
        let cmd = CommandParser::parse("g https://api.example.com").unwrap();
        match cmd {
            Command::Get { url } => assert_eq!(url, "https://api.example.com"),
            _ => panic!("Expected Get command"),
        }

        let cmd = CommandParser::parse("p https://api.example.com").unwrap();
        match cmd {
            Command::Post { url } => assert_eq!(url, "https://api.example.com"),
            _ => panic!("Expected Post command"),
        }

        // Test DELETE shortcuts
        let cmd = CommandParser::parse("delete https://api.example.com").unwrap();
        match cmd {
            Command::Delete { url } => assert_eq!(url, "https://api.example.com"),
            _ => panic!("Expected Delete command"),
        }

        let cmd = CommandParser::parse("del https://api.example.com").unwrap();
        match cmd {
            Command::Delete { url } => assert_eq!(url, "https://api.example.com"),
            _ => panic!("Expected Delete command"),
        }

        let cmd = CommandParser::parse("d https://api.example.com").unwrap();
        match cmd {
            Command::Delete { url } => assert_eq!(url, "https://api.example.com"),
            _ => panic!("Expected Delete command"),
        }
    }

    #[test]
    fn test_command_parsing_collections() {
        // Test save command
        let cmd = CommandParser::parse("save my-collection").unwrap();
        match cmd {
            Command::Save { collection } => assert_eq!(collection, "my-collection"),
            _ => panic!("Expected Save command"),
        }

        // Test load command
        let cmd = CommandParser::parse("load my-collection").unwrap();
        match cmd {
            Command::Load { collection } => assert_eq!(collection, "my-collection"),
            _ => panic!("Expected Load command"),
        }

        // Test shortcuts
        let cmd = CommandParser::parse("s my-collection").unwrap();
        match cmd {
            Command::Save { collection } => assert_eq!(collection, "my-collection"),
            _ => panic!("Expected Save command"),
        }

        let cmd = CommandParser::parse("l my-collection").unwrap();
        match cmd {
            Command::Load { collection } => assert_eq!(collection, "my-collection"),
            _ => panic!("Expected Load command"),
        }
    }

    #[test]
    fn test_command_parsing_headers() {
        // Test header command
        let cmd = CommandParser::parse("header Content-Type=application/json").unwrap();
        match cmd {
            Command::Header { key, value } => {
                assert_eq!(key, "Content-Type");
                assert_eq!(value, "application/json");
            }
            _ => panic!("Expected Header command"),
        }

        // Test header with spaces
        let cmd = CommandParser::parse("header Authorization=Bearer token123").unwrap();
        match cmd {
            Command::Header { key, value } => {
                assert_eq!(key, "Authorization");
                assert_eq!(value, "Bearer token123");
            }
            _ => panic!("Expected Header command"),
        }

        // Test header shortcut
        let cmd = CommandParser::parse("h X-API-Key=secret").unwrap();
        match cmd {
            Command::Header { key, value } => {
                assert_eq!(key, "X-API-Key");
                assert_eq!(value, "secret");
            }
            _ => panic!("Expected Header command"),
        }

        // Test remove header
        let cmd = CommandParser::parse("removeheader Content-Type").unwrap();
        match cmd {
            Command::RemoveHeader { key } => assert_eq!(key, "Content-Type"),
            _ => panic!("Expected RemoveHeader command"),
        }

        // Test remove header shortcuts
        let cmd = CommandParser::parse("rmheader Content-Type").unwrap();
        match cmd {
            Command::RemoveHeader { key } => assert_eq!(key, "Content-Type"),
            _ => panic!("Expected RemoveHeader command"),
        }

        let cmd = CommandParser::parse("rh Content-Type").unwrap();
        match cmd {
            Command::RemoveHeader { key } => assert_eq!(key, "Content-Type"),
            _ => panic!("Expected RemoveHeader command"),
        }
    }

    #[test]
    fn test_command_parsing_other() {
        let cmd = CommandParser::parse("importpostman ./collection.json").unwrap();
        match cmd {
            Command::ImportPostman { path } => assert_eq!(path, "./collection.json"),
            _ => panic!("Expected ImportPostman command"),
        }

        let cmd = CommandParser::parse("import postman ./collection.json").unwrap();
        match cmd {
            Command::Import { target } => match target {
                ImportTarget::Explicit { format, path } => {
                    assert_eq!(format, ImportFormat::Postman);
                    assert_eq!(path, "./collection.json");
                }
                _ => panic!("Expected explicit import target"),
            },
            _ => panic!("Expected Import command"),
        }

        let cmd = CommandParser::parse("imp bruno ./bruno_collection").unwrap();
        match cmd {
            Command::Import { target } => match target {
                ImportTarget::Explicit { format, path } => {
                    assert_eq!(format, ImportFormat::Bruno);
                    assert_eq!(path, "./bruno_collection");
                }
                _ => panic!("Expected explicit import target"),
            },
            _ => panic!("Expected Import command"),
        }

        let cmd = CommandParser::parse("import ./collection.json").unwrap();
        match cmd {
            Command::Import { target } => match target {
                ImportTarget::Auto { path } => assert_eq!(path, "./collection.json"),
                _ => panic!("Expected auto import target"),
            },
            _ => panic!("Expected Import command"),
        }

        // Test environment command
        let cmd = CommandParser::parse("environment production").unwrap();
        match cmd {
            Command::Environment { name } => assert_eq!(name, "production"),
            _ => panic!("Expected Environment command"),
        }

        let cmd = CommandParser::parse("env production").unwrap();
        match cmd {
            Command::Environment { name } => assert_eq!(name, "production"),
            _ => panic!("Expected Environment command"),
        }

        let cmd = CommandParser::parse("e production").unwrap();
        match cmd {
            Command::Environment { name } => assert_eq!(name, "production"),
            _ => panic!("Expected Environment command"),
        }

        // Test simple commands
        assert_eq!(CommandParser::parse("history").unwrap(), Command::History);
        assert_eq!(CommandParser::parse("hist").unwrap(), Command::History);
        assert_eq!(CommandParser::parse("clear").unwrap(), Command::Clear);
        assert_eq!(CommandParser::parse("c").unwrap(), Command::Clear);
        assert_eq!(CommandParser::parse("quit").unwrap(), Command::Quit);
        assert_eq!(CommandParser::parse("q").unwrap(), Command::Quit);
        assert_eq!(CommandParser::parse("help").unwrap(), Command::Help);
        assert_eq!(CommandParser::parse("?").unwrap(), Command::Help);
    }

    #[test]
    fn test_command_parsing_errors() {
        // Test empty command
        assert!(CommandParser::parse("").is_err());
        assert!(CommandParser::parse("   ").is_err());

        // Test unknown command
        assert!(CommandParser::parse("unknown").is_err());

        // Test commands without required arguments
        assert!(CommandParser::parse("get").is_err());
        assert!(CommandParser::parse("post").is_err());
        assert!(CommandParser::parse("save").is_err());
        assert!(CommandParser::parse("load").is_err());
        assert!(CommandParser::parse("importpostman").is_err());
        assert!(CommandParser::parse("import").is_err());
        assert!(CommandParser::parse("import postman").is_err());
        assert!(CommandParser::parse("header").is_err());
        assert!(CommandParser::parse("removeheader").is_err());
        assert!(CommandParser::parse("environment").is_err());

        // Test header command with invalid format
        assert!(CommandParser::parse("header invalid").is_err());
        assert!(CommandParser::parse("header =value").is_err());
    }

    #[test]
    fn test_command_suggestions() {
        // Test empty input
        let suggestions = CommandParser::get_suggestions("");
        assert!(suggestions.contains(&"get".to_string()));
        assert!(suggestions.contains(&"post".to_string()));
        assert!(suggestions.contains(&"help".to_string()));
        assert!(suggestions.contains(&"import".to_string()));

        // Test partial input
        let suggestions = CommandParser::get_suggestions("g");
        assert!(suggestions.contains(&"get".to_string()));
        assert!(!suggestions.contains(&"post".to_string()));

        // Test no matches
        let suggestions = CommandParser::get_suggestions("xyz");
        assert!(suggestions.is_empty());

        // Test case insensitive
        let suggestions = CommandParser::get_suggestions("G");
        assert!(suggestions.contains(&"get".to_string()));
    }

    #[test]
    fn test_help_content() {
        let help = CommandParser::get_help();

        // Should contain essential information
        let help_text = help.join("\n");
        assert!(help_text.contains("get"));
        assert!(help_text.contains("post"));
        assert!(help_text.contains("save"));
        assert!(help_text.contains("load"));
        assert!(help_text.contains("import [format] <path>"));
        assert!(help_text.contains("importpostman"));
        assert!(help_text.contains("header"));
        assert!(help_text.contains("environment"));
        assert!(help_text.contains("quit"));

        // Should be reasonably comprehensive
        assert!(help.len() > 10);
    }

    #[tokio::test]
    async fn test_command_execution_http_methods() {
        let mut app = App::in_memory();

        // Test GET command execution
        let result = CommandExecutor::execute(
            &mut app,
            Command::Get {
                url: "http://127.0.0.1:1/get".to_string(),
            },
        )
        .await;

        assert!(result.is_ok());
        assert_eq!(app.url, "http://127.0.0.1:1/get");
        assert_eq!(app.method, crate::app::HttpMethod::GET);

        // Each command starts from an idle request state.
        let mut app = App::in_memory();
        let result = CommandExecutor::execute(
            &mut app,
            Command::Post {
                url: "http://127.0.0.1:1/post".to_string(),
            },
        )
        .await;

        assert!(result.is_ok());
        assert_eq!(app.url, "http://127.0.0.1:1/post");
        assert_eq!(app.method, crate::app::HttpMethod::POST);
    }

    #[tokio::test]
    async fn test_command_execution_headers() {
        let mut app = App::in_memory();

        // Test adding header
        let result = CommandExecutor::execute(
            &mut app,
            Command::Header {
                key: "Content-Type".to_string(),
                value: "application/json".to_string(),
            },
        )
        .await;

        assert!(result.is_ok());
        assert_eq!(
            app.headers.get("Content-Type"),
            Some(&"application/json".to_string())
        );
        assert_eq!(app.header_enabled.get("Content-Type"), Some(&true));

        // Test removing header
        let result = CommandExecutor::execute(
            &mut app,
            Command::RemoveHeader {
                key: "Content-Type".to_string(),
            },
        )
        .await;

        assert!(result.is_ok());
        assert!(!app.headers.contains_key("Content-Type"));
        assert!(!app.header_enabled.contains_key("Content-Type"));

        // Test removing non-existent header
        let result = CommandExecutor::execute(
            &mut app,
            Command::RemoveHeader {
                key: "NonExistent".to_string(),
            },
        )
        .await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_command_execution_clear() {
        let mut app = App::in_memory();

        // Set up some state
        app.url = "https://example.com".to_string();
        app.body = "test body".to_string();
        app.headers.insert("Test".to_string(), "value".to_string());
        app.response = Some("test response".to_string());
        app.method = crate::app::HttpMethod::POST;

        // Execute clear command
        let result = CommandExecutor::execute(&mut app, Command::Clear).await;

        assert!(result.is_ok());
        assert!(app.url.is_empty());
        assert!(app.body.is_empty());
        assert!(app.headers.is_empty());
        assert!(app.response.is_none());
        assert_eq!(app.method, crate::app::HttpMethod::GET);
    }

    #[tokio::test]
    async fn test_command_execution_history() {
        let mut app = App::in_memory();

        // Execute history command
        let result = CommandExecutor::execute(&mut app, Command::History).await;

        assert!(result.is_ok());
        assert!(app.show_history);
        assert_eq!(app.active_field, crate::app::Field::History);
    }

    #[tokio::test]
    async fn test_command_execution_environment_switch() {
        let mut app = App::in_memory();
        let previous_active = app
            .environment_manager
            .get_active_environment()
            .map(|env| env.name.clone());
        let name = format!("Command Env {}", uuid::Uuid::new_v4());
        app.environment_manager
            .import_environment(
                &name,
                [("base_url".to_string(), "https://env.example".to_string())]
                    .into_iter()
                    .collect(),
            )
            .expect("environment should import");

        let result =
            CommandExecutor::execute(&mut app, Command::Environment { name: name.clone() }).await;

        assert!(result.is_ok(), "{:?}", result);
        assert_eq!(
            app.environment_manager
                .get_active_environment()
                .map(|env| env.name.as_str()),
            Some(name.as_str())
        );
        assert_eq!(
            app.environment_manager
                .process_variables("{{base_url}}/users"),
            "https://env.example/users"
        );
        if let Some(previous_active) = previous_active {
            app.environment_manager
                .set_active_environment_by_name(&previous_active)
                .ok();
        }
    }

    #[tokio::test]
    async fn test_command_execution_help() {
        let mut app = App::in_memory();

        // Execute help command
        let result = CommandExecutor::execute(&mut app, Command::Help).await;

        assert!(result.is_ok());
        let message = result.unwrap();
        assert!(message.contains("get"));
        assert!(message.contains("post"));
        assert!(message.contains("help"));
    }

    #[tokio::test]
    async fn test_command_execution_import_collection() {
        let _guard = IMPORT_TEST_LOCK.lock().await;
        let mut app = App::in_memory();
        let path = fixture_path("postman_collection.json");

        let result = CommandExecutor::execute(
            &mut app,
            Command::Import {
                target: ImportTarget::Explicit {
                    format: ImportFormat::Postman,
                    path: path.clone(),
                },
            },
        )
        .await;

        assert!(result.is_ok());
        assert_eq!(
            app.selected_collection,
            Some("Raquet Fixture API".to_string())
        );

        let collection = app
            .collection_manager
            .get_collection("Raquet Fixture API")
            .expect("imported collection should be saved");
        assert_eq!(collection.requests.len(), 5);
        let environment = app
            .environment_manager
            .get_environments()
            .iter()
            .find(|environment| environment.name == "Raquet Fixture API Environment")
            .expect("postman environment should be imported");
        assert_eq!(
            environment.variables.get("base_url"),
            Some(&"https://fixture.raquet.local".to_string())
        );
        let result = result.unwrap();
        assert!(result.contains("Imported postman collection"));
        assert!(result.contains("with 1 environment(s)"));
    }

    #[tokio::test]
    async fn test_command_execution_import_collection_auto() {
        let _guard = IMPORT_TEST_LOCK.lock().await;
        let mut app = App::in_memory();
        let path = fixture_path("postman_collection.json");

        let result = CommandExecutor::execute(
            &mut app,
            Command::Import {
                target: ImportTarget::Auto { path: path.clone() },
            },
        )
        .await;

        assert!(result.is_ok());
        assert_eq!(
            app.selected_collection,
            Some("Raquet Fixture API".to_string())
        );
        let result = result.unwrap();
        assert!(result.contains("Imported postman collection"));
        assert!(result.contains("with 1 environment(s)"));
    }

    #[tokio::test]
    async fn unsupported_import_auth_leaves_no_collection() {
        let _guard = IMPORT_TEST_LOCK.lock().await;
        let path = std::env::temp_dir().join(format!(
            "raquet-warning-postman-{}.json",
            uuid::Uuid::new_v4()
        ));
        std::fs::write(
            &path,
            r#"
{
  "info": { "name": "Warning Import" },
  "item": [
    {
      "name": "Digest Request",
      "request": {
        "method": "GET",
        "url": "https://example.com",
        "auth": { "type": "digest" }
      }
    }
  ]
}
            "#,
        )
        .expect("warning fixture should write");
        let mut app = App::in_memory();

        let result = CommandExecutor::execute(
            &mut app,
            Command::Import {
                target: ImportTarget::Explicit {
                    format: ImportFormat::Postman,
                    path: path.to_string_lossy().to_string(),
                },
            },
        )
        .await
        .expect_err("unsupported authentication must not be silently removed");

        assert!(format!("{result:#}").contains("auth type 'digest' is not supported"));
        assert!(app
            .collection_manager
            .get_collection("Warning Import")
            .is_none());

        std::fs::remove_file(path).ok();
    }

    #[test]
    fn test_command_equality() {
        // Test that command comparison works
        assert_eq!(
            Command::Get {
                url: "test".to_string()
            },
            Command::Get {
                url: "test".to_string()
            }
        );

        assert_ne!(
            Command::Get {
                url: "test1".to_string()
            },
            Command::Get {
                url: "test2".to_string()
            }
        );

        assert_eq!(Command::Help, Command::Help);
        assert_eq!(Command::Quit, Command::Quit);
        assert_eq!(Command::Clear, Command::Clear);
        assert_eq!(Command::History, Command::History);
    }
}
