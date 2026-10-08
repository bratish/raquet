use raquet::app::command::ImportTarget;
use raquet::app::{App, Command, CommandExecutor};
use raquet::data::importers::{self, ImportFormat};
use raquet::models::{CollectionItem, GraphQlBody, RequestBodyKind};
use serde_json::{json, Value};
use std::collections::HashMap;

// Schema emitted by the published 0.1.0 crate, not a 0.2 export.
fn published_collection() -> Value {
    let request = json!({"name":"保存","request":{"method":"POST","url":"http://127.0.0.1/old",
        "header":[{"key":"X-Old","value":"kept"}],"body":{"mode":"raw","raw":"a=1\n"}},"response":[]});
    json!({"info":{"name":"Before","description":"original","created_at":"2024-12-21T18:46:24.123456789Z"},
        "item":[request,{"name":"nested","item":[request]},{"name":"empty","item":[]}]})
}

#[tokio::test]
async fn published_upgrade_preserves_collections_history_and_exact_headers_after_save() {
    let dir = tempfile::tempdir().unwrap();
    let p = |name| dir.path().join(name);
    let collection = json!([published_collection()]).to_string();
    let config = "timeout_seconds=17\nmax_response_size=4567\nhistory_size=211\ndefault_url='http://127.0.0.1/start'\n[default_headers]\nAuthorization='synthetic-only'\n";
    let history = json!([{"timestamp":"2024-12-21T18:46:24Z","request":{
        "url":"http://127.0.0.1/old","method":"POST","headers":{},"body":"raw"},
        "response":{"status":201,"status_text":"Created","headers":{},"body":"ok","time_ms":7,"size_bytes":2}}]).to_string();
    std::fs::write(p("collections.json"), &collection).unwrap();
    std::fs::write(p("config.toml"), config).unwrap();
    std::fs::write(p("history.json"), &history).unwrap();
    let mut app = App::load_from(dir.path()).unwrap();
    for pass in 0..2 {
        let c = app.collection_manager.get_collection("Before").unwrap();
        assert_eq!(c.requests.len(), 3 + pass);
        assert_eq!(c.info.description, "original");
        assert_eq!(
            c.info.created_at.to_string(),
            "2024-12-21T18:46:24.123456789Z"
        );
        let CollectionItem::Request(saved) = c.requests[0].clone() else {
            panic!()
        };
        let CollectionItem::Folder(folder) = &c.requests[1] else {
            panic!()
        };
        assert_eq!(folder.name, "nested");
        assert!(matches!(&folder.item[..], [CollectionItem::Request(r)] if r.name == saved.name));
        assert!(
            matches!(&c.requests[2], CollectionItem::Folder(f) if f.name == "empty" && f.item.is_empty())
        );
        assert_eq!(saved.name, "保存");
        let settings = &app.config.app;
        assert_eq!(
            (
                settings.timeout_seconds,
                settings.max_response_size,
                settings.history_size
            ),
            (17, 4567, 211)
        );
        assert_eq!(settings.default_url, "http://127.0.0.1/start");
        assert_eq!(settings.default_headers.len(), 1);
        assert_eq!(settings.default_headers["Authorization"], "synthetic-only");
        assert_eq!(
            app.history.get_entries()[0]
                .response
                .as_ref()
                .unwrap()
                .status,
            Some(201)
        );
        // On the second pass check the edited copy saved in the first pass too.
        if pass == 1 {
            let CollectionItem::Request(copy) = c.requests[3].clone() else {
                panic!()
            };
            app.load_saved_request(&copy).unwrap();
            assert!(!app.headers.contains_key("Authorization"));
        }
        app.load_saved_request(&saved).unwrap();
        assert_eq!(
            app.headers,
            HashMap::from([("X-Old".into(), "kept".into())])
        );
        assert_eq!(app.method.as_str(), "POST");
        assert_eq!(app.body, "a=1\n");
        assert_eq!(app.url, "http://127.0.0.1/old");
        if pass == 0 {
            assert_eq!(
                std::fs::read_to_string(p("collections.json")).unwrap(),
                collection
            );
            assert_eq!(std::fs::read_to_string(p("config.toml")).unwrap(), config);
            app.save_to_collection("Before").unwrap();
            app.config.save().unwrap();
            app = App::load_from(dir.path()).unwrap();
        }
    }
    app.show_history = true;
    app.history_detail_visible = true;
    app.history_detail_focus = raquet::app::HistoryDetailFocus::Use;
    app.handle_key(crossterm::event::KeyCode::Enter.into())
        .await;
    assert!(!app.show_history);
    assert!(
        app.headers.is_empty(),
        "history must not acquire new configured credentials"
    );
    assert_eq!(app.body, "raw");
    assert_eq!(std::fs::read_to_string(p("history.json")).unwrap(), history);
}

