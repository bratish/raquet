use raquet::data::importers::{self, ImportFormat};
use raquet::models::{Collection, CollectionItem, RequestBodyKind, SavedRequest};
use std::path::PathBuf;

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("importers")
        .join(name)
}

fn postman_fixture() -> &'static str {
    include_str!("fixtures/importers/postman_collection.json")
}

fn insomnia_fixture() -> &'static str {
    include_str!("fixtures/importers/insomnia_collection.json")
}

fn openapi_fixture() -> &'static str {
    include_str!("fixtures/importers/openapi_collection.json")
}

fn openapi_yaml_fixture() -> &'static str {
    include_str!("fixtures/importers/openapi_collection.yaml")
}

fn yaak_fixture() -> &'static str {
    include_str!("fixtures/importers/yaak_collection.json")
}

#[test]
fn yaak_disabled_body_does_not_send_stale_editor_state() {
    let source = serde_json::json!({"resources":{"httpRequests":[
        {"name":"off","url":"https://example.invalid","method":"POST","bodyType":null,
         "body":{"text":"old text","form":[{"name":"unused","value":"old"}]}},
        {"name":"legacy","url":"https://example.invalid","method":"POST","body":{"text":"legacy text"}},
        {"name":"raw","url":"https://example.invalid","method":"POST","bodyType":"text/plain",
         "body":{"text":"selected","form":[{"name":"inactive","value":"old"}]}}
    ]}});
    let collection = importers::parse_from_str(ImportFormat::Yaak, &source.to_string()).unwrap();
    let off = &request_at(&collection, 0).request;
    assert!(off.body.is_none() && off.body_kind.is_none() && off.headers.is_empty());
    assert_eq!(
        request_at(&collection, 1).request.body.as_deref(),
        Some("legacy text")
    );
    assert_eq!(
        request_at(&collection, 2).request.body.as_deref(),
        Some("selected")
    );
}

fn request_at(collection: &Collection, index: usize) -> &SavedRequest {
    match &collection.requests[index] {
        CollectionItem::Request(request) => request,
        CollectionItem::Folder(_) => panic!("expected flattened request at index {}", index),
    }
}

#[test]
fn yaak_scopes_and_folder_ranks_survive_json_round_trip() {
    use serde_json::json;
    let mut src = json!({"resources":{"workspaces":[{"id":"w"}],
        "environments":[
            {"id":"child","parentModel":"environment","parentId":"base","name":"Stage","variables":[
                {"name":"marker","value":"child"}, {"name":"base_only","value":"off","enabled":false}]},
            {"id":"base","parentModel":"workspace","name":"Base","variables":{"marker":"base","base_only":"kept"}}],
        "folders":[{"id":"z","folderId":"o","name":"Z"},{"id":"o","name":"Outer"},
                   {"id":"a","folderId":"o","name":"A"},{"id":"g","folderId":"a","name":"Deep"}]}});
    let items: Vec<_> = ["o","a","z","g","a"].iter().enumerate().map(|(i,id)|json!({
        "workspaceId":"w","folderId":id,"sortPriority":i,"name":i.to_string(),"method":"POST",
        "url":"https://example.invalid/${[ marker ]}","headers":[{"name":"X-Test","value":"${[ base_only ]}"}],
        "bodyType":"text/plain","body":{"text":"value=${[ marker ]}"}})).collect();
    src["resources"]["httpRequests"] = json!(items);
    let bundle = importers::parse_bundle_from_str(ImportFormat::Yaak, &src.to_string()).unwrap();
    let stage = &bundle.environments[0];
    assert_eq!(
        (
            &stage.name,
            stage.variables["base_only"].as_str(),
            stage.variables["marker"].as_str()
        ),
        (&"Stage".to_owned(), "kept", "child")
    );
    assert_eq!(bundle.environments[1].variables["marker"], "base");
    let collection: Collection =
        serde_json::from_value(serde_json::to_value(bundle.collection).unwrap()).unwrap();
    let mut requests: Vec<_> = (0..5).map(|i| request_at(&collection, i)).collect();
    assert_eq!(requests[0].name, "Outer/0"); // workspace/export order is untouched
    assert!(requests[0].request.require_resolved_variables);
    assert_eq!(
        requests[0].request.body.as_deref(),
        Some("value={{marker}}")
    );
    assert_eq!(requests[0].request.headers["X-Test"], "{{base_only}}");
    requests.sort_by_key(|r| r.request.folder_run_rank.unwrap());
    assert_eq!(
        requests.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        [
            "Outer/Z/2",
            "Outer/A/Deep/3",
            "Outer/A/1",
            "Outer/A/4",
            "Outer/0"
        ]
    );
}

