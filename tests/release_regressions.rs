use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use raquet::{
    app::{
        state::EnvironmentEditState, Command, CommandExecutor, Field, HeaderEditState, InputMode,
    },
    data::{postman, storage, CollectionManager},
    models::{Collection, CollectionInfo, CollectionItem, RequestBodyKind, SavedRequest},
    App,
};
use serde_json::{json, Value};
use std::{collections::HashMap, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    task::JoinHandle,
};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn request(value: Value) -> SavedRequest {
    let collection = postman::parse_from_str(
        &json!({"info":{"name":"Tests"}, "item":[{"name":"Request", "request":value}]}).to_string(),
    )
    .unwrap();
    match &collection.requests[0] {
        CollectionItem::Request(request) => request.clone(),
        _ => panic!("Expected request"),
    }
}

async fn server(
    status: &str,
    headers: &str,
    body: &[u8],
    delay: Duration,
) -> (String, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let response = [
        format!("HTTP/1.1 {status}\r\nConnection: close\r\n{headers}\r\n").into_bytes(),
        body.to_vec(),
    ]
    .concat();
    let task = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut input = Vec::new();
        loop {
            let mut chunk = [0; 1024];
            let length = stream.read(&mut chunk).await.unwrap();
            if length == 0 {
                break;
            }
            input.extend_from_slice(&chunk[..length]);
            if let Some(end) = input.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                let header = String::from_utf8_lossy(&input[..end]);
                let length = header
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                if input.len() >= end + 4 + length {
                    break;
                }
            }
        }
        tokio::time::sleep(delay).await;
        let _ = stream.write_all(&response).await;
        String::from_utf8(input).unwrap()
    });
    (url, task)
}

async fn finish(app: &mut App) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while app.is_loading {
            tokio::time::sleep(Duration::from_millis(5)).await;
            app.check_pending_responses();
        }
    })
    .await
    .expect("Request did not complete");
}

#[tokio::test]
async fn yaak_unresolved_header_or_body_never_reaches_network_or_replay_history() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    for (headers, body) in [
        (json!([{"name":"X-Test","value":"${[ missing ]}"}]), "fixed"),
        (json!([]), "payload=${[ missing ]}"),
    ] {
        let source = json!({"resources":{"httpRequests":[{"name":"stop","url":format!("http://{}",listener.local_addr().unwrap()),
            "method":"POST","headers":headers,"bodyType":"text/plain","body":{"text":body}}]}});
        let c = raquet::data::importers::parse_from_str(
            raquet::data::importers::ImportFormat::Yaak,
            &source.to_string(),
        )
        .unwrap();
        let CollectionItem::Request(r) = &c.requests[0] else {
            panic!()
        };
        let mut app = App::in_memory();
        app.load_saved_request(r).unwrap();
        app.send_request_async();
        finish(&mut app).await;
        assert!(app.response.as_deref().unwrap().contains("not sent"));
        assert!(app.history.get_entries().is_empty());
    }
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn imported_request_sends_auth_unicode_body_and_correct_host() {
    let (url, received) = server(
        "200 OK",
        "Content-Type: application/json\r\nContent-Length: 2\r\n",
        b"{}",
        Duration::ZERO,
    )
    .await;
    let collection = postman::parse_from_str(&json!({
        "info":{"name":"API"},
        "variable":[{"key":"base", "value":url},{"key":"token", "value":"test-token"}],
        "auth":{"type":"bearer", "bearer":[{"key":"token", "value":"{{token}}"}]},
        "item":[{"name":"Users", "item":[{"name":"Create", "request":{
            "method":"POST", "url":"{{base}}/users", "body":{"mode":"raw", "raw":"{\"name\":\"café\"}"},
            "header":[{"key":"X-Disabled", "value":"secret", "disabled":true}]
        }}]}]
    }).to_string()).unwrap();
    let CollectionItem::Request(saved) = &collection.requests[0] else {
        panic!()
    };
    assert_eq!(saved.name, "Users/Create");
    let mut app = App::in_memory();
    app.load_saved_request(saved).unwrap();
    app.send_request_async();
    finish(&mut app).await;
    assert_eq!(app.response_metadata.as_ref().unwrap().status, 200);
    let sent = received.await.unwrap();
    assert!(sent.contains("POST /users HTTP/1.1"));
    assert!(sent
        .to_lowercase()
        .contains(&format!("host: {}", url.trim_start_matches("http://"))));
    assert!(sent.contains("authorization: Bearer test-token"));
    assert!(sent.contains("content-length: 16"));
    assert!(!sent.to_lowercase().contains("x-disabled"));
    assert!(sent.ends_with("{\"name\":\"café\"}"));
    assert_eq!(app.history.get_entries().len(), 1);
}