#[test]
fn published_upgrade_refuses_ambiguous_or_unrepresentable_data_without_writing() {
    let mut both = published_collection();
    both["requests"] = json!([]);
    let mut repeated_header = published_collection();
    repeated_header["item"][0]["request"]["header"]
        .as_array_mut()
        .unwrap()
        .push(json!({"key":"x-OLD","value":"different"}));
    let mut unsupported = published_collection();
    unsupported["item"][0]["request"]["body"]["mode"] = json!("file");
    let mut responses = published_collection();
    responses["item"][0]["response"] = json!([{}]);
    for value in [
        json!([both]),
        json!([repeated_header]),
        json!([unsupported]),
        json!([responses]),
        json!([published_collection(), published_collection()]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("collections.json");
        let bytes = value.to_string();
        std::fs::write(&path, &bytes).unwrap();
        assert!(App::load_from(dir.path()).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), bytes);
    }
}

#[test]
fn published_upgrade_respects_disabled_history_and_rejects_conflicting_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    std::fs::write(&path, "history_size=0").unwrap();
    let app = App::load_from(dir.path()).unwrap();
    assert_eq!(app.config.app.history_size, 0);
    assert!(app.config.app.default_headers.is_empty());
    let mixed = "history_size=0\n[app]\nhistory_size=5\n";
    std::fs::write(&path, mixed).unwrap();
    assert!(App::load_from(dir.path()).is_err());
    assert_eq!(std::fs::read_to_string(path).unwrap(), mixed);
}

fn postman(request: Value) -> String {
    json!({"info":{"name":"Safety"},"variable":[{"key":"token","value":"synthetic"}],"item":[{"name":"Test","request":request}]}).to_string()
}

async fn import(app: &mut App, path: &std::path::Path) -> anyhow::Result<String> {
    CommandExecutor::execute(
        app,
        Command::Import {
            target: ImportTarget::Auto {
                path: path.to_string_lossy().into_owned(),
            },
        },
    )
    .await
}

#[tokio::test]
async fn yaak_rejections_leave_existing_stores_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::load_from(dir.path()).unwrap();
    let path = dir.path().join("yaak.json");
    let base = json!({"resources":{"workspaces":[{"id":"w","name":"Safe"}],"httpRequests":[{
        "workspaceId":"w","method":"POST","name":"Check","url":"https://example.invalid"}]}});
    std::fs::write(&path, base.to_string()).unwrap();
    import(&mut app, &path).await.unwrap();
    let snapshot = || {
        ["collections.json", "environments.json", "history.json"]
            .map(|p| std::fs::read(dir.path().join(p)).ok())
    };
    let before = snapshot();
    for (pointer, value) in [
        (
            "/resources/httpRequests/0/url",
            json!("${[ some.plugin() ]}"),
        ),
        ("/resources/httpRequests/0/url", json!("${[ unfinished")),
        ("/resources/httpRequests/0/name", json!("Other/injected")),
        (
            "/resources/httpRequests/0",
            json!({"workspaceId":"w","name":"literal","url":"https://example.invalid",
            "method":"POST","bodyType":"text/plain","body":{"text":"literal {{not_a_yaak_variable}}"}}),
        ),
        (
            "/resources/httpRequests/0",
            json!({"workspaceId":"w","name":"q","url":"https://example.invalid","method":"GET",
            "urlParameters":[{"name":"p","value":"${[ q ]}"}]}),
        ),
        (
            "/resources",
            json!({"environments":[{"id":"e","parentModel":"environment","parentId":"absent"}]}),
        ),
        (
            "/resources",
            json!({"folders":[{"id":"1","name":"A"},{"id":"2","name":"A"}]}),
        ),
        ("/resources", json!({"grpcRequests":[{}]})),
        (
            "/resources/workspaces/0",
            json!({"id":"w","settingSendCookies":false}),
        ),
        ("/resources", json!(false)),
    ] {
        let mut input = base.clone();
        *input.pointer_mut(pointer).unwrap() = value;
        std::fs::write(&path, input.to_string()).unwrap();
        assert!(
            CommandExecutor::execute(
                &mut app,
                Command::Import {
                    target: ImportTarget::Explicit {
                        format: ImportFormat::Yaak,
                        path: path.to_string_lossy().into_owned()
                    }
                }
            )
            .await
            .is_err(),
            "accepted {input}"
        );
        assert_eq!(snapshot(), before);
        assert!(app.collection_manager.get_collection("Safe (2)").is_none());
    }
}