fn request_named<'a>(collection: &'a Collection, name: &str) -> &'a SavedRequest {
    collection
        .requests
        .iter()
        .find_map(|item| match item {
            CollectionItem::Request(request) if request.name == name => Some(request),
            _ => None,
        })
        .unwrap_or_else(|| panic!("expected request named {}", name))
}

fn assert_postman_fixture(collection: Collection) {
    assert_eq!(collection.info.name, "Raquet Fixture API");
    assert_eq!(
        collection.info.description,
        "Fixture collection used to verify Postman import behavior."
    );
    assert_eq!(collection.requests.len(), 5);

    let list_users = request_at(&collection, 0);
    assert_eq!(list_users.name, "Users/List Users");
    assert_eq!(list_users.request.method, "GET");
    assert_eq!(list_users.request.url, "https://fixture.raquet.local/users");
    assert_eq!(
        list_users.request.headers.get("Accept"),
        Some(&"application/json".to_string())
    );
    assert!(list_users.request.headers.contains_key("X-Disabled"));
    assert!(list_users
        .request
        .disabled_headers
        .contains(&"X-Disabled".to_string()));
    assert_eq!(
        list_users.request.headers.get("Authorization"),
        Some(&"Bearer fixture-token".to_string())
    );
    assert_eq!(
        list_users.request.headers.get("Cookie"),
        Some(&"session=fixture-session".to_string())
    );
    assert_eq!(list_users.request.body, None);

    let create_user = request_at(&collection, 1);
    assert_eq!(create_user.name, "Users/Create User");
    assert_eq!(create_user.request.method, "POST");
    assert_eq!(
        create_user.request.url,
        "https://fixture.raquet.local/users"
    );
    assert_eq!(
        create_user.request.headers.get("Content-Type"),
        Some(&"application/json".to_string())
    );
    assert_eq!(
        create_user.request.headers.get("Authorization"),
        Some(&"Bearer fixture-token".to_string())
    );
    assert_eq!(
        create_user.request.body,
        Some("{\"name\":\"Ada\",\"source\":\"https://fixture.raquet.local\"}".to_string())
    );

    let health = request_at(&collection, 2);
    assert_eq!(health.name, "Health");
    assert_eq!(health.request.method, "GET");
    assert_eq!(health.request.url, "https://fixture.raquet.local/health");
    assert_eq!(
        health.request.headers.get("Authorization"),
        Some(&"Bearer fixture-token".to_string())
    );

    let api_key_search = request_at(&collection, 3);
    assert_eq!(api_key_search.name, "API Key Search");
    assert_eq!(api_key_search.request.method, "GET");
    assert_eq!(
        api_key_search.request.url,
        "https://fixture.raquet.local/search?api_key=fixture-token"
    );
    assert!(!api_key_search.request.headers.contains_key("Authorization"));

    let form_login = request_at(&collection, 4);
    assert_eq!(form_login.name, "Form Login");
    assert_eq!(form_login.request.method, "POST");
    assert_eq!(
        form_login.request.url,
        "https://fixture.raquet.local/login?next=%2Fdashboard"
    );
    assert_eq!(
        form_login.request.headers.get("Content-Type"),
        Some(&"application/x-www-form-urlencoded".to_string())
    );
    assert_eq!(
        form_login.request.headers.get("Cookie"),
        Some(&"csrf=csrf-token".to_string())
    );
    assert_eq!(
        form_login.request.body,
        Some("username=ada%40example.com&password=secret+value".to_string())
    );
    assert!(matches!(
        form_login.request.body_kind,
        Some(RequestBodyKind::FormUrlEncoded { .. })
    ));
}