#[tokio::test]
async fn batch_stays_responsive_and_counts_http_errors() {
    let (good, received_good) = server(
        "200 OK",
        "Content-Length: 2\r\n",
        b"ok",
        Duration::from_millis(100),
    )
    .await;
    let (bad, received_bad) =
        server("500 Error", "Content-Length: 3\r\n", b"bad", Duration::ZERO).await;
    let mut app = App::in_memory();
    app.start_batch(
        "Mixed",
        vec![request(json!({"url":good})), request(json!({"url":bad}))],
    );
    assert!(app.is_loading);
    app.handle_key(key(KeyCode::Tab)).await;
    assert_eq!(app.active_field, Field::SendButton);
    finish(&mut app).await;
    assert!(app
        .response
        .as_ref()
        .unwrap()
        .contains("Total: 2 | Success: 1 | Failed: 1"));
    assert_eq!(app.history.get_entries().len(), 2);
    received_good.await.unwrap();
    received_bad.await.unwrap();
}

#[tokio::test]
async fn response_limit_applies_to_streamed_bodies() {
    let (url, task) = server(
        "200 OK",
        "Transfer-Encoding: chunked\r\n",
        b"6\r\nabcdef\r\n0\r\n\r\n",
        Duration::ZERO,
    )
    .await;
    let mut app = App::in_memory();
    app.config.app.max_response_size = 4;
    app.url = url;
    app.send_request_async();
    finish(&mut app).await;
    assert!(app.response_metadata.is_none());
    assert!(app.response.as_ref().unwrap().contains("max_response_size"));
    task.await.unwrap();
}

#[tokio::test]
async fn configured_timeout_applies() {
    let (url, task) = server(
        "200 OK",
        "Content-Length: 0\r\n",
        b"",
        Duration::from_secs(3),
    )
    .await;
    let mut app = App::in_memory();
    app.config.app.timeout_seconds = 1;
    app.url = url;
    app.send_request_async();
    finish(&mut app).await;
    assert!(app.response_metadata.is_none());
    assert!(app.response.as_ref().unwrap().contains("timed out"));
    task.abort();
}

#[tokio::test]
async fn response_cookies_survive_redirects() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let final_task = tokio::spawn(async move {
        let mut last = Vec::new();
        for response in [
            "HTTP/1.1 302 Found\r\nLocation: /next\r\nSet-Cookie: redirect_test=value; Path=/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
        ] {
            let (mut socket, _) = listener.accept().await.unwrap();
            last.clear();
            while !last.windows(4).any(|s|s==b"\r\n\r\n") {
                let mut buf = [0;1024];
                let n = socket.read(&mut buf).await.unwrap();
                assert!(n>0);
                last.extend_from_slice(&buf[..n]);
            }
            socket.write_all(response.as_bytes()).await.unwrap();
        }
        String::from_utf8(last).unwrap()
    });
    let mut app = App::in_memory();
    app.url = url;
    app.send_request_async();
    finish(&mut app).await;
    assert!(app
        .response_metadata
        .unwrap()
        .response_cookies
        .iter()
        .any(|cookie| cookie.starts_with("redirect_test=value")));
    assert!(final_task.await.unwrap().contains("redirect_test=value"));
}

#[tokio::test]
async fn different_origin_redirect_is_displayed_for_manual_followup() {
    let (url, task) = server(
        "307 Temporary Redirect",
        "Location: https://example.invalid/next\r\nContent-Length: 0\r\n",
        b"",
        Duration::ZERO,
    )
    .await;
    let mut app = App::in_memory();
    app.url = url;
    app.send_request_async();
    finish(&mut app).await;
    assert_eq!(app.response_metadata.unwrap().status, 307);
    task.await.unwrap();
}