#[test]
fn config_save_uses_its_loaded_directory_and_memory_config_cannot_write() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("config.toml");
    let mut app = App::load_from(directory.path()).unwrap();
    app.config.app.timeout_seconds = 17;
    app.save_theme_config().unwrap();
    let reloaded = raquet::data::AppConfig::load_from(&path).unwrap();
    assert_eq!(reloaded.app.timeout_seconds, 17);
    assert!(raquet::data::AppConfig::default().save().is_err());
    assert!(!std::fs::read_to_string(path)
        .unwrap()
        .contains("source_path"));
}

#[test]
fn structured_bodies_and_disabled_headers_survive_save_restart() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = App::load_from(directory.path()).unwrap();
    let collection = importers::parse_from_str(ImportFormat::Postman, &postman(json!({
        "method":"POST","url":"http://127.0.0.1/graphql", "header":[{"key":"Authorization","value":"synthetic","disabled":true}],
        "body":{"mode":"graphql","graphql":{"query":"query { id }","variables":"{}"}}
    }))).unwrap();
    let CollectionItem::Request(saved) = &collection.requests[0] else {
        panic!()
    };
    app.load_saved_request(saved).unwrap();
    app.save_to_collection("Default Collection").unwrap();
    let mut reloaded = App::load_from(directory.path()).unwrap();
    let saved = match &reloaded
        .collection_manager
        .get_collection("Default Collection")
        .unwrap()
        .requests[0]
    {
        CollectionItem::Request(saved) => saved.clone(),
        _ => panic!(),
    };
    reloaded.load_saved_request(&saved).unwrap();
    assert!(matches!(
        reloaded.body_kind,
        Some(RequestBodyKind::Graphql(_))
    ));
    assert!(!reloaded.header_enabled["Authorization"]);
}

#[tokio::test]
async fn repeated_imports_preserve_collections_and_environment_values() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("collection with spaces.json");
    std::fs::write(&path, postman(json!({"url":"https://example.invalid"}))).unwrap();
    let mut app = App::in_memory();
    app.environment_manager
        .import_environment(
            "Safety Environment",
            HashMap::from([("token".into(), "original".into())]),
        )
        .unwrap();
    import(&mut app, &path).await.unwrap();
    import(&mut app, &path).await.unwrap();
    assert!(app.collection_manager.get_collection("Safety").is_some());
    assert!(app
        .collection_manager
        .get_collection("Safety (2)")
        .is_some());
    assert_eq!(app.selected_collection.as_deref(), Some("Safety (2)"));
    let environments = app.environment_manager.get_environments();
    assert_eq!(
        environments
            .iter()
            .find(|e| e.name == "Safety Environment")
            .unwrap()
            .variables["token"],
        "original"
    );
    assert!(environments
        .iter()
        .any(|e| e.name == "Safety Environment (2)"));
    assert!(environments
        .iter()
        .any(|e| e.name == "Safety Environment (3)"));
}