fn assert_insomnia_fixture(collection: Collection) {
    assert_eq!(collection.info.name, "Raquet Insomnia Fixture");
    assert_eq!(collection.info.description, "Imported from Insomnia");
    assert_eq!(collection.requests.len(), 4);

    let list_users = request_at(&collection, 0);
    assert_eq!(list_users.name, "Users/List Users");
    assert_eq!(list_users.request.method, "GET");
    assert_eq!(
        list_users.request.url,
        "https://insomnia.fixture.raquet.local/users?page=1"
    );
    assert_eq!(
        list_users.request.headers.get("Accept"),
        Some(&"application/json".to_string())
    );
    assert!(list_users.request.headers.contains_key("X-Disabled"));
    assert!(list_users
        .request
        .disabled_headers
        .contains(&"X-Disabled".to_string()));
    assert_eq!(
        list_users.request.headers.get("Authorization"),
        Some(&"Bearer insomnia-token".to_string())
    );
    assert_eq!(
        list_users.request.headers.get("Cookie"),
        Some(&"session=insomnia-token".to_string())
    );
    assert_eq!(list_users.request.body, None);

    let create_user = request_at(&collection, 1);
    assert_eq!(create_user.name, "Users/Create User");
    assert_eq!(create_user.request.method, "POST");
    assert_eq!(
        create_user.request.url,
        "https://insomnia.fixture.raquet.local/users"
    );
    assert_eq!(
        create_user.request.headers.get("Content-Type"),
        Some(&"application/json".to_string())
    );
    assert_eq!(
        create_user.request.headers.get("Authorization"),
        Some(&"Bearer insomnia-token".to_string())
    );
    assert_eq!(
        create_user.request.body,
        Some("{\"name\":\"Ada\",\"source\":\"https://insomnia.fixture.raquet.local\"}".to_string())
    );

    let health = request_at(&collection, 2);
    assert_eq!(health.name, "Health");
    assert_eq!(health.request.method, "GET");
    assert_eq!(
        health.request.url,
        "https://insomnia.fixture.raquet.local/health?api_key=insomnia-token"
    );

    let form_login = request_named(&collection, "Form Login");
    assert_eq!(form_login.request.method, "POST");
    assert_eq!(
        form_login.request.url,
        "https://insomnia.fixture.raquet.local/login"
    );
    assert_eq!(
        form_login.request.headers.get("Content-Type"),
        Some(&"application/x-www-form-urlencoded".to_string())
    );
    assert_eq!(
        form_login.request.body,
        Some("username=ada%40example.com&password=secret+value".to_string())
    );
}

fn assert_openapi_fixture(collection: Collection) {
    assert_eq!(collection.info.name, "Raquet OpenAPI Fixture");
    assert_eq!(
        collection.info.description,
        "Fixture document used to verify OpenAPI import behavior."
    );
    assert_eq!(collection.requests.len(), 6);

    let health = request_at(&collection, 0);
    assert_eq!(health.name, "Health/checkHealth");
    assert_eq!(health.request.method, "GET");
    assert_eq!(
        health.request.url,
        "https://openapi.fixture.raquet.local/api/health"
    );
    assert_eq!(
        health.request.headers.get("Authorization"),
        Some(&"Bearer {{bearerAuth}}".to_string())
    );

    let list_users = request_at(&collection, 1);
    assert_eq!(list_users.name, "Users/listUsers");
    assert_eq!(list_users.request.method, "GET");
    assert_eq!(
        list_users.request.url,
        "https://openapi.fixture.raquet.local/api/users?limit=50&search={{search}}"
    );
    assert!(!list_users.request.headers.contains_key("Accept"));
    assert_eq!(
        list_users.request.headers.get("Authorization"),
        Some(&"Bearer {{bearerAuth}}".to_string())
    );

    let create_user = request_at(&collection, 2);
    assert_eq!(create_user.name, "Users/Create User");
    assert_eq!(create_user.request.method, "POST");
    assert_eq!(
        create_user.request.url,
        "https://openapi.fixture.raquet.local/api/users"
    );
    assert_eq!(
        create_user.request.headers.get("Authorization"),
        Some(&"Bearer {{bearerAuth}}".to_string())
    );
    assert_eq!(
        create_user.request.body,
        Some("{\"name\":\"Ada\",\"role\":\"admin\"}".to_string())
    );

    let delete_user = request_at(&collection, 3);
    assert_eq!(delete_user.name, "Users/deleteUser");
    assert_eq!(delete_user.request.method, "DELETE");
    assert_eq!(
        delete_user.request.url,
        "https://openapi.fixture.raquet.local/api/users/{{id}}?api_key={{apiKeyQuery}}"
    );
    assert!(!delete_user.request.headers.contains_key("Authorization"));

    let login = request_named(&collection, "Auth/Login");
    assert_eq!(login.request.method, "POST");
    assert_eq!(
        login.request.url,
        "https://openapi.fixture.raquet.local/api/z-auth/login"
    );
    assert_eq!(
        login.request.headers.get("Content-Type"),
        Some(&"application/x-www-form-urlencoded".to_string())
    );
    assert_eq!(
        login.request.body,
        Some("password=secret+value&username=ada%40example.com".to_string())
    );
    assert!(!login.request.headers.contains_key("Authorization"));

    let upload = request_named(&collection, "Uploads/Upload Avatar");
    assert_eq!(upload.request.method, "POST");
    assert_eq!(
        upload.request.headers.get("Content-Type"),
        Some(&"multipart/form-data; boundary=RAQUET_BOUNDARY".to_string())
    );
    assert_eq!(
        upload.request.body,
        Some(
            "--RAQUET_BOUNDARY\r\nContent-Disposition: form-data; name=\"description\"\r\n\r\nProfile photo\r\n--RAQUET_BOUNDARY\r\nContent-Disposition: form-data; name=\"file\"\r\n\r\navatar.png\r\n--RAQUET_BOUNDARY--\r\n".to_string()
        )
    );
    assert!(matches!(
        upload.request.body_kind,
        Some(RequestBodyKind::Multipart { .. })
    ));
}