#[test]
fn imports_scalar_variables_structured_urls_and_auth_overrides() {
    let collection = postman::parse_from_str(&json!({
        "info":{"name":"API"},
        "variable":[{"key":"domain", "value":"example.com"},{"key":"number", "value":42}],
        "auth":{"type":"bearer", "bearer":[{"key":"token", "value":"parent"}]},
        "item":[{"name":"Test", "request":{
            "method":"HEAD", "url":{"protocol":"https", "host":["{{domain}}"], "path":["users",":id"],
            "variable":[{"key":"id","value":"{{number}}"}], "query":[{"key":"a","value":"x y"},{"key":"skip","value":"x","disabled":true}]},
            "auth":{"type":"noauth"}
        }}]
    }).to_string()).unwrap();
    let CollectionItem::Request(saved) = &collection.requests[0] else {
        panic!()
    };
    assert_eq!(saved.request.url, "https://example.com/users/42?a=x+y");
    assert!(!saved.request.headers.contains_key("Authorization"));
    assert!(saved
        .request
        .disabled_headers
        .contains(&"Authorization".to_string()));
}

#[test]
fn unsupported_imports_fail_instead_of_changing_requests() {
    for extra in [
        json!({"body":{"mode":"file", "file":{"src":"private.txt"}}}),
        json!({"auth":{"type":"oauth2"}}),
        json!({"method":"PROPFIND"}),
        json!({"event":[{"listen":"prerequest", "script":{"exec":["pm.variables.set('a', 'b')"]}}]}),
    ] {
        let mut req = json!({"url":"https://example.com"});
        req.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let input =
            json!({"info":{"name":"API"},"item":[{"name":"Broken", "request":req}]}).to_string();
        let error = postman::parse_from_str(&input).unwrap_err();
        assert!(format!("{error:#}").contains("Broken"));
    }
}

#[test]
fn importing_twice_preserves_the_existing_collection() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("import.json");
    storage::write_json(&input, &json!({"info":{"name":"API"},"item":[]})).unwrap();
    let mut manager = CollectionManager::load_from(dir.path().join("collections.json")).unwrap();
    assert_eq!(
        manager
            .import_postman_collection(input.to_str().unwrap())
            .unwrap(),
        "API"
    );
    assert_eq!(
        manager
            .import_postman_collection(input.to_str().unwrap())
            .unwrap(),
        "API (2)"
    );
    let reloaded = CollectionManager::load_from(dir.path().join("collections.json")).unwrap();
    assert!(reloaded.get_collection("API").is_some());
    assert!(reloaded.get_collection("API (2)").is_some());
}

#[test]
fn malformed_saved_data_is_never_silently_reset() {
    for name in [
        "config.toml",
        "collections.json",
        "environments.json",
        "history.json",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        storage::write(&path, b"invalid {").unwrap();
        assert!(App::load_from(dir.path()).is_err(), "{name}");
        assert_eq!(std::fs::read(&path).unwrap(), b"invalid {");
    }
}

#[test]
fn config_defaults_and_example_parse() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    storage::write(
        &config,
        b"[app]\ndefault_url = 'https://example.com'\nhistory_size = 0\n",
    )
    .unwrap();
    let app = App::load_from(dir.path()).unwrap();
    assert_eq!(app.url, "https://example.com");
    assert!(app.headers.contains_key("Accept"));
    let _: raquet::data::AppConfig =
        toml::from_str(include_str!("../config.example.toml")).unwrap();
}

