use super::ImportBundle;
use crate::models::collection::{
    Collection, CollectionInfo, CollectionItem, Request, RequestBodyKind, SavedRequest,
};
use anyhow::{Context, Result};
use jiff::Timestamp;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

const HTTP_METHODS: [&str; 8] = [
    "get", "post", "put", "delete", "patch", "head", "options", "trace",
];

#[derive(Debug, Deserialize)]
struct OpenApiDocument {
    info: OpenApiInfo,
    #[serde(default)]
    servers: Vec<OpenApiServer>,
    #[serde(default)]
    components: Option<OpenApiComponents>,
    #[serde(default)]
    security: Vec<HashMap<String, Vec<String>>>,
    #[serde(default)]
    paths: HashMap<String, HashMap<String, OpenApiOperation>>,
}

#[derive(Debug, Deserialize)]
struct OpenApiInfo {
    title: String,
    #[serde(default)]
    description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenApiServer {
    url: String,
}

#[derive(Debug, Deserialize)]
struct OpenApiOperation {
    #[serde(default, rename = "operationId")]
    operation_id: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    parameters: Vec<OpenApiParameter>,
    #[serde(default, rename = "requestBody")]
    request_body: Option<OpenApiRequestBody>,
    #[serde(default)]
    security: Option<Vec<HashMap<String, Vec<String>>>>,
}

#[derive(Debug, Deserialize)]
struct OpenApiComponents {
    #[serde(default, rename = "securitySchemes")]
    security_schemes: HashMap<String, OpenApiSecurityScheme>,
}

#[derive(Debug, Deserialize)]
struct OpenApiSecurityScheme {
    #[serde(rename = "type")]
    scheme_type: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default, rename = "in")]
    location: Option<String>,
    #[serde(default)]
    scheme: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenApiParameter {
    name: String,
    #[serde(rename = "in")]
    location: String,
    #[serde(default)]
    example: Option<serde_json::Value>,
    #[serde(default)]
    schema: Option<OpenApiSchema>,
    #[serde(default)]
    style: Option<String>,
    #[serde(default, rename = "allowReserved")]
    allow_reserved: bool,
    #[serde(default)]
    content: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct OpenApiSchema {
    #[serde(default, rename = "type")]
    kind: Option<Value>,
    #[serde(default)]
    example: Option<serde_json::Value>,
    #[serde(default)]
    default: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct OpenApiRequestBody {
    #[serde(default)]
    content: HashMap<String, OpenApiMediaType>,
}

#[derive(Debug, Deserialize)]
struct OpenApiMediaType {
    #[serde(default)]
    example: Option<serde_json::Value>,
    #[serde(default)]
    schema: Option<OpenApiSchema>,
    #[serde(default)]
    encoding: Option<Value>,
}

pub fn import_from_file(path: &Path) -> Result<Collection> {
    Ok(import_bundle_from_file(path)?.collection)
}

pub fn import_bundle_from_file(path: &Path) -> Result<ImportBundle> {
    let content = super::read_import_file(path)
        .with_context(|| format!("Failed to read OpenAPI document: {}", path.display()))?;
    parse_bundle_from_str(&content)
}

pub fn parse_from_str(content: &str) -> Result<Collection> {
    Ok(parse_bundle_from_str(content)?.collection)
}

pub fn parse_bundle_from_str(content: &str) -> Result<ImportBundle> {
    let mut warnings = Vec::new();
    let source = parse_document_value(content)?;
    anyhow::ensure!(
        source.get("webhooks").is_none(),
        "Standalone OpenAPI webhooks are not supported"
    );
    let mut value = resolve_local_refs(&source, &source, 0, &mut 100_000, &mut (32 * 1024 * 1024))?;
    normalize_paths(&mut value)?;
    if value.get("swagger").is_some() {
        anyhow::ensure!(
            value["swagger"] == "2.0" && value.get("openapi").is_none(),
            "Expected Swagger 2.0 or one OpenAPI version"
        );
        warnings
            .push("Imported Swagger 2.0 document via OpenAPI compatibility conversion".to_string());
        value = swagger_to_openapi_value(value)?;
    } else {
        let mut version = value["openapi"].as_str().unwrap_or("").split('.');
        anyhow::ensure!(
            matches!((version.next(), version.next(), version.next(), version.next()),
                (Some("3"), Some("0" | "1"), Some(patch), None) if !patch.is_empty() && patch.bytes().all(|c| c.is_ascii_digit())),
            "Supported OpenAPI versions are 3.0.x and 3.1.x, or Swagger 2.0"
        );
    }
    let document: OpenApiDocument =
        serde_json::from_value(value).context("Invalid OpenAPI JSON or YAML document")?;
    validate_security(&document.security, document.components.as_ref())?;
    if document.paths.values().any(|m| !m.is_empty()) {
        let [server] = document.servers.as_slice() else {
            anyhow::bail!(
                "Specify one absolute HTTP(S) server before importing a local OpenAPI file"
            );
        };
        let u = reqwest::Url::parse(&server.url).context("OpenAPI server must be absolute")?;
        anyhow::ensure!(
            matches!(u.scheme(), "http" | "https")
                && u.host().is_some()
                && !server.url.contains(['{', '}'])
                && u.query().is_none()
                && u.fragment().is_none(),
            "Choose a concrete HTTP(S) server without query or fragment"
        );
    }
    for operations in document.paths.values() {
        for operation in operations.values() {
            if let Some(security) = &operation.security {
                validate_security(security, document.components.as_ref())?;
            }
            if let Some(scheme) = operation
                .security
                .as_ref()
                .unwrap_or(&document.security)
                .iter()
                .flat_map(|r| r.keys())
                .next()
                .and_then(|k| document.components.as_ref()?.security_schemes.get(k))
                .filter(|s| s.scheme_type == "apiKey")
            {
                let name = scheme.name.as_deref().unwrap_or("");
                anyhow::ensure!(!operation.parameters.iter().any(|p|
                    match scheme.location.as_deref() {
                        Some("query") => p.location == "query" && p.name == name,
                        Some("header") => p.location == "header" && p.name.eq_ignore_ascii_case(name),
                        Some("cookie") => p.location == "header" && p.name.eq_ignore_ascii_case("cookie"),
                        _ => false,
                    }), "An OpenAPI parameter conflicts with the API key; specify it only in the security scheme");
            }
            for p in &operation.parameters {
                let style = match p.location.as_str() {
                    "path" | "header" => "simple",
                    "query" => "form",
                    _ => anyhow::bail!("Unsupported OpenAPI parameter location"),
                };
                anyhow::ensure!(
                    !p.name.is_empty()
                        && !p.name.contains(['{', '}'])
                        && !p.allow_reserved
                        && p.content.is_none()
                        && p.style.as_deref().unwrap_or(style) == style
                        && !p.schema.as_ref().and_then(|s| s.kind.as_ref()).is_some_and(
                            |v| !matches!(
                                v.as_str(),
                                Some("string" | "boolean" | "number" | "integer")
                            )
                        )
                        && !parameter_example(p).is_some_and(|v| !scalar(v)),
                    "OpenAPI parameters must use scalar values and standard serialization"
                );
            }
            if let Some(b) = &operation.request_body {
                let (ct, media) =
                    preferred_media_type(b).context("OpenAPI request body has no media type")?;
                let example = media.example_value().context(
                    "Provide a concrete example or schema default for the OpenAPI request body",
                )?;
                anyhow::ensure!(
                    media.encoding.is_none(),
                    "Custom OpenAPI body encoding is not supported"
                );
                if matches!(
                    ct.as_str(),
                    "application/x-www-form-urlencoded" | "multipart/form-data"
                ) {
                    anyhow::ensure!(
                        example.as_object().is_some_and(|m| m.values().all(scalar)),
                        "OpenAPI forms need an example with scalar text fields"
                    );
                } else {
                    anyhow::ensure!(
                        ct == "application/json"
                            || ct.ends_with("+json")
                            || (ct.starts_with("text/") && example.is_string()),
                        "Unsupported OpenAPI request media type"
                    );
                }
            }
        }
    }
    Ok(ImportBundle {
        collection: to_collection(document),
        environments: Vec::new(),
        cookies: Vec::new(),
        warnings,
    })
}

fn scalar(v: &Value) -> bool {
    v.is_string() || v.is_number() || v.is_boolean()
}

impl OpenApiMediaType {
    fn example_value(&self) -> Option<&Value> {
        self.example.as_ref().or_else(|| {
            self.schema
                .as_ref()
                .and_then(|s| s.example.as_ref().or(s.default.as_ref()))
        })
    }
}

/// A path item contains metadata and shared parameters, not just HTTP methods.
/// Resolve refs first; operation parameters override the same (name, in) pair.
fn normalize_paths(doc: &mut Value) -> Result<()> {
    let paths = doc
        .get_mut("paths")
        .and_then(Value::as_object_mut)
        .context("Expected an OpenAPI paths object")?;
    paths.retain(|k, _| !k.starts_with("x-"));
    for (path, item) in paths {
        anyhow::ensure!(
            path.starts_with('/') && !path.contains(['?', '#', '\\']),
            "Expected an OpenAPI path without query or fragment"
        );
        let methods = item
            .as_object_mut()
            .context("Expected an OpenAPI path item")?;
        let common = methods
            .remove("parameters")
            .unwrap_or_else(|| serde_json::json!([]));
        let common = common
            .as_array()
            .context("Expected path parameters array")?;
        methods.retain(|key, _| {
            !matches!(key.as_str(), "summary" | "description") && !key.starts_with("x-")
        });
        for (method, op) in methods {
            anyhow::ensure!(
                HTTP_METHODS.contains(&method.as_str())
                    && crate::app::HttpMethod::parse(method).is_some(),
                "Unsupported OpenAPI operation or path field: {method}"
            );
            let op = op
                .as_object_mut()
                .context("Expected an OpenAPI operation")?;
            anyhow::ensure!(
                !op.contains_key("servers")
                    && !op.contains_key("schemes")
                    && !op.contains_key("callbacks"),
                "OpenAPI operation server/scheme overrides and callbacks are not supported"
            );
            let local = op
                .entry("parameters")
                .or_insert_with(|| serde_json::json!([]))
                .as_array_mut()
                .context("Expected operation parameters array")?;
            let key = |p: &Value| -> Result<(String, String)> {
                let location = p["in"].as_str().context("Parameter location missing")?;
                let name = p["name"].as_str().context("Parameter name missing")?;
                Ok((
                    location.to_owned(),
                    if location == "header" {
                        name.to_ascii_lowercase()
                    } else {
                        name.to_owned()
                    },
                ))
            };
            let keys = |list: &[Value]| -> Result<std::collections::HashSet<_>> {
                let mut seen = std::collections::HashSet::new();
                for p in list {
                    anyhow::ensure!(seen.insert(key(p)?), "Duplicate OpenAPI parameter");
                }
                Ok(seen)
            };
            let overrides = keys(local)?;
            keys(common)?;
            for p in common {
                if !overrides.contains(&key(p)?) {
                    local.push(p.clone());
                }
            }
            // These header Parameter Objects are ignored by the specification;
            // media types and security schemes define the corresponding fields.
            local.retain(|p| {
                !(p["in"] == "header"
                    && p["name"].as_str().is_some_and(|name| {
                        ["Accept", "Content-Type", "Authorization"]
                            .iter()
                            .any(|h| name.eq_ignore_ascii_case(h))
                    }))
            });
        }
    }
    Ok(())
}

fn validate_security(
    requirements: &[HashMap<String, Vec<String>>],
    components: Option<&OpenApiComponents>,
) -> Result<()> {
    anyhow::ensure!(
        requirements.len() <= 1,
        "Choose one OpenAPI security alternative before importing"
    );
    for requirement in requirements {
        anyhow::ensure!(
            requirement.len() <= 1,
            "Combined OpenAPI security schemes are not supported"
        );
        for name in requirement.keys() {
            let scheme = components
                .and_then(|c| c.security_schemes.get(name))
                .context("OpenAPI security references a missing scheme")?;
            let supported = match scheme.scheme_type.as_str() {
                "apiKey" => {
                    scheme.name.as_ref().is_some_and(|name| !name.is_empty())
                        && matches!(
                            scheme.location.as_deref(),
                            Some("header" | "query" | "cookie")
                        )
                }
                "http" => matches!(scheme.scheme.as_deref(), Some("basic" | "bearer")),
                _ => false,
            };
            anyhow::ensure!(
                supported,
                "Unsupported OpenAPI security scheme; use explicit supported authentication"
            );
        }
    }
    Ok(())
}

fn parse_document_value(content: &str) -> Result<serde_json::Value> {
    anyhow::ensure!(
        content.len() as u64 <= super::MAX_IMPORT_BYTES,
        "Import exceeds 16 MiB limit"
    );
    if let Ok(value) = serde_json::from_str(content) {
        return Ok(value);
    }

    read_yaml(content).context("Invalid OpenAPI JSON or YAML document")
}

pub(super) fn read_yaml(content: &str) -> Result<serde_json::Value> {
    // Treat untyped examples as the previous reader did: importing "on" as
    // true, or "001" as 1, would change the HTTP request. Never expand includes.
    let options = serde_saphyr::options! {
        strict_booleans: true,
        leading_zero_numbers_as_strings: true,
        underscored_numbers_as_strings: true,
        merge_keys: serde_saphyr::MergeKeyPolicy::AsOrdinary,
        reject_unsupported_tags: true,
        with_snippet: false,
    };
    Ok(serde_saphyr::from_str_with_options(content, options)?)
}

fn resolve_local_refs(
    value: &serde_json::Value,
    root: &serde_json::Value,
    depth: usize,
    nodes: &mut usize,
    bytes: &mut usize,
) -> Result<serde_json::Value> {
    anyhow::ensure!(
        depth <= 32 && *nodes > 0,
        "OpenAPI reference expansion exceeds depth/node limit (possibly cyclic)"
    );
    *nodes -= 1;
    let cost = value.as_str().map_or(0, str::len)
        + value
            .as_object()
            .map_or(0, |map| map.keys().map(String::len).sum::<usize>());
    anyhow::ensure!(cost <= *bytes, "OpenAPI reference expansion exceeds 32 MiB");
    *bytes -= cost;
    Ok(match value {
        serde_json::Value::Object(map) => {
            if let Some(reference) = map.get("$ref").and_then(|v| v.as_str()) {
                let pointer = reference
                    .strip_prefix('#')
                    .context("External OpenAPI references are not supported")?;
                let resolved = root
                    .pointer(pointer)
                    .with_context(|| format!("Unresolved OpenAPI reference: {reference}"))?;
                let mut resolved = resolve_local_refs(resolved, root, depth + 1, nodes, bytes)?;
                if let serde_json::Value::Object(resolved_map) = &mut resolved {
                    for (key, value) in map {
                        if key != "$ref" {
                            resolved_map.insert(
                                key.clone(),
                                resolve_local_refs(value, root, depth + 1, nodes, bytes)?,
                            );
                        }
                    }
                }
                resolved
            } else {
                let mut output = serde_json::Map::new();
                for (key, value) in map {
                    output.insert(
                        key.clone(),
                        resolve_local_refs(value, root, depth + 1, nodes, bytes)?,
                    );
                }
                serde_json::Value::Object(output)
            }
        }
        serde_json::Value::Array(values) => serde_json::Value::Array(
            values
                .iter()
                .map(|v| resolve_local_refs(v, root, depth + 1, nodes, bytes))
                .collect::<Result<Vec<_>>>()?,
        ),
        other => other.clone(),
    })
}

fn swagger_to_openapi_value(swagger: serde_json::Value) -> Result<serde_json::Value> {
    let mut document = serde_json::Map::new();
    document.insert("openapi".to_string(), serde_json::json!("3.0.0"));
    document.insert(
        "info".to_string(),
        swagger
            .get("info")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({ "title": "Swagger Import" })),
    );

    if swagger.get("host").is_some() {
        anyhow::ensure!(
            swagger["schemes"]
                .as_array()
                .is_some_and(|s| s.len() == 1 && matches!(s[0].as_str(), Some("http" | "https"))),
            "Choose one explicit HTTP(S) scheme for the Swagger host"
        );
    }
    let scheme = swagger
        .get("schemes")
        .and_then(|value| value.as_array())
        .and_then(|schemes| schemes.first())
        .and_then(|value| value.as_str())
        .unwrap_or("https");
    if let Some(host) = swagger.get("host").and_then(|value| value.as_str()) {
        let base_path = swagger
            .get("basePath")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        document.insert(
            "servers".to_string(),
            serde_json::json!([{ "url": format!("{}://{}{}", scheme, host, base_path) }]),
        );
    }

    if let Some(mut security_definitions) = swagger.get("securityDefinitions").cloned() {
        for scheme in security_definitions
            .as_object_mut()
            .context("Expected Swagger security definitions")?
            .values_mut()
        {
            if scheme["type"] == "basic" {
                *scheme = serde_json::json!({"type":"http","scheme":"basic"});
            }
        }
        document.insert(
            "components".to_string(),
            serde_json::json!({ "securitySchemes": security_definitions }),
        );
    }
    if let Some(security) = swagger.get("security") {
        document.insert("security".to_string(), security.clone());
    }

    let mut converted_paths = serde_json::Map::new();
    if let Some(paths) = swagger.get("paths").and_then(|value| value.as_object()) {
        for (path, methods) in paths {
            let mut converted_methods = serde_json::Map::new();
            if let Some(methods) = methods.as_object() {
                for (method, operation) in methods {
                    let mut operation = operation.clone();
                    convert_swagger_operation(&mut operation, swagger.get("consumes"))?;
                    converted_methods.insert(method.clone(), operation);
                }
            }
            converted_paths.insert(path.clone(), serde_json::Value::Object(converted_methods));
        }
    }
    document.insert(
        "paths".to_string(),
        serde_json::Value::Object(converted_paths),
    );

    Ok(serde_json::Value::Object(document))
}

fn convert_swagger_operation(
    operation: &mut serde_json::Value,
    root_consumes: Option<&Value>,
) -> Result<()> {
    let Some(operation_map) = operation.as_object_mut() else {
        anyhow::bail!("Expected Swagger operation");
    };
    let consumes = operation_map.remove("consumes");
    let Some(parameters) = operation_map
        .get_mut("parameters")
        .and_then(|value| value.as_array_mut())
    else {
        return Ok(());
    };

    for p in parameters.iter_mut().filter(|p| p["in"] != "body") {
        anyhow::ensure!(
            p.get("collectionFormat").is_none()
                && p.get("type").and_then(Value::as_str) != Some("array"),
            "Swagger array parameters are not supported"
        );
        if let Some(default) = p.get("default").cloned() {
            p["example"] = default;
        }
    }
    anyhow::ensure!(
        parameters.iter().filter(|p| p["in"] == "body").count() <= 1,
        "Multiple Swagger body parameters"
    );
    let mut body_parameter = None;
    parameters.retain(|parameter| {
        let is_body = parameter.get("in").and_then(|value| value.as_str()) == Some("body");
        if is_body {
            body_parameter = Some(parameter.clone());
        }
        !is_body
    });

    let Some(body_parameter) = body_parameter else {
        return Ok(());
    };
    let media = consumes
        .as_ref()
        .or(root_consumes)
        .and_then(Value::as_array);
    anyhow::ensure!(
        media.is_some_and(|types| types.len() == 1 && types[0] == "application/json"),
        "Choose application/json in Swagger consumes for body imports"
    );
    let example = body_parameter
        .get("schema")
        .and_then(|schema| schema.get("example").or_else(|| schema.get("default")))
        .cloned()
        .context("Supply a Swagger body schema example or default")?;
    operation_map.insert(
        "requestBody".to_string(),
        serde_json::json!({
            "content": {
                "application/json": {
                    "example": example
                }
            }
        }),
    );
    Ok(())
}

fn to_collection(document: OpenApiDocument) -> Collection {
    let base_url = document
        .servers
        .first()
        .map(|server| server.url.trim_end_matches('/').to_string())
        .unwrap_or_default();

    let mut path_entries: Vec<_> = document.paths.into_iter().collect();
    path_entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut requests = Vec::new();
    for (path, operations) in path_entries {
        let mut operation_entries: Vec<_> = operations
            .into_iter()
            .filter(|(method, _)| HTTP_METHODS.contains(&method.to_ascii_lowercase().as_str()))
            .collect();
        operation_entries.sort_by_key(|(method, _)| method_order(method));

        for (method, operation) in operation_entries {
            requests.push(CollectionItem::Request(to_saved_request(
                &base_url,
                &path,
                &method,
                operation,
                document.components.as_ref(),
                &document.security,
            )));
        }
    }

    Collection {
        info: CollectionInfo {
            name: document.info.title,
            description: document.info.description.unwrap_or_default(),
            created_at: Timestamp::now(),
        },
        requests,
    }
}

fn method_order(method: &str) -> usize {
    HTTP_METHODS
        .iter()
        .position(|known| known.eq_ignore_ascii_case(method))
        .unwrap_or(HTTP_METHODS.len())
}

fn to_saved_request(
    base_url: &str,
    path: &str,
    method: &str,
    operation: OpenApiOperation,
    components: Option<&OpenApiComponents>,
    root_security: &[HashMap<String, Vec<String>>],
) -> SavedRequest {
    let mut headers: HashMap<String, String> = operation
        .parameters
        .iter()
        .filter(|parameter| parameter.location == "header")
        .map(|parameter| {
            (
                parameter.name.clone(),
                parameter_value(parameter).unwrap_or_else(|| format!("{{{{{}}}}}", parameter.name)),
            )
        })
        .collect();
    let mut auth_query_parameters = Vec::new();
    apply_security(
        components,
        operation.security.as_deref().unwrap_or(root_security),
        &mut headers,
        &mut auth_query_parameters,
    );

    let imported_body = operation
        .request_body
        .as_ref()
        .and_then(request_body_example);
    let body = imported_body.as_ref().map(|body| {
        insert_header_if_missing(&mut headers, "Content-Type", body.content_type.clone());
        body.content.clone()
    });
    let body_kind = imported_body.and_then(|body| body.body_kind);
    let name = operation_name(path, method, &operation);

    SavedRequest {
        name,
        request: Request {
            exact_headers: true,
            require_resolved_variables: true,
            encode_url_parameters: true,
            folder_run_rank: None,
            disabled_headers: Vec::new(),
            method: method.to_ascii_uppercase(),
            url: format_url(
                base_url,
                path,
                &operation.parameters,
                &auth_query_parameters,
            ),
            headers,
            body,
            body_kind,
        },
    }
}

fn apply_security(
    components: Option<&OpenApiComponents>,
    requirements: &[HashMap<String, Vec<String>>],
    headers: &mut HashMap<String, String>,
    query_parameters: &mut Vec<(String, String)>,
) {
    let Some(components) = components else {
        return;
    };
    let Some(requirement) = requirements.first() else {
        return;
    };

    for scheme_name in requirement.keys() {
        let Some(scheme) = components.security_schemes.get(scheme_name) else {
            continue;
        };

        match scheme.scheme_type.as_str() {
            "apiKey" => apply_api_key_security(scheme_name, scheme, headers, query_parameters),
            "http" => apply_http_security(scheme_name, scheme, headers),
            _ => {}
        }
    }
}

fn apply_api_key_security(
    scheme_name: &str,
    scheme: &OpenApiSecurityScheme,
    headers: &mut HashMap<String, String>,
    query_parameters: &mut Vec<(String, String)>,
) {
    let Some(name) = scheme.name.as_ref() else {
        return;
    };
    let value = format!("{{{{{}}}}}", scheme_name);

    match scheme.location.as_deref() {
        Some("header") => {
            headers.entry(name.clone()).or_insert(value);
        }
        Some("query") => {
            query_parameters.push((name.clone(), value));
        }
        Some("cookie") => {
            headers
                .entry("Cookie".to_string())
                .or_insert_with(|| format!("{}={}", name, value));
        }
        _ => {}
    }
}

fn apply_http_security(
    scheme_name: &str,
    scheme: &OpenApiSecurityScheme,
    headers: &mut HashMap<String, String>,
) {
    if headers.contains_key("Authorization") {
        return;
    }

    let placeholder = format!("{{{{{}}}}}", scheme_name);
    let value = match scheme.scheme.as_deref() {
        Some("bearer") => format!("Bearer {}", placeholder),
        Some("basic") => format!("Basic {}", placeholder),
        _ => placeholder,
    };

    headers.insert("Authorization".to_string(), value);
}

fn operation_name(path: &str, method: &str, operation: &OpenApiOperation) -> String {
    let leaf_name = operation
        .operation_id
        .as_ref()
        .or(operation.summary.as_ref())
        .cloned()
        .unwrap_or_else(|| format!("{} {}", method.to_ascii_uppercase(), path));

    if let Some(tag) = operation.tags.first() {
        format!("{}/{}", tag, leaf_name)
    } else {
        leaf_name
    }
}

fn format_url(
    base_url: &str,
    path: &str,
    parameters: &[OpenApiParameter],
    extra_query_parameters: &[(String, String)],
) -> String {
    let mut path = path.replace('{', "{{").replace('}', "}}");
    for parameter in parameters.iter().filter(|p| p.location == "path") {
        if let Some(value) = parameter_value(parameter) {
            path = path.replace(
                &format!("{{{{{}}}}}", parameter.name),
                &crate::utils::variables::url_component(&value),
            );
        }
    }
    let mut url = if base_url.is_empty() {
        path
    } else if path.starts_with('/') {
        format!("{}{}", base_url, path)
    } else {
        format!("{}/{}", base_url, path)
    };

    append_query_parameters(&mut url, parameters, extra_query_parameters);
    url
}

fn append_query_parameters(
    url: &mut String,
    parameters: &[OpenApiParameter],
    extra_query_parameters: &[(String, String)],
) {
    let mut query_parameters: Vec<(String, String)> = parameters
        .iter()
        .filter(|parameter| parameter.location == "query")
        .map(|parameter| {
            (
                parameter.name.clone(),
                parameter_value(parameter)
                    .map(|s| crate::utils::variables::url_component(&s))
                    .unwrap_or_else(|| format!("{{{{{}}}}}", parameter.name)),
            )
        })
        .collect();
    query_parameters.extend(extra_query_parameters.iter().cloned());

    for (index, (name, value)) in query_parameters.iter().enumerate() {
        let separator = if index == 0 && !url.contains('?') {
            '?'
        } else {
            '&'
        };
        url.push(separator);
        url.push_str(&crate::utils::variables::url_component(name));
        url.push('=');
        url.push_str(value);
    }
}

fn insert_header_if_missing(headers: &mut HashMap<String, String>, name: &str, value: String) {
    if headers
        .keys()
        .any(|existing_name| existing_name.eq_ignore_ascii_case(name))
    {
        return;
    }

    headers.insert(name.to_string(), value);
}

fn parameter_value(parameter: &OpenApiParameter) -> Option<String> {
    parameter_example(parameter).map(json_value_to_string)
}

fn parameter_example(parameter: &OpenApiParameter) -> Option<&Value> {
    parameter
        .example
        .as_ref()
        .or_else(|| {
            parameter
                .schema
                .as_ref()
                .and_then(|schema| schema.example.as_ref())
        })
        .or_else(|| {
            parameter
                .schema
                .as_ref()
                .and_then(|schema| schema.default.as_ref())
        })
}

struct ImportedRequestBody {
    content_type: String,
    content: String,
    body_kind: Option<RequestBodyKind>,
}

fn request_body_example(request_body: &OpenApiRequestBody) -> Option<ImportedRequestBody> {
    preferred_media_type(request_body)
        .and_then(|(content_type, media_type)| {
            media_type
                .example_value()
                .map(|example| (content_type, example))
        })
        .map(|(content_type, example)| ImportedRequestBody {
            content_type: imported_content_type(&content_type),
            content: encode_request_body(&content_type, example),
            body_kind: body_kind_for_example(&content_type, example),
        })
}

fn preferred_media_type(request_body: &OpenApiRequestBody) -> Option<(String, &OpenApiMediaType)> {
    for content_type in [
        "application/json",
        "application/x-www-form-urlencoded",
        "multipart/form-data",
    ] {
        if let Some(media_type) = request_body.content.get(content_type) {
            return Some((content_type.to_string(), media_type));
        }
    }

    request_body
        .content
        .iter()
        .min_by_key(|(name, _)| *name)
        .map(|(content_type, media_type)| (content_type.clone(), media_type))
}

fn imported_content_type(content_type: &str) -> String {
    if content_type == "multipart/form-data" {
        "multipart/form-data; boundary=RAQUET_BOUNDARY".to_string()
    } else {
        content_type.to_string()
    }
}

fn encode_request_body(content_type: &str, example: &serde_json::Value) -> String {
    match content_type {
        "application/x-www-form-urlencoded" => encode_form_urlencoded(example),
        "multipart/form-data" => encode_multipart_form_data(example),
        _ if content_type.starts_with("text/") => json_value_to_string(example),
        _ => serde_json::to_string(example).unwrap_or_default(),
    }
}

fn body_kind_for_example(
    content_type: &str,
    example: &serde_json::Value,
) -> Option<RequestBodyKind> {
    let object = example.as_object()?;
    match content_type {
        "application/x-www-form-urlencoded" => Some(RequestBodyKind::FormUrlEncoded {
            fields: sorted_object_entries(object)
                .into_iter()
                .map(|(name, value)| crate::models::FormField {
                    name: name.clone(),
                    value: json_value_to_string(value),
                })
                .collect(),
        }),
        "multipart/form-data" => Some(RequestBodyKind::Multipart {
            parts: sorted_object_entries(object)
                .into_iter()
                .map(|(name, value)| crate::models::MultipartPart::Text {
                    name: name.clone(),
                    value: json_value_to_string(value),
                })
                .collect(),
        }),
        _ => None,
    }
}

fn encode_form_urlencoded(example: &serde_json::Value) -> String {
    let Some(object) = example.as_object() else {
        return json_value_to_string(example);
    };

    sorted_object_entries(object)
        .into_iter()
        .map(|(key, value)| {
            format!(
                "{}={}",
                form_percent_encode(key),
                form_percent_encode(&json_value_to_string(value))
            )
        })
        .collect::<Vec<_>>()
        .join("&")
}

fn encode_multipart_form_data(example: &serde_json::Value) -> String {
    let Some(object) = example.as_object() else {
        return json_value_to_string(example);
    };

    let mut parts = Vec::new();
    for (key, value) in sorted_object_entries(object) {
        parts.push(format!(
            "--RAQUET_BOUNDARY\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n{}\r\n",
            key,
            json_value_to_string(value)
        ));
    }
    parts.push("--RAQUET_BOUNDARY--\r\n".to_string());
    parts.join("")
}

fn sorted_object_entries(
    object: &serde_json::Map<String, serde_json::Value>,
) -> Vec<(&String, &serde_json::Value)> {
    let mut entries: Vec<_> = object.iter().collect();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    entries
}

fn form_percent_encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            b' ' => encoded.push('+'),
            _ => encoded.push_str(&format!("%{:02X}", byte)),
        }
    }
    encoded
}