fn assert_openapi_yaml_fixture(collection: Collection) {
    assert_eq!(collection.info.name, "Raquet OpenAPI YAML Fixture");
    assert_eq!(
        collection.info.description,
        "Fixture YAML document used to verify OpenAPI import behavior."
    );
    assert_eq!(collection.requests.len(), 4);

    let list_users = request_at(&collection, 0);
    assert_eq!(list_users.name, "Users/listUsers");
    assert_eq!(list_users.request.method, "GET");
    assert_eq!(
        list_users.request.url,
        "https://openapi-yaml.fixture.raquet.local/api/users?limit=25&search={{search}}"
    );
    assert!(!list_users.request.headers.contains_key("Accept"));
    assert_eq!(
        list_users.request.headers.get("Authorization"),
        Some(&"Bearer {{bearerAuth}}".to_string())
    );

    let create_user = request_at(&collection, 1);
    assert_eq!(create_user.name, "Users/Create User");
    assert_eq!(create_user.request.method, "POST");
    assert_eq!(
        create_user.request.url,
        "https://openapi-yaml.fixture.raquet.local/api/users?dryRun=true"
    );
    assert_eq!(
        create_user.request.headers.get("Authorization"),
        Some(&"Bearer {{bearerAuth}}".to_string())
    );
    assert_eq!(
        create_user.request.body,
        Some("{\"name\":\"Ada\",\"role\":\"admin\"}".to_string())
    );

    let delete_user = request_at(&collection, 2);
    assert_eq!(delete_user.name, "Users/deleteUser");
    assert_eq!(delete_user.request.method, "DELETE");
    assert_eq!(
        delete_user.request.url,
        "https://openapi-yaml.fixture.raquet.local/api/users/{{id}}"
    );

    let login = request_named(&collection, "Auth/Login");
    assert_eq!(login.request.method, "POST");
    assert_eq!(
        login.request.url,
        "https://openapi-yaml.fixture.raquet.local/api/z-auth/login"
    );
    assert_eq!(
        login.request.headers.get("Content-Type"),
        Some(&"application/x-www-form-urlencoded".to_string())
    );
    assert_eq!(
        login.request.body,
        Some("password=secret+value&username=ada%40example.com".to_string())
    );
    assert!(!login.request.headers.contains_key("Authorization"));
}