#[tokio::test]
async fn environment_command_switches_and_unknown_names_fail() {
    let mut app = App::in_memory();
    app.environment_manager.add_environment("Staging").unwrap();
    app.environment_manager
        .add_variable(1, "token", "value")
        .unwrap();
    CommandExecutor::execute(
        &mut app,
        Command::Environment {
            name: "Staging".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        app.environment_manager
            .process_variables("Bearer {{token}}"),
        "Bearer value"
    );
    assert!(CommandExecutor::execute(
        &mut app,
        Command::Environment {
            name: "Missing".into()
        }
    )
    .await
    .is_err());
}

#[tokio::test]
async fn saved_disabled_default_headers_stay_disabled() {
    let mut app = App::in_memory();
    app.header_enabled.insert("Accept".to_string(), false);
    app.save_to_collection("Default Collection").unwrap();
    CommandExecutor::execute(
        &mut app,
        Command::Load {
            collection: "Default Collection".into(),
        },
    )
    .await
    .unwrap();
    assert!(!app.header_enabled["Accept"]);
}

#[tokio::test]
async fn unicode_edits_and_empty_header_navigation_do_not_panic() {
    for field in [Field::Url, Field::RequestBody] {
        let mut app = App::in_memory();
        app.active_field = field;
        app.input_mode = InputMode::Editing(field);
        for ch in "é界🙂".chars() {
            app.handle_key(key(KeyCode::Char(ch))).await;
        }
        app.handle_key(key(KeyCode::Left)).await;
        app.handle_key(key(KeyCode::Backspace)).await;
        assert_eq!(
            if field == Field::Url {
                app.url
            } else {
                app.body
            },
            "é🙂"
        );
    }
    let mut app = App::in_memory();
    app.command_state.enter_command_mode(None);
    for ch in "é界🙂".chars() {
        app.command_state.insert_char(ch);
    }
    app.command_state.move_cursor(-1);
    app.command_state.delete_char();
    assert_eq!(app.command_state.input, "é🙂");
    app.command_state.exit_command_mode();
    app.headers.clear();
    app.active_field = Field::Headers;
    app.handle_key(key(KeyCode::Down)).await;
    assert_eq!(app.selected_header_index, 0);
}

#[test]
fn nested_and_cyclic_variables_are_deterministic() {
    let vars = HashMap::from([
        ("base".into(), "https://{{host}}".into()),
        ("host".into(), "example.com".into()),
        ("cycle".into(), "{{cycle}}".into()),
    ]);
    assert_eq!(
        raquet::utils::variables::substitute("{{base}}/{{cycle}}", &vars),
        "https://example.com/{{cycle}}"
    );
}

#[tokio::test]
async fn environment_name_editing_preserves_unicode_and_cursor_bounds() {
    let mut app = App::in_memory();
    app.show_environments = true;
    app.environment_edit_state = EnvironmentEditState::EditingName;
    for code in [KeyCode::Left, KeyCode::Right, KeyCode::Backspace] {
        assert!(!app.handle_key(key(code)).await);
        assert_eq!(app.environment_name_cursor, 0);
        assert!(app.environment_edit_name.is_empty());
    }
    for ch in "é界🙂".chars() {
        app.handle_key(key(KeyCode::Char(ch))).await;
    }
    app.handle_key(key(KeyCode::Right)).await;
    assert_eq!(app.environment_name_cursor, 3);
    app.handle_key(key(KeyCode::Left)).await;
    app.handle_key(key(KeyCode::Backspace)).await;
    assert_eq!(app.environment_edit_name, "é🙂");
    assert_eq!(app.environment_name_cursor, 1);
    app.handle_key(key(KeyCode::Left)).await;
    for code in [KeyCode::Left, KeyCode::Backspace] {
        app.handle_key(key(code)).await;
        assert_eq!(app.environment_name_cursor, 0);
        assert_eq!(app.environment_edit_name, "é🙂");
    }
    assert_eq!(
        app.environment_edit_state,
        EnvironmentEditState::EditingName
    );
}

#[tokio::test]
async fn header_backspace_preserves_unicode_and_cursor_bounds() {
    // Cover the focused editor and the normal-mode fallback used when another
    // field has focus but the header editing state is still active.
    for field in [Field::Headers, Field::Url] {
        let mut app = App::in_memory();
        app.active_field = field;
        app.header_edit_state = HeaderEditState::EditingValue;
        app.header_edit_value = "é界🙂".into();
        app.header_value_cursor = 2;
        assert!(!app.handle_key(key(KeyCode::Backspace)).await);
        assert_eq!(app.header_edit_value, "é🙂");
        assert_eq!(app.header_value_cursor, 1);
        app.header_value_cursor = 0;
        app.handle_key(key(KeyCode::Backspace)).await;
        assert_eq!(app.header_edit_value, "é🙂");
        assert_eq!(app.header_value_cursor, 0);
    }
}

#[tokio::test]
async fn body_backspace_preserves_structured_body_until_text_changes() {
    for field in [Field::Url, Field::RequestBody] {
        let mut app = App::in_memory();
        app.active_field = field;
        app.input_mode = InputMode::Editing(field);
        app.url = "é界🙂".into();
        app.body = "é界🙂".into();
        let structured = Some(RequestBodyKind::FormUrlEncoded { fields: Vec::new() });
        app.body_kind = structured.clone();
        app.cursor_position = 0;
        app.handle_key(key(KeyCode::Backspace)).await;
        assert_eq!(app.cursor_position, 0);
        assert_eq!(app.url, "é界🙂");
        assert_eq!(app.body, "é界🙂");
        assert_eq!(app.body_kind, structured);

        app.cursor_position = 2;
        app.handle_key(key(KeyCode::Backspace)).await;
        assert_eq!(app.cursor_position, 1);
        if field == Field::RequestBody {
            assert_eq!(app.body, "é🙂");
            assert_eq!(app.url, "é界🙂");
            assert_eq!(app.body_kind, None);
        } else {
            assert_eq!(app.url, "é🙂");
            assert_eq!(app.body, "é界🙂");
            assert_eq!(app.body_kind, structured);
        }
    }
}

#[tokio::test]
async fn response_scroll_up_preserves_zero_boundary() {
    let mut app = App::in_memory();
    app.active_field = Field::ResponseBody;
    app.response_scroll = 1;
    for _ in 0..3 {
        assert!(!app.handle_key(key(KeyCode::Up)).await);
        assert_eq!(app.response_scroll, 0);
        assert_eq!(app.active_field, Field::ResponseBody);
    }
}

#[test]
fn collection_persistence_preserves_newest_first_and_equal_timestamp_order() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("collections.json");
    let collections: Vec<_> = [("oldest", 1), ("equal-a", 2), ("newest", 3), ("equal-b", 2)]
        .into_iter()
        .map(|(name, seconds)| Collection {
            info: CollectionInfo {
                name: name.into(),
                description: String::new(),
                created_at: jiff::Timestamp::from_second(seconds).unwrap(),
            },
            requests: Vec::new(),
        })
        .collect();
    storage::write_json(&path, &collections).unwrap();
    let mut manager = CollectionManager::load_from(path.clone()).unwrap();
    let equal_order: Vec<_> = manager
        .get_collections()
        .values()
        .filter(|collection| collection.info.created_at.as_second() == 2)
        .map(|collection| collection.info.name.clone())
        .collect();
    manager
        .save_request("oldest", request(json!({"url":"https://example.invalid"})))
        .unwrap();
    let saved: Vec<Collection> = storage::read_json(&path).unwrap();
    let names: Vec<_> = saved
        .iter()
        .map(|collection| collection.info.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["newest", &equal_order[0], &equal_order[1], "oldest"]
    );
    assert_eq!(saved[3].requests.len(), 1);
}