#[tokio::test]
async fn failed_environment_save_rolls_back_the_imported_collection() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = App::load_from(directory.path()).unwrap();
    let path = directory.path().join("import.json");
    std::fs::write(&path, postman(json!({"url":"https://example.invalid"}))).unwrap();
    let environments = directory.path().join("environments.json");
    std::fs::remove_file(&environments).unwrap();
    std::fs::create_dir(&environments).unwrap();
    assert!(import(&mut app, &path).await.is_err());
    assert!(app.collection_manager.get_collection("Safety").is_none());
    assert_eq!(app.environment_manager.get_environments().len(), 1);
    let persisted: Value = serde_json::from_str(
        &std::fs::read_to_string(directory.path().join("collections.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(persisted.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn invalid_imported_cookie_is_rejected_before_persistence() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("invalid-cookie.json");
    let mut value: Value =
        serde_json::from_str(&postman(json!({"url":"https://example.invalid"}))).unwrap();
    value["variable"] = json!([{"key":"base_url","value":"file:///not-an-http-origin"}]);
    value["cookie"] = json!([{"name":"session","value":"synthetic"}]);
    std::fs::write(&path, value.to_string()).unwrap();
    let mut app = App::in_memory();
    assert!(import(&mut app, &path).await.is_err());
    assert!(app.collection_manager.get_collection("Safety").is_none());
}

#[test]
fn cycles_missing_parents_and_external_refs_fail_promptly() {
    for value in [
        json!({"_type":"export","resources":[{"_id":"a","_type":"request_group","parentId":"b"},{"_id":"b","_type":"request_group","parentId":"a"}]}),
        json!({"_type":"export","resources":[{"_id":"a","_type":"request","parentId":"missing","name":"Test","url":"https://example.invalid"}]}),
    ] {
        assert!(importers::parse_from_str(ImportFormat::Insomnia, &value.to_string()).is_err());
    }
    for reference in [
        "#/components/schemas/Loop",
        "https://example.invalid/schema",
        "#/missing",
    ] {
        let value = json!({"openapi":"3.0.3","info":{"title":"References"},"paths":{},"components":{"schemas":{"Loop":{"$ref":reference}}}});
        assert!(importers::parse_from_str(ImportFormat::OpenApi, &value.to_string()).is_err());
    }
    let value = json!({"resources":{"folders":[{"id":"a","parentId":"a"}],"httpRequests":[]}});
    assert!(importers::parse_from_str(ImportFormat::Yaak, &value.to_string()).is_err());
}

#[test]
fn imported_scripts_and_file_uploads_are_rejected() {
    let script = "meta {\n name: Test\n}\nget {\n url: https://example.invalid\n}\nscript:pre-request {\n throw new Error('must not run');\n}";
    assert!(importers::parse_from_str(ImportFormat::Bruno, script).is_err());
    let input = postman(
        json!({"url":"https://example.invalid","body":{"mode":"formdata","formdata":[{"key":"upload","type":"file","src":"private.txt"}]}}),
    );
    assert!(importers::parse_from_str(ImportFormat::Postman, &input).is_err());
}

#[test]
fn yaak_invalid_resource_links_and_body_types_are_rejected() {
    let base = json!({"resources": {
        "workspaces":[{"id":"wk_test", "name":"Safety"}],
        "httpRequests":[{"id":"rq_test", "workspaceId":"wk_test", "name":"Test",
                         "method":"POST", "url":"https://example.invalid"}]
    }});
    for workspace in [json!("wk_other"), Value::Null] {
        let mut value = base.clone();
        value["resources"]["httpRequests"][0]["workspaceId"] = workspace;
        assert!(
            importers::parse_from_str(ImportFormat::Yaak, &value.to_string()).is_err(),
            "requests must not silently disappear on a workspace mismatch"
        );
    }
    for folders in [
        json!([{"id":"fl_a", "folderId":"missing"}]),
        json!([{"id":"fl_a", "folderId":"fl_b"}, {"id":"fl_b", "folderId":"fl_a"}]),
    ] {
        let mut value = base.clone();
        value["resources"]["folders"] = folders;
        assert!(importers::parse_from_str(ImportFormat::Yaak, &value.to_string()).is_err());
    }
    for body_type in ["binary", "application/octet-stream", "unknown"] {
        let mut value = base.clone();
        value["resources"]["httpRequests"][0]["bodyType"] = json!(body_type);
        value["resources"]["httpRequests"][0]["body"] = json!({"form":[{"name":"x","value":"y"}]});
        assert!(
            importers::parse_from_str(ImportFormat::Yaak, &value.to_string()).is_err(),
            "an unknown body mode must not fall back to URL-encoded form"
        );
    }
}

#[test]
fn yaak_conflicting_body_metadata_is_rejected() {
    let value = json!({"resources":{"httpRequests":[{
        "name":"Conflicting", "method":"POST", "url":"https://example.invalid",
        "bodyType":"application/json", "body":{"mimeType":"text/plain", "text":"{}"}
    }]}});
    let error = importers::parse_from_str(ImportFormat::Yaak, &value.to_string()).unwrap_err();
    assert!(error.to_string().contains("Conflicting Yaak"));
}

#[test]
fn yaak_raw_body_type_does_not_invent_a_content_type_header() {
    let source = json!({"resources":{"httpRequests":[{
        "name":"JSON", "method":"POST", "url":"https://example.invalid",
        "bodyType":"application/json", "body":{"text":"{}"}
    }]}});
    let collection = importers::parse_from_str(ImportFormat::Yaak, &source.to_string()).unwrap();
    let CollectionItem::Request(saved) = &collection.requests[0] else {
        panic!()
    };
    assert!(!saved
        .request
        .headers
        .keys()
        .any(|name| name.eq_ignore_ascii_case("content-type")));
    assert_eq!(saved.request.body.as_deref(), Some("{}"));
}

#[test]
fn yaak_native_forms_require_their_explicit_content_type() {
    for kind in ["application/x-www-form-urlencoded", "multipart/form-data"] {
        for headers in [
            json!([]),
            json!([{"name":"Content-Type", "value":kind, "enabled":false}]),
            json!([{"name":"Content-Type", "value":"text/plain"}]),
        ] {
            let source = json!({"resources":{"httpRequests":[{
                "name":"Form", "method":"POST", "url":"https://example.invalid",
                "bodyType":kind, "body":{"form":[{"name":"x", "value":"y"}]}, "headers":headers
            }]}});
            let error =
                importers::parse_from_str(ImportFormat::Yaak, &source.to_string()).unwrap_err();
            assert!(error.to_string().contains("enabled matching Content-Type"));
        }
    }
}

#[test]
fn unknown_methods_cannot_fall_back_to_get() {
    for (format, source) in [
        (
            ImportFormat::Postman,
            include_str!("fixtures/importers/postman_collection.json"),
        ),
        (
            ImportFormat::Insomnia,
            include_str!("fixtures/importers/insomnia_collection.json"),
        ),
        (
            ImportFormat::Yaak,
            include_str!("fixtures/importers/yaak_collection.json"),
        ),
    ] {
        let source = source.replace("\"GET\"", "\"PROPFIND\"");
        assert!(
            importers::parse_from_str(format, &source).is_err(),
            "{format}"
        );
    }
}

#[test]
fn unsupported_inheritance_and_security_never_disappear_silently() {
    let insomnia = json!({"resources":[
        {"_id":"ws","_type":"workspace","authentication":{"type":"bearer","token":"synthetic"}},
        {"_id":"req","_type":"request","parentId":"ws","url":"https://example.invalid"}
    ]});
    assert!(importers::parse_from_str(ImportFormat::Insomnia, &insomnia.to_string()).is_err());
    let yaak = json!({"resources":{"workspaces":[{"id":"ws","authentication":{"type":"bearer","token":"synthetic"}}],"httpRequests":[]}});
    assert!(importers::parse_from_str(ImportFormat::Yaak, &yaak.to_string()).is_err());
    for scheme in [
        json!({"type":"oauth2"}),
        json!({"type":"http","scheme":"digest"}),
    ] {
        let spec = json!({"openapi":"3.0.3","info":{"title":"Unsupported auth"},
            "security":[{"test":[]}],"components":{"securitySchemes":{"test":scheme}},
            "paths":{"/health":{"get":{}}}});
        assert!(importers::parse_from_str(ImportFormat::OpenApi, &spec.to_string()).is_err());
    }
}

#[tokio::test]
async fn invalid_graphql_variables_never_send_a_request() {
    let mut app = App::in_memory();
    app.url = "http://127.0.0.1:1/should-not-be-sent".into();
    app.body_kind = Some(RequestBodyKind::Graphql(GraphQlBody {
        query: "query { id }".into(),
        variables: Some("not JSON".into()),
        operation_name: None,
    }));
    app.send_request_async();
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while app.is_loading {
            app.check_pending_responses();
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert!(app
        .response
        .unwrap()
        .contains("GraphQL variables must be a JSON object"));
    assert!(app.response_metadata.is_none());
}

#[test]
fn query_parameters_are_inserted_before_fragments() {
    let mut url = "https://example.invalid/path?existing=1#section".to_string();
    importers::common::append_query_parameter(&mut url, "q", "hello world");
    assert_eq!(
        url,
        "https://example.invalid/path?existing=1&q=hello+world#section"
    );
}

#[test]
fn excessive_variable_expansion_preserves_original_tokens() {
    let mut variables = HashMap::from([("v0".to_string(), "x".repeat(1024))]);
    for index in 1..16 {
        variables.insert(
            format!("v{index}"),
            format!("{{{{v{}}}}}{{{{v{}}}}}", index - 1, index - 1),
        );
    }
    assert_eq!(
        raquet::utils::variables::substitute("{{v15}}", &variables),
        "{{v15}}"
    );
}

#[test]
fn multiline_cursor_movement_is_unicode_safe() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use raquet::app::{Field, InputMode};
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let mut app = App::in_memory();
        app.active_field = Field::RequestBody;
        app.input_mode = InputMode::Editing(Field::RequestBody);
        app.body = "é界\n😀a\nz".into();
        app.cursor_position = 5;
        app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE))
            .await;
        assert_eq!(app.cursor_position, 2);
        app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE))
            .await;
        assert_eq!(app.cursor_position, 5);
    });
}

#[cfg(unix)]
#[test]
fn bruno_directory_symlink_cycles_are_rejected() {
    let directory = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(directory.path(), directory.path().join("loop")).unwrap();
    assert!(importers::import_bundle_from_file(ImportFormat::Bruno, directory.path()).is_err());
    assert!(importers::detect_format(directory.path()).is_err());
}