fn assert_bruno_fixture(collection: Collection) {
    assert_eq!(collection.info.name, "bruno_collection");
    assert_eq!(collection.info.description, "Imported from Bruno");
    assert_eq!(collection.requests.len(), 4);

    let form_login = request_named(&collection, "Auth/Form Login");
    assert_eq!(form_login.request.method, "POST");
    assert_eq!(
        form_login.request.url,
        "https://bruno.fixture.raquet.local/login?next=%2Fdashboard"
    );
    assert_eq!(
        form_login.request.headers.get("Content-Type"),
        Some(&"application/x-www-form-urlencoded".to_string())
    );
    assert_eq!(
        form_login.request.headers.get("Cookie"),
        Some(&"csrf=csrf-token".to_string())
    );
    assert_eq!(
        form_login.request.body,
        Some("password=secret+value&username=ada%40example.com".to_string())
    );

    let health = request_named(&collection, "Health/Check Health");
    assert_eq!(health.request.method, "GET");
    assert_eq!(
        health.request.url,
        "https://bruno.fixture.raquet.local/health"
    );

    let list_users = request_named(&collection, "Users/List Users");
    assert_eq!(list_users.request.method, "GET");
    assert_eq!(
        list_users.request.url,
        "https://bruno.fixture.raquet.local/users?page=1"
    );
    assert_eq!(
        list_users.request.headers.get("Accept"),
        Some(&"application/json".to_string())
    );
    assert_eq!(
        list_users.request.headers.get("Authorization"),
        Some(&"Bearer bruno-list-token".to_string())
    );
    assert_eq!(
        list_users.request.headers.get("Cookie"),
        Some(&"session=bruno-session".to_string())
    );

    let create_user = request_named(&collection, "Users/Create User");
    assert_eq!(create_user.request.method, "POST");
    assert_eq!(
        create_user.request.url,
        "https://bruno.fixture.raquet.local/users"
    );
    assert_eq!(
        create_user.request.headers.get("Content-Type"),
        Some(&"application/json".to_string())
    );
    assert_eq!(
        create_user.request.headers.get("Authorization"),
        Some(&"Bearer bruno-token".to_string())
    );
    assert!(create_user.request.headers.contains_key("X-Disabled"));
    assert!(create_user
        .request
        .disabled_headers
        .contains(&"X-Disabled".to_string()));
    assert_eq!(
        create_user.request.body,
        Some("{\n    \"name\": \"Ada\",\n    \"role\": \"admin\"\n  }".to_string())
    );
}

fn assert_yaak_fixture(collection: Collection) {
    assert_eq!(collection.info.name, "Raquet Yaak Fixture");
    assert_eq!(
        collection.info.description,
        "Fixture export used to verify Yaak import behavior."
    );
    assert_eq!(collection.requests.len(), 4);

    let list_users = request_named(&collection, "Users/List Users");
    assert_eq!(list_users.request.method, "GET");
    assert_eq!(
        list_users.request.url,
        "https://yaak.fixture.raquet.local/users?page=1"
    );
    assert_eq!(
        list_users.request.headers.get("Accept"),
        Some(&"application/json".to_string())
    );
    assert_eq!(
        list_users.request.headers.get("Authorization"),
        Some(&"Bearer yaak-list-token".to_string())
    );
    assert_eq!(
        list_users.request.headers.get("Cookie"),
        Some(&"session=yaak-session".to_string())
    );
    assert!(list_users.request.headers.contains_key("X-Disabled"));
    assert!(list_users
        .request
        .disabled_headers
        .contains(&"X-Disabled".to_string()));

    let create_user = request_named(&collection, "Users/Create User");
    assert_eq!(create_user.request.method, "POST");
    assert_eq!(
        create_user.request.url,
        "https://yaak.fixture.raquet.local/users"
    );
    assert_eq!(
        create_user.request.headers.get("Content-Type"),
        Some(&"application/json".to_string())
    );
    assert_eq!(
        create_user.request.headers.get("Authorization"),
        Some(&"Bearer yaak-token".to_string())
    );
    assert_eq!(
        create_user.request.body,
        Some("{\"name\":\"Ada\",\"role\":\"admin\"}".to_string())
    );

    let health = request_named(&collection, "Health");
    assert_eq!(health.request.method, "GET");
    assert_eq!(
        health.request.url,
        "https://yaak.fixture.raquet.local/health?api_key=yaak-query-token"
    );

    let form_login = request_named(&collection, "Form Login");
    assert_eq!(form_login.request.method, "POST");
    assert_eq!(
        form_login.request.url,
        "https://yaak.fixture.raquet.local/login"
    );
    assert_eq!(
        form_login.request.headers.get("Content-Type"),
        Some(&"application/x-www-form-urlencoded".to_string())
    );
    assert_eq!(
        form_login.request.body,
        Some("username=ada%40example.com&password=secret+value".to_string())
    );
}

#[test]
fn imports_postman_fixture_from_string() {
    let collection = importers::parse_from_str(ImportFormat::Postman, postman_fixture())
        .expect("postman fixture should parse from string");

    assert_postman_fixture(collection);
}

#[test]
fn imports_insomnia_fixture_from_string() {
    let collection = importers::parse_from_str(ImportFormat::Insomnia, insomnia_fixture())
        .expect("insomnia fixture should parse from string");

    assert_insomnia_fixture(collection);
}

#[test]
fn imports_insomnia_fixture_from_file() {
    let collection = importers::import_from_file(
        ImportFormat::Insomnia,
        &fixture_path("insomnia_collection.json"),
    )
    .expect("insomnia fixture should parse from file");

    assert_insomnia_fixture(collection);
}

