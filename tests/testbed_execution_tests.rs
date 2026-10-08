use raquet::app::{App, RequestHandler};
use raquet::data::importers::{self, ImportFormat};
use raquet::models::{Collection, CollectionItem, SavedRequest};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone)]
struct CapturedRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: String,
}

fn pack_path(path: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("testbed")
        .join("packs")
        .join(path)
}

fn pack_template(path: &str) -> String {
    std::fs::read_to_string(pack_path(path)).expect("testbed pack should read")
}

fn pack_for_base_url(path: &str, base_url: &str) -> String {
    pack_template(path)
        .replace("http://127.0.0.1:8765", base_url)
        .replace("__BASE_URL__", base_url)
}

fn start_server(expected_requests: usize) -> (String, Arc<Mutex<Vec<CapturedRequest>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("server should bind");
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    let captured = Arc::new(Mutex::new(Vec::new()));
    let captured_for_thread = Arc::clone(&captured);

    std::thread::spawn(move || {
        for stream in listener.incoming().take(expected_requests) {
            let Ok(mut stream) = stream else {
                continue;
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .expect("timeout should set");
            if let Some(request) = read_request(&mut stream) {
                captured_for_thread.lock().unwrap().push(request);
            }
            let body = br#"{"ok":true}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.write_all(body);
        }
    });

    (base_url, captured)
}

fn read_request(stream: &mut TcpStream) -> Option<CapturedRequest> {
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 1024];
    let header_end;
    loop {
        let read = stream.read(&mut buffer).ok()?;
        if read == 0 {
            return None;
        }
        bytes.extend_from_slice(&buffer[..read]);
        if let Some(index) = find_header_end(&bytes) {
            header_end = index;
            break;
        }
    }

    let headers_text = String::from_utf8_lossy(&bytes[..header_end]).to_string();
    let mut lines = headers_text.split("\r\n");
    let request_line = lines.next()?;
    let mut request_parts = request_line.split_whitespace();
    let method = request_parts.next()?.to_string();
    let path = request_parts.next()?.to_string();
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.to_ascii_lowercase(), value.trim().to_string()))
        .collect::<HashMap<_, _>>();
    let content_length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let body_start = header_end + 4;
    while bytes.len().saturating_sub(body_start) < content_length {
        let read = stream.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..read]);
    }
    let body = String::from_utf8_lossy(
        &bytes[body_start..body_start + content_length.min(bytes.len() - body_start)],
    )
    .to_string();

    Some(CapturedRequest {
        method,
        path,
        headers,
        body,
    })
}

fn find_header_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"\r\n\r\n")
}

fn collection_requests(collection: Collection) -> Vec<SavedRequest> {
    collection
        .requests
        .into_iter()
        .filter_map(|item| match item {
            CollectionItem::Request(request) => Some(request),
            CollectionItem::Folder(_) => None,
        })
        .collect()
}

