use raquet::data::importers::{self, ImportFormat};
use serde_json::json;

const OPENAPI_31: &str = r##"
openapi: 3.1.0
info: {title: Alias and local reference}
servers: [{url: https://api.example.test}]
components:
  parameters:
    Page: &page {in: query, name: page, example: 0}
paths:
  /a:
    get: {parameters: [*page], responses: {200: {description: ok}}}
  /b:
    post:
      parameters: [{$ref: '#/components/parameters/Page'}]
      requestBody:
        content:
          application/json:
            example:
              active: false
              count: 0
              label: "001"
              empty: ""
              note: "tea & café"
              leading_zero: 001
              underscores: 1_000
              yes_word: yes
              on_word: on
              upper_bool: TRUE
              hex: 0x2a
              merged: {<<: {flavor: black}, id: 7}
"##;

const SWAGGER: &str = r##"
swagger: '2.0'
info: {title: Legacy, version: '1'}
host: legacy.example.test
schemes: [https]
basePath: /v1
consumes: [application/json]
definitions:
  Title: {type: string, example: paperback}
paths:
  /books/{id}:
    post:
      parameters:
        - {in: path, name: id, type: string, required: true, default: 'a b'}
        - {in: body, name: book, schema: {$ref: '#/definitions/Title'}}
"##;

#[test]
fn imported_bundles_match_the_release_reader() {
    // Golden output captured with the released reader. Normalize only creation
    // time and JSON object key order; keep request order and body bytes intact.
    let mut results = Vec::new();
    for (name, doc) in [
        (
            "openapi-json",
            include_str!("fixtures/importers/openapi_collection.json"),
        ),
        (
            "openapi-yaml",
            include_str!("fixtures/importers/openapi_collection.yaml"),
        ),
        ("testbed", include_str!("testbed/packs/openapi.yaml")),
        ("openapi-3.1", OPENAPI_31),
        ("swagger-2.0", SWAGGER),
    ] {
        assert_eq!(
            importers::detect_format_from_str(doc).unwrap(),
            ImportFormat::OpenApi
        );
        let bundle = importers::parse_bundle_from_str(ImportFormat::OpenApi, doc)
            .unwrap_or_else(|e| panic!("{name}: {e:#}"));
        let mut collection = serde_json::to_value(bundle.collection).unwrap();
        collection["info"]
            .as_object_mut()
            .unwrap()
            .remove("created_at");
        assert!(bundle.environments.is_empty() && bundle.cookies.is_empty());
        let mut out =
            json!({"fixture": name, "collection": collection, "warnings": bundle.warnings});
        out.sort_all_objects();
        results.push(out);
    }
    insta::assert_snapshot!(
        "release_openapi_bundles",
        serde_json::to_string_pretty(&results).unwrap()
    );
}

#[test]
fn invalid_specifications_are_not_imported() {
    for doc in [
        "openapi: 3.0.3\ninfo: [",
        "openapi: 3.0.3\ninfo: {title: Missing}\npaths: {}\n---\nnext: doc",
    ] {
        assert!(importers::parse_bundle_from_str(ImportFormat::OpenApi, doc).is_err());
    }
    let oversized = format!("#{}\n{SWAGGER}", "x".repeat(16 * 1024 * 1024));
    assert!(
        importers::parse_bundle_from_str(ImportFormat::OpenApi, &oversized)
            .unwrap_err()
            .to_string()
            .contains("16 MiB")
    );
    assert!(importers::detect_format_from_str(&oversized)
        .unwrap_err()
        .to_string()
        .contains("16 MiB"));
    assert!(importers::openapi::parse_from_str(&oversized)
        .unwrap_err()
        .to_string()
        .contains("16 MiB"));
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("too-large.yaml");
    std::fs::write(&path, &oversized).unwrap();
    let err = importers::import_auto_bundle_from_file(&path).unwrap_err();
    assert!(format!("{err:#}").contains("16 MiB"));
}

#[test]
fn external_reference_does_not_resolve_an_existing_local_file() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("parameter.yaml");
    std::fs::write(&path, "in: query\nname: page\nexample: 42\n").unwrap();
    let doc = OPENAPI_31.replace("#/components/parameters/Page", path.to_str().unwrap());
    assert!(format!(
        "{:#}",
        importers::parse_bundle_from_str(ImportFormat::OpenApi, &doc).unwrap_err()
    )
    .contains("External OpenAPI references"));
}

#[test]
fn yaml_file_includes_are_rejected_even_for_an_existing_file() {
    let tmp = tempfile::tempdir().unwrap();
    let title = tmp.path().join("title.yaml");
    std::fs::write(&title, "synthetic title").unwrap();
    let doc = tmp.path().join("api.yaml");
    // Everything except the tag is a supported, importable collection.
    std::fs::write(
        &doc,
        format!(
            "openapi: 3.1.0\ninfo:\n  title: !include '{}'\npaths: {{}}\n",
            title.display()
        ),
    )
    .unwrap();
    assert!(importers::detect_format(&doc).is_err());
    assert!(importers::import_auto_bundle_from_file(&doc).is_err());
    assert!(importers::import_bundle_from_file(ImportFormat::OpenApi, &doc).is_err());
    assert!(importers::openapi::import_bundle_from_file(&doc).is_err());
}

#[test]
fn document_at_the_exact_size_limit_is_accepted() {
    let mut at_limit = format!("{SWAGGER}\n#");
    at_limit.extend(std::iter::repeat_n('x', 16 * 1024 * 1024 - at_limit.len()));
    assert_eq!(
        importers::detect_format_from_str(&at_limit).unwrap(),
        ImportFormat::OpenApi
    );
    assert!(importers::parse_bundle_from_str(ImportFormat::OpenApi, &at_limit).is_ok());
}

#[test]
fn duplicate_yaml_keys_are_rejected() {
    let duplicate = "openapi: 3.0.3\ninfo: {title: one, title: two}\npaths: {}";
    assert!(importers::parse_bundle_from_str(ImportFormat::OpenApi, duplicate).is_err());
}