#[test]
fn imports_openapi_fixture_from_string() {
    let collection = importers::parse_from_str(ImportFormat::OpenApi, openapi_fixture())
        .expect("openapi fixture should parse from string");

    assert_openapi_fixture(collection);
}

#[test]
fn imports_openapi_fixture_from_file() {
    let collection = importers::import_from_file(
        ImportFormat::OpenApi,
        &fixture_path("openapi_collection.json"),
    )
    .expect("openapi fixture should parse from file");

    assert_openapi_fixture(collection);
}

#[test]
fn openapi_import_preserves_path_and_method_order() {
    let collection = importers::parse_from_str(
        ImportFormat::OpenApi,
        r#"{
            "openapi":"3.0.3", "info":{"title":"Ordering","version":"1"},
            "servers":[{"url":"https://example.invalid"}],
            "paths":{
                "/z-last":{"get":{}},
                "/a-first":{
                    "options":{},"head":{},"patch":{},
                    "delete":{},"put":{},"post":{},"get":{}
                }
            }
        }"#,
    )
    .unwrap();
    assert_eq!(collection.requests.len(), 8);
    for (index, method) in ["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS"]
        .iter()
        .enumerate()
    {
        let request = &request_at(&collection, index).request;
        assert_eq!(request.method, *method);
        assert_eq!(request.url, "https://example.invalid/a-first");
    }
    assert_eq!(
        request_at(&collection, 7).request.url,
        "https://example.invalid/z-last"
    );
}

fn import_openapi_path(path: &str, item: serde_json::Value) -> anyhow::Result<Collection> {
    let doc = serde_json::json!({
        "openapi": "3.0.3",
        "info": {"title": "Catalog", "version": "1"},
        "servers": [{"url": "https://example.invalid"}],
        "paths": {(path): item}
    });
    importers::parse_from_str(ImportFormat::OpenApi, &doc.to_string())
}

#[test]
fn openapi_query_override_keeps_same_named_path_and_header_parameters() {
    let collection = import_openapi_path("/items/{id}", serde_json::json!({
        "parameters": [
            {"in": "path", "name": "id", "required": true, "schema": {"type": "string"}, "example": "shelf/A"},
            {"in": "query", "name": "id", "schema": {"type": "string"}, "example": "all"},
            {"in": "header", "name": "id", "schema": {"type": "string"}, "example": "catalog"}
        ],
        "get": {"parameters": [
            {"in": "query", "name": "id", "schema": {"type": "string"}, "example": "one"}
        ]}
    })).unwrap();
    let request = &request_at(&collection, 0).request;
    assert_eq!(
        request.url,
        "https://example.invalid/items/shelf%2FA?id=one"
    );
    assert_eq!(request.headers["id"], "catalog");
}

#[test]
fn openapi_explicit_false_zero_and_empty_examples_override_schema_defaults() {
    let collection = import_openapi_path("/items", serde_json::json!({"get": {"parameters": [
        {"in": "query", "name": "archived", "schema": {"type": "boolean", "default": true}, "example": false},
        {"in": "query", "name": "page", "schema": {"type": "integer", "default": 1}, "example": 0},
        {"in": "query", "name": "search", "schema": {"type": "string", "default": "all"}, "example": ""}
    ]}})).unwrap();
    assert_eq!(
        request_at(&collection, 0).request.url,
        "https://example.invalid/items?archived=false&page=0&search="
    );
}

#[test]
fn openapi_rejects_duplicate_header_parameters_with_different_casing() {
    let item = serde_json::json!({"get": {"parameters": [
        {"in": "header", "name": "X-Region", "schema": {"type": "string"}, "example": "east"},
        {"in": "header", "name": "x-region", "schema": {"type": "string"}, "example": "west"}
    ]}});
    let err = import_openapi_path("/items", item).unwrap_err();
    assert!(
        err.to_string().contains("Duplicate OpenAPI parameter"),
        "{err:#}"
    );
}

#[test]
fn imports_openapi_yaml_fixture_from_string() {
    let collection = importers::parse_from_str(ImportFormat::OpenApi, openapi_yaml_fixture())
        .expect("openapi yaml fixture should parse from string");

    assert_openapi_yaml_fixture(collection);
}

#[test]
fn imports_openapi_yaml_fixture_from_file() {
    let collection = importers::import_from_file(
        ImportFormat::OpenApi,
        &fixture_path("openapi_collection.yaml"),
    )
    .expect("openapi yaml fixture should parse from file");

    assert_openapi_yaml_fixture(collection);
}