fn import_pack(format: ImportFormat, base_url: &str) -> Vec<SavedRequest> {
    let collection = match format {
        ImportFormat::Postman => {
            importers::parse_from_str(format, &pack_for_base_url("postman.json", base_url)).unwrap()
        }
        ImportFormat::Insomnia => {
            importers::parse_from_str(format, &pack_for_base_url("insomnia.json", base_url))
                .unwrap()
        }
        ImportFormat::OpenApi => {
            importers::parse_from_str(format, &pack_for_base_url("openapi.yaml", base_url)).unwrap()
        }
        ImportFormat::Yaak => {
            importers::parse_from_str(format, &pack_for_base_url("yaak.json", base_url)).unwrap()
        }
        ImportFormat::Bruno => {
            let temp_dir =
                std::env::temp_dir().join(format!("raquet-bruno-pack-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&temp_dir).unwrap();
            for entry in std::fs::read_dir(pack_path("bruno")).unwrap() {
                let path = entry.unwrap().path();
                let content = std::fs::read_to_string(&path)
                    .unwrap()
                    .replace("http://127.0.0.1:8765", base_url)
                    .replace("__BASE_URL__", base_url);
                std::fs::write(temp_dir.join(path.file_name().unwrap()), content).unwrap();
            }
            let collection = importers::import_from_file(format, &temp_dir).unwrap();
            std::fs::remove_dir_all(temp_dir).ok();
            collection
        }
    };
    collection_requests(collection)
}

async fn execute_request(app: &mut App, saved: SavedRequest) {
    app.load_saved_request(&saved)
        .expect("UI load should preserve the imported request");
    RequestHandler::send_request_async(app);
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while app.is_loading {
            app.check_pending_responses();
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("request should complete without blocking the UI");
    assert!(app.response_metadata.is_some(), "request should succeed");
}

#[tokio::test]
async fn openapi_and_swagger_send_the_declared_scalar_values_after_reload() {
    use serde_json::json;
    let (base, calls) = start_server(3);
    let spec = json!({"openapi":"3.1.1","info":{"title":"Library","version":"1"},
        "servers":[{"url":base}],"security":[{"access":[]}],
        "components":{"parameters":{"Page":{"in":"query","name":"page","schema":{"type":"integer","default":1}}},
                      "securitySchemes":{"access":{"type":"apiKey","in":"query","name":"library-key"}}},
        "paths":{"/books/{shelf}":{"parameters":[{"$ref":"#/components/parameters/Page"},
            {"name":"shelf","in":"path","required":true,"schema":{"type":"string"}}],
          "get":{"parameters":[{"in":"query","name":"page","example":2},{"in":"query","name":"q","example":"tea & café"}]},
          "post":{"security":[],"requestBody":{"content":{"application/json":{"schema":{"type":"string","default":"in stock"}}}}}}}});
    let swagger = json!({"swagger":"2.0","info":{"title":"Legacy library","version":"1"},
        "host":base.trim_start_matches("http://"),"schemes":["http"],"basePath":"/v1",
        "securityDefinitions":{"login":{"type":"basic"}},"security":[{"login":[]}],"consumes":["application/json"],
        "definitions":{"Title":{"type":"string","example":"paperback"}},
        "paths":{"/books/{id}":{"post":{"parameters":[{"in":"path","name":"id","type":"string","required":true,"default":"first edition"},
        {"in":"body","name":"book","schema":{"$ref":"#/definitions/Title"}}]}}}});
    let mut app = App::in_memory();
    app.config
        .app
        .default_headers
        .insert("Authorization".into(), "not-for-this-collection".into());
    app.environment_manager
        .import_environment(
            "Library",
            HashMap::from([
                ("access".into(), "a+b".into()),
                ("shelf".into(), "A/B".into()),
                ("login".into(), "dTpw".into()),
            ]),
        )
        .unwrap();
    app.environment_manager
        .set_active_environment_by_name("Library")
        .unwrap();
    for spec in [spec, swagger] {
        let collection =
            importers::parse_from_str(ImportFormat::OpenApi, &spec.to_string()).unwrap();
        let persisted = serde_json::to_vec(&collection).unwrap();
        for saved in collection_requests(serde_json::from_slice(&persisted).unwrap()) {
            execute_request(&mut app, saved).await;
        }
    }
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 3);
    assert_eq!(
        calls[0].path,
        "/books/A%2FB?page=2&q=tea%20%26%20caf%C3%A9&library-key=a%2Bb"
    );
    assert_eq!(calls[1].path, "/books/A%2FB?page=1");
    assert_eq!(calls[1].body, r#""in stock""#);
    assert!(
        !calls[0].headers.contains_key("authorization")
            && !calls[1].headers.contains_key("authorization")
    );
    assert_eq!(calls[2].path, "/v1/books/first%20edition");
    assert_eq!(calls[2].headers["authorization"], "Basic dTpw");
    assert_eq!(calls[2].body, r#""paperback""#);
}

#[tokio::test]
async fn imported_testbed_packs_execute_against_local_server() {
    let formats = [
        ImportFormat::Postman,
        ImportFormat::Insomnia,
        ImportFormat::OpenApi,
        ImportFormat::Bruno,
        ImportFormat::Yaak,
    ];
    let (base_url, captured) = start_server(formats.len() * 6);
    let mut app = App::in_memory();
    app.environment_manager
        .import_environment(
            "Testbed",
            HashMap::from([("bearerAuth".to_string(), "testbed-token".to_string())]),
        )
        .unwrap();
    app.environment_manager
        .set_active_environment_by_name("Testbed")
        .unwrap();

    for format in formats {
        let requests = import_pack(format, &base_url);
        assert_eq!(requests.len(), 6, "{format} should import six requests");
        for request in requests {
            execute_request(&mut app, request).await;
        }
    }

    let captured = captured.lock().unwrap();
    assert_eq!(captured.len(), 30);
    for (format, captured) in formats.into_iter().zip(captured.as_chunks::<6>().0) {
        assert_eq!(
            captured
                .iter()
                .filter(|request| request.method == "GET" && request.path == "/health")
                .count(),
            1
        );
        assert!(
            captured.iter().any(|request| {
                request.path == "/users?page=1"
                    && request
                        .headers
                        .get("authorization")
                        .is_some_and(|value| value == "Bearer testbed-token")
                    && (format == ImportFormat::OpenApi || request.headers.contains_key("cookie"))
            }),
            "{format}: query/auth/cookie must match the source pack"
        );
        assert!(captured.iter().any(|request| {
            request.method == "POST"
                && request.path == "/users"
                && request.body.contains("\"name\"")
                && request
                    .headers
                    .get("content-type")
                    .is_some_and(|value| value.starts_with("application/json"))
        }));
        assert!(captured.iter().any(|request| {
            request.path == "/login"
                && request.body.contains("username=ada%40example.com")
                && request
                    .headers
                    .get("content-type")
                    .is_some_and(|value| value.starts_with("application/x-www-form-urlencoded"))
        }));
        assert!(captured.iter().any(|request| {
            request.path == "/upload"
                && request.body.contains("Content-Disposition: form-data")
                && request
                    .headers
                    .get("content-type")
                    .is_some_and(|value| value.starts_with("multipart/form-data"))
        }));
        assert!(captured.iter().any(|request| {
            request.path == "/graphql"
                && request.body.contains("query")
                && request
                    .headers
                    .get("content-type")
                    .is_some_and(|value| value.starts_with("application/json"))
        }));
    }
}

#[tokio::test]
async fn yaak_request_level_body_types_survive_save_reload_and_send() {
    // Yaak's exported HttpRequest carries bodyType beside body, not inside it.
    let (base_url, captured) = start_server(3);
    let source = serde_json::json!({"resources": {
        "workspaces": [{"id":"wk_test", "name":"Body types"}],
        "folders": [
            {"id":"fl_outer", "name":"Outer", "folderId":null},
            {"id":"fl_inner", "name":"Inner", "folderId":"fl_outer"}
        ],
        "httpRequests": [
            {"workspaceId":"wk_test", "folderId":"fl_inner", "name":"JSON",
             "method":"POST", "url":format!("{base_url}/json"),
             "headers":[{"name":"Content-Type", "value":"application/json", "enabled":true}],
             "bodyType":"application/json", "body":{"text":"{\"name\":\"Ada\"}"}},
            {"workspaceId":"wk_test", "name":"Form", "method":"POST",
             "url":format!("{base_url}/form"), "bodyType":"application/x-www-form-urlencoded",
             "headers":[{"name":"Content-Type", "value":"application/x-www-form-urlencoded"}],
             "body":{"form":[{"name":"email", "value":"ada@example.invalid", "enabled":true}]}},
            {"workspaceId":"wk_test", "name":"Multipart", "method":"POST",
             "url":format!("{base_url}/multipart"), "bodyType":"multipart/form-data",
             "headers":[{"name":"Content-Type", "value":"multipart/form-data"}],
             "body":{"form":[{"name":"description", "value":"café", "enabled":true},
                              {"name":"disabled", "value":"must-not-send", "enabled":false}]}}
        ]
    }});
    let collection = importers::parse_from_str(ImportFormat::Yaak, &source.to_string()).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut app = App::load_from(directory.path()).unwrap();
    app.collection_manager.save_collection(&collection).unwrap();
    let mut app = App::load_from(directory.path()).unwrap();
    let collection = app
        .collection_manager
        .get_collection("Body types")
        .unwrap()
        .clone();
    let requests = collection_requests(collection);
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[0].name, "Outer/Inner/JSON");
    for saved in requests {
        execute_request(&mut app, saved).await;
    }
    let captured = captured.lock().unwrap();
    assert_eq!(captured.len(), 3);
    assert_eq!(captured[0].headers["content-type"], "application/json");
    assert_eq!(captured[0].body, "{\"name\":\"Ada\"}");
    assert_eq!(
        captured[1].headers["content-type"],
        "application/x-www-form-urlencoded"
    );
    assert_eq!(captured[1].body, "email=ada%40example.invalid");
    assert!(captured[2].headers["content-type"].starts_with("multipart/form-data; boundary="));
    assert!(captured[2]
        .body
        .contains("name=\"description\"\r\n\r\ncafé"));
    assert!(!captured[2].body.contains("must-not-send"));
}