fn json_value_to_string(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(value) => value.clone(),
        serde_json::Value::Number(value) => value.to_string(),
        serde_json::Value::Bool(value) => value.to_string(),
        _ => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_openapi_json_paths_into_requests() {
        let json = r#"
{
  "openapi": "3.0.3",
  "info": { "title": "OpenAPI Fixture", "description": "Fixture" },
  "servers": [{ "url": "https://example.com/api" }],
  "components": {
    "securitySchemes": {
      "bearerAuth": { "type": "http", "scheme": "bearer" }
    }
  },
  "security": [{ "bearerAuth": [] }],
  "paths": {
    "/users": {
      "get": {
        "tags": ["Users"],
        "operationId": "listUsers",
        "parameters": [
          { "name": "Accept", "in": "header", "schema": { "default": "application/json" } },
          { "name": "limit", "in": "query", "schema": { "default": 10 } },
          { "name": "search", "in": "query" }
        ]
      }
    }
  }
}
        "#;

        let collection = parse_from_str(json).expect("document should parse");
        assert_eq!(collection.info.name, "OpenAPI Fixture");
        assert_eq!(collection.requests.len(), 1);

        let request = match &collection.requests[0] {
            CollectionItem::Request(request) => request,
            CollectionItem::Folder(_) => panic!("expected request item"),
        };

        assert_eq!(request.name, "Users/listUsers");
        assert_eq!(request.request.method, "GET");
        assert_eq!(
            request.request.url,
            "https://example.com/api/users?limit=10&search={{search}}"
        );
        assert!(!request.request.headers.contains_key("Accept"));
        assert_eq!(
            request.request.headers.get("Authorization"),
            Some(&"Bearer {{bearerAuth}}".to_string())
        );
    }

    #[test]
    fn resolves_local_refs_before_importing() {
        let json = r##"
{
  "openapi": "3.0.3",
  "info": { "title": "Ref API" },
  "servers": [{ "url": "https://example.com" }],
  "components": {
    "parameters": {
      "Limit": {
        "name": "limit",
        "in": "query",
        "schema": { "default": 25 }
      }
    },
    "requestBodies": {
      "CreateUser": {
        "content": {
          "application/json": {
            "example": { "name": "Ada" }
          }
        }
      }
    }
  },
  "paths": {
    "/users": {
      "post": {
        "operationId": "createUser",
        "parameters": [{ "$ref": "#/components/parameters/Limit" }],
        "requestBody": { "$ref": "#/components/requestBodies/CreateUser" }
      }
    }
  }
}
        "##;

        let collection = parse_from_str(json).expect("document should parse");
        let request = match &collection.requests[0] {
            CollectionItem::Request(request) => request,
            CollectionItem::Folder(_) => panic!("expected request"),
        };
        assert_eq!(request.request.url, "https://example.com/users?limit=25");
        assert_eq!(request.request.body, Some("{\"name\":\"Ada\"}".to_string()));
    }

    #[test]
    fn imports_basic_swagger_2_documents() {
        let json = r#"
{
  "swagger": "2.0",
  "info": { "title": "Swagger Fixture" },
  "host": "swagger.example.com",
  "basePath": "/api",
  "schemes": ["https"],
  "paths": {
    "/ping": {
      "get": {
        "operationId": "ping",
        "parameters": [
          { "name": "verbose", "in": "query", "schema": { "default": true } }
        ]
      }
    }
  }
}
        "#;

        let collection = parse_from_str(json).expect("swagger should parse");
        let request = match &collection.requests[0] {
            CollectionItem::Request(request) => request,
            CollectionItem::Folder(_) => panic!("expected request"),
        };
        assert_eq!(collection.info.name, "Swagger Fixture");
        assert_eq!(
            request.request.url,
            "https://swagger.example.com/api/ping?verbose=true"
        );
    }

    #[test]
    fn reports_swagger_compatibility_warning() {
        let json = r#"
{
  "swagger": "2.0",
  "info": { "title": "Swagger Fixture" },
  "paths": {}
}
        "#;

        let bundle = parse_bundle_from_str(json).expect("swagger should parse");
        assert_eq!(
            bundle.warnings,
            vec!["Imported Swagger 2.0 document via OpenAPI compatibility conversion"]
        );
    }

    #[test]
    fn rejects_documents_that_need_an_unsupported_execution_choice() {
        use serde_json::json;
        let template = json!({"openapi":"3.0.3","info":{"title":"Review"},
            "servers":[{"url":"https://example.invalid"}],"paths":{"/books":{"post":{}}}});
        for (pointer, value) in [
            ("/openapi", json!("4.0.0")),
            ("/servers", json!([{"url":"/v1"}])),
            (
                "/servers",
                json!([{"url":"https://a.invalid"},{"url":"https://b.invalid"}]),
            ),
            (
                "/paths/~1books/post",
                json!({"requestBody":{"content":{"application/json":{"schema":{"type":"object"}}}}}),
            ),
            (
                "/paths/~1books/post",
                json!({"requestBody":{"content":{"multipart/form-data":{"example":{"tags":["red","blue"]}}}}}),
            ),
            (
                "/paths/~1books/post",
                json!({"parameters":[{"in":"query","name":"q","style":"deepObject"}]}),
            ),
            (
                "/paths/~1books/post",
                json!({"parameters":[{"in":"query","name":"q","allowReserved":true}]}),
            ),
            (
                "/paths/~1books/post",
                json!({"parameters":[{"in":"query","name":"q","schema":{"type":"array"}}]}),
            ),
            (
                "/paths/~1books",
                json!({"servers":[{"url":"https://other.invalid"}],"post":{}}),
            ),
        ] {
            let mut doc = template.clone();
            *doc.pointer_mut(pointer).unwrap() = value;
            assert!(parse_bundle_from_str(&doc.to_string()).is_err(), "{doc}");
        }
    }

    #[test]
    fn header_overrides_ignore_case_and_api_keys_must_be_unambiguous() {
        let mut doc = serde_json::json!({"openapi":"3.1.0","info":{"title":"Library"},
            "servers":[{"url":"https://example.invalid"}],
            "paths":{"/books":{"parameters":[{"in":"header","name":"X-Library","example":"default"}],
                "get":{"parameters":[{"in":"header","name":"x-library","example":"override"}]}}}});
        let bundle = parse_bundle_from_str(&doc.to_string()).unwrap();
        let item = &bundle.collection.requests[0];
        let CollectionItem::Request(r) = item else {
            panic!("expected request")
        };
        assert_eq!(r.request.headers.len(), 1);
        assert_eq!(r.request.headers["x-library"], "override");
        doc["components"] = serde_json::json!({"securitySchemes":{"key":{"type":"apiKey","in":"header","name":"X-Library"}}});
        doc["security"] = serde_json::json!([{"key":[]}]);
        assert!(parse_bundle_from_str(&doc.to_string())
            .unwrap_err()
            .to_string()
            .contains("conflicts"));
    }

    #[test]
    fn rejects_unresolved_local_references() {
        let value = serde_json::json!({
            "parameter": { "$ref": "#/components/parameters/Missing" }
        });
        let error = resolve_local_refs(&value, &value, 0, &mut 100_000, &mut (32 * 1024 * 1024))
            .unwrap_err();
        assert!(error.to_string().contains("Unresolved OpenAPI reference"));
    }
}