#[test]
fn imports_bruno_fixture_from_string() {
    let collection = importers::parse_from_str(
        ImportFormat::Bruno,
        include_str!("fixtures/importers/bruno_collection/Users/create-user.bru"),
    )
    .expect("bruno fixture should parse from string");

    assert_eq!(collection.info.name, "Bruno Import");
    assert_eq!(collection.requests.len(), 1);

    let create_user = request_named(&collection, "Create User");
    assert_eq!(create_user.request.method, "POST");
    assert_eq!(
        create_user.request.headers.get("Authorization"),
        Some(&"Bearer bruno-token".to_string())
    );
}

#[test]
fn imports_bruno_fixture_from_directory() {
    let collection =
        importers::import_from_file(ImportFormat::Bruno, &fixture_path("bruno_collection"))
            .expect("bruno fixture should parse from directory");

    assert_bruno_fixture(collection);
}

#[test]
fn imports_yaak_fixture_from_string() {
    let collection = importers::parse_from_str(ImportFormat::Yaak, yaak_fixture())
        .expect("yaak fixture should parse from string");

    assert_yaak_fixture(collection);
}

#[test]
fn imports_yaak_fixture_from_file() {
    let collection =
        importers::import_from_file(ImportFormat::Yaak, &fixture_path("yaak_collection.json"))
            .expect("yaak fixture should parse from file");

    assert_yaak_fixture(collection);
}

#[test]
fn detects_import_formats_from_fixtures() {
    assert_eq!(
        importers::detect_format(&fixture_path("postman_collection.json")).unwrap(),
        ImportFormat::Postman
    );
    assert_eq!(
        importers::detect_format(&fixture_path("insomnia_collection.json")).unwrap(),
        ImportFormat::Insomnia
    );
    assert_eq!(
        importers::detect_format(&fixture_path("openapi_collection.json")).unwrap(),
        ImportFormat::OpenApi
    );
    assert_eq!(
        importers::detect_format(&fixture_path("openapi_collection.yaml")).unwrap(),
        ImportFormat::OpenApi
    );
    assert_eq!(
        importers::detect_format(&fixture_path("yaak_collection.json")).unwrap(),
        ImportFormat::Yaak
    );
    assert_eq!(
        importers::detect_format(&fixture_path("bruno_collection")).unwrap(),
        ImportFormat::Bruno
    );
}

#[test]
fn imports_auto_detected_postman_fixture() {
    let (format, collection) =
        importers::import_auto_from_file(&fixture_path("postman_collection.json"))
            .expect("postman fixture should auto-import");

    assert_eq!(format, ImportFormat::Postman);
    assert_postman_fixture(collection);
}

#[test]
fn imports_postman_environment_bundle() {
    let bundle = importers::parse_bundle_from_str(ImportFormat::Postman, postman_fixture())
        .expect("postman fixture should parse as bundle");

    assert_eq!(bundle.collection.info.name, "Raquet Fixture API");
    assert_eq!(bundle.environments.len(), 1);
    assert_eq!(bundle.cookies.len(), 2);
    assert_eq!(
        bundle.environments[0].name,
        "Raquet Fixture API Environment"
    );
    assert_eq!(
        bundle.environments[0].variables.get("base_url"),
        Some(&"https://fixture.raquet.local".to_string())
    );
    assert_eq!(
        bundle.environments[0].variables.get("token"),
        Some(&"fixture-token".to_string())
    );
    assert!(bundle.cookies.iter().any(|cookie| {
        cookie.url == "https://fixture.raquet.local" && cookie.cookie == "session=fixture-session"
    }));
    assert!(bundle.cookies.iter().any(|cookie| {
        cookie.url == "https://fixture.raquet.local/login?next=%2Fdashboard"
            && cookie.cookie == "csrf=csrf-token"
    }));
}

#[test]
fn imports_insomnia_environment_bundle() {
    let bundle = importers::parse_bundle_from_str(ImportFormat::Insomnia, insomnia_fixture())
        .expect("insomnia fixture should parse as bundle");

    assert_eq!(bundle.collection.info.name, "Raquet Insomnia Fixture");
    assert_eq!(bundle.environments.len(), 1);
    assert_eq!(bundle.environments[0].name, "Base Environment");
    assert_eq!(
        bundle.environments[0].variables.get("base_url"),
        Some(&"https://insomnia.fixture.raquet.local".to_string())
    );
    assert_eq!(
        bundle.environments[0].variables.get("token"),
        Some(&"insomnia-token".to_string())
    );
}