#[test]
fn file_logger_keeps_filtering_timestamps_and_plain_text() {
    use log::Log;
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    struct Sink(Arc<Mutex<Vec<u8>>>);
    impl Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let output = Arc::new(Mutex::new(Vec::new()));
    // No global logger or process environment changes; mirror the file target
    // in main.rs while supplying the filter explicitly for this test.
    let logger = env_logger::Builder::new()
        .parse_filters("warn,raquet=info/keep")
        .target(env_logger::Target::Pipe(Box::new(Sink(output.clone()))))
        .write_style(env_logger::WriteStyle::Never)
        .build();
    for (level, message) in [
        (log::Level::Info, "keep this synthetic record"),
        (log::Level::Info, "drop this synthetic record"),
        (log::Level::Debug, "keep filtered debug record"),
    ] {
        logger.log(
            &log::Record::builder()
                .level(level)
                .target("raquet")
                .args(format_args!("{message}"))
                .build(),
        );
    }
    logger.flush();
    let text = String::from_utf8(output.lock().unwrap().clone()).unwrap();
    assert_eq!(text.lines().count(), 1);
    assert!(text.contains("INFO  raquet"));
    assert!(text.contains("keep this synthetic record"));
    assert!(!text.contains('\u{1b}'));
    let timestamp = text
        .trim_start_matches('[')
        .split_whitespace()
        .next()
        .unwrap();
    assert!(timestamp.parse::<jiff::Timestamp>().is_ok());
}

#[tokio::test]
async fn compressed_responses_are_decoded_and_limited() {
    use std::io::Write;
    let body = "a".repeat(4096);
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(body.as_bytes()).unwrap();
    let compressed = encoder.finish().unwrap();
    for limit in [100, 8192] {
        let (url, task) = server(
            "200 OK",
            &format!(
                "Content-Encoding: gzip\r\nContent-Length: {}\r\n",
                compressed.len()
            ),
            &compressed,
            Duration::ZERO,
        )
        .await;
        let mut app = App::in_memory();
        app.config.app.max_response_size = limit;
        app.url = url;
        app.send_request_async();
        finish(&mut app).await;
        if limit < body.len() {
            assert!(app.response.as_ref().unwrap().contains("max_response_size"));
            assert!(app.response_metadata.is_none());
        } else {
            assert_eq!(app.response.as_deref(), Some(body.as_str()));
            assert_eq!(app.response_metadata.unwrap().size_bytes, body.len());
        }
        task.await.unwrap();
    }
}