#[test]
fn imports_bruno_environment_bundle() {
    let bundle =
        importers::import_bundle_from_file(ImportFormat::Bruno, &fixture_path("bruno_collection"))
            .expect("bruno fixture should parse as bundle");

    assert_eq!(bundle.collection.info.name, "bruno_collection");
    assert_eq!(bundle.environments.len(), 1);
    assert_eq!(bundle.environments[0].name, "local");
    assert_eq!(
        bundle.environments[0].variables.get("base_url"),
        Some(&"https://bruno.fixture.raquet.local".to_string())
    );
    assert_eq!(
        bundle.environments[0].variables.get("token"),
        Some(&"bruno-token".to_string())
    );
}

#[test]
fn imports_yaak_environment_bundle() {
    let bundle = importers::parse_bundle_from_str(ImportFormat::Yaak, yaak_fixture())
        .expect("yaak fixture should parse as bundle");

    assert_eq!(bundle.collection.info.name, "Raquet Yaak Fixture");
    assert_eq!(bundle.environments.len(), 1);
    assert_eq!(bundle.environments[0].name, "Local");
    assert_eq!(
        bundle.environments[0].variables.get("base_url"),
        Some(&"https://yaak.fixture.raquet.local".to_string())
    );
    assert_eq!(
        bundle.environments[0].variables.get("token"),
        Some(&"yaak-token".to_string())
    );
}

#[test]
fn importer_reports_unsupported_postman_shapes() {
    let json = r#"
{
  "info": { "name": "Unsupported Fixture" },
  "item": [
    {
      "name": "Digest Request",
      "request": {
        "method": "GET",
        "url": "https://example.com",
        "auth": { "type": "digest" },
        "body": { "mode": "file" }
      }
    }
  ]
}
    "#;

    let error = importers::parse_bundle_from_str(ImportFormat::Postman, json)
        .expect_err("unsupported executable semantics must be rejected");
    assert!(format!("{error:#}").contains("body mode 'file' is not supported"));
}

#[test]
fn importer_reports_unsupported_insomnia_auth() {
    let json = r#"
{
  "_type": "export",
  "__export_format": 4,
  "resources": [
    { "_id": "wrk_1", "_type": "workspace", "name": "Warnings" },
    {
      "_id": "req_1",
      "_type": "request",
      "parentId": "wrk_1",
      "name": "OAuth Request",
      "method": "GET",
      "url": "https://example.com",
      "authentication": { "type": "oauth2" }
    }
  ]
}
    "#;

    let error = importers::parse_bundle_from_str(ImportFormat::Insomnia, json)
        .expect_err("unsupported authentication must be rejected");
    assert!(format!("{error:#}").contains("unsupported Insomnia auth type 'oauth2'"));
}

#[test]
fn importer_reports_unsupported_yaak_auth() {
    let json = r#"
{
  "resources": {
    "workspaces": [{ "id": "wrk_1", "model": "workspace", "name": "Warnings" }],
    "httpRequests": [
      {
        "id": "req_1",
        "model": "http_request",
        "workspaceId": "wrk_1",
        "name": "OAuth Request",
        "method": "GET",
        "url": "https://example.com",
        "authentication": { "type": "oauth2" }
      }
    ]
  }
}
    "#;

    let error = importers::parse_bundle_from_str(ImportFormat::Yaak, json)
        .expect_err("unsupported authentication must be rejected");
    assert!(format!("{error:#}").contains("unsupported Yaak auth type 'oauth2'"));
}

#[test]
fn importer_reports_unsupported_bruno_auth() {
    let path = std::env::temp_dir().join(format!("raquet-warning-{}.bru", uuid::Uuid::new_v4()));
    std::fs::write(
        &path,
        r#"
meta {
  name: OAuth Request
}

get {
  url: https://example.com
  auth: oauth2
}
        "#,
    )
    .expect("bruno fixture should write");

    let error = importers::import_bundle_from_file(ImportFormat::Bruno, &path)
        .expect_err("unsupported authentication must be rejected");
    assert!(format!("{error:#}").contains("unsupported Bruno auth type 'oauth2'"));

    std::fs::remove_file(path).ok();
}

#[test]
fn imports_postman_fixture_from_file() {
    let collection = importers::import_from_file(
        ImportFormat::Postman,
        &fixture_path("postman_collection.json"),
    )
    .expect("postman fixture should parse from file");

    assert_postman_fixture(collection);
}