#[tokio::test]
async fn response_limits_use_decoded_bytes_at_the_boundary() {
    use std::io::Write;
    let body = b"library";
    let mut zlib = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    zlib.write_all(body).unwrap();
    // Standard Brotli encoding of the same seven safe fixture bytes.
    let br = vec![31, 6, 0, 240, 37, 0, 162, 144, 88, 2];
    for (coding, wire) in [("deflate", zlib.finish().unwrap()), ("br", br)] {
        for limit in [body.len() - 1, body.len()] {
            let (url, job) = server(
                "200 OK",
                &format!(
                    "Content-Encoding: {coding}\r\nContent-Length: {}\r\n",
                    wire.len()
                ),
                &wire,
                Duration::ZERO,
            )
            .await;
            let mut app = App::in_memory();
            app.url = url;
            app.config.app.max_response_size = limit;
            app.send_request_async();
            finish(&mut app).await;
            job.await.unwrap();
            if limit == body.len() {
                assert_eq!(app.response.as_deref(), Some("library"));
                assert_eq!(app.response_metadata.unwrap().size_bytes, body.len());
            } else {
                assert!(app.response_metadata.is_none());
                assert!(app
                    .response
                    .as_deref()
                    .unwrap()
                    .contains("max_response_size"));
            }
        }
    }
}

#[tokio::test]
async fn untrusted_tls_certificates_are_rejected() {
    use std::sync::Arc;
    use tokio_rustls::{rustls, TlsAcceptor};
    let rcgen::CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(vec!["localhost".into(), "127.0.0.1".into()]).unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.der().clone()],
            rustls::pki_types::PrivatePkcs8KeyDer::from(signing_key.serialize_der()).into(),
        )
        .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut app = App::in_memory();
    app.url = format!("https://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        match TlsAcceptor::from(Arc::new(config)).accept(stream).await {
            Ok(mut stream) => {
                let mut input = [0; 4096];
                let _ = stream.read(&mut input).await;
                let _ = stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
                    .await;
                true
            }
            Err(_) => false,
        }
    });
    app.send_request_async();
    finish(&mut app).await;
    assert!(app.response_metadata.is_none());
    let error = app.response.unwrap().to_lowercase();
    assert!(
        error.contains("certificate") || error.contains("issuer"),
        "{error}"
    );
    assert!(!task.await.unwrap());
}

#[test]
fn disabled_imported_headers_keep_their_values() {
    let saved = request(json!({"url":"https://example.com", "header":[
        {"key":"X-Optional","value":"value","disabled":true}
    ]}));
    let mut app = App::in_memory();
    app.load_saved_request(&saved).unwrap();
    assert_eq!(app.headers["X-Optional"], "value");
    assert!(!app.header_enabled["X-Optional"]);
}

#[test]
fn path_variables_before_query_strings_are_replaced() {
    let saved = request(json!({"url": {
        "raw":"https://example.com/users/:id?a=b#details",
        "variable":[{"key":"id","value":"42"}]
    }}));
    assert_eq!(
        saved.request.url,
        "https://example.com/users/42?a=b#details"
    );
}

#[test]
fn failed_saves_do_not_mutate_environment_state() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("environments.json");
    let mut manager = raquet::data::EnvironmentManager::load_from(path.clone()).unwrap();
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(manager.add_environment("Unsaved").is_err());
    assert_eq!(manager.get_environments().len(), 1);
}

#[tokio::test]
async fn save_dialog_uses_the_displayed_collection_order() {
    let mut app = App::in_memory();
    for name in ["Zulu", "Alpha"] {
        let mut collection = raquet::models::collection::create_default_collection();
        collection.info.name = name.into();
        app.collection_manager.save_collection(&collection).unwrap();
    }
    app.url = "https://example.com".into();
    app.save_dialog_visible = true;
    app.save_dialog_selected_index = 0;
    app.handle_key(key(KeyCode::Enter)).await;
    assert_eq!(
        app.collection_manager
            .get_collection("Alpha")
            .unwrap()
            .requests
            .len(),
        1
    );
    assert!(app
        .collection_manager
        .get_collection("Zulu")
        .unwrap()
        .requests
        .is_empty());
}

#[tokio::test]
async fn a_second_http_command_reports_busy_without_replacing_the_request() {
    let mut app = App::in_memory();
    app.is_loading = true;
    app.url = "https://example.com/original".into();
    let error = CommandExecutor::execute(
        &mut app,
        Command::Post {
            url: "https://example.com/other".into(),
        },
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("already running"));
    assert_eq!(app.url, "https://example.com/original");
    assert_eq!(app.method, raquet::HttpMethod::GET);
}
