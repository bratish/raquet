use crate::data::importers::common::{
    append_cookie_header, append_query_parameter, append_query_parameters, base64_encode,
    encode_graphql_body, field_value, form_encode_pairs, insert_header_if_missing,
};
use crate::data::importers::{ImportBundle, ImportedEnvironment};
use crate::models::collection::{
    Collection, CollectionInfo, CollectionItem, Request, RequestBodyKind, SavedRequest,
};
use anyhow::{Context, Result};
use jiff::Timestamp;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Deserialize)]
struct YaakExport {
    resources: YaakResources,
}

#[derive(Debug, Deserialize)]
struct YaakResources {
    #[serde(default)]
    workspaces: Vec<YaakWorkspace>,
    #[serde(default, rename = "httpRequests")]
    http_requests: Vec<YaakHttpRequest>,
    #[serde(default)]
    folders: Vec<YaakFolder>,
    #[serde(default)]
    environments: Vec<YaakEnvironment>,
}

#[derive(Debug, Deserialize)]
struct YaakWorkspace {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct YaakFolder {
    id: String,
    #[serde(rename = "workspaceId")]
    workspace_id: Option<String>,
    #[serde(default)]
    name: String,
    #[serde(default, rename = "folderId", alias = "parentId")]
    parent_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct YaakEnvironment {
    id: Option<String>,
    #[serde(rename = "workspaceId")]
    workspace_id: Option<String>,
    #[serde(rename = "parentModel")]
    parent_model: Option<String>,
    #[serde(rename = "parentId")]
    parent_id: Option<String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    variables: YaakVariableStore,
    #[serde(default)]
    data: YaakVariableStore,
}

#[derive(Debug, Deserialize)]
struct YaakHttpRequest {
    #[serde(default, rename = "workspaceId")]
    workspace_id: Option<String>,
    #[serde(default, rename = "folderId")]
    folder_id: Option<String>,
    name: String,
    url: String,
    method: String,
    #[serde(default)]
    headers: Vec<YaakHeader>,
    #[serde(default)]
    body: Option<YaakBody>,
    #[serde(default, rename = "bodyType")]
    body_type: Option<String>,
    #[serde(default)]
    authentication: Option<serde_json::Value>,
    #[serde(default)]
    auth: Option<serde_json::Value>,
    #[serde(default)]
    parameters: Vec<YaakKeyValue>,
    #[serde(default, rename = "urlParameters")]
    url_parameters: Vec<YaakKeyValue>,
    #[serde(default)]
    cookies: Vec<YaakKeyValue>,
    #[serde(default, rename = "authenticationType")]
    authentication_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct YaakHeader {
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: String,
}

#[derive(Debug, Deserialize)]
struct YaakBody {
    #[serde(default)]
    text: Option<String>,
    #[serde(default, rename = "mimeType")]
    mime_type: Option<String>,
    #[serde(default)]
    form: Vec<YaakKeyValue>,
    #[serde(default, rename = "formData")]
    form_data: Vec<YaakKeyValue>,
    #[serde(default)]
    graphql: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct YaakKeyValue {
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(untagged)]
enum YaakVariableStore {
    Object(HashMap<String, serde_json::Value>),
    Array(Vec<YaakKeyValue>),
    #[default]
    Empty,
}

impl YaakVariableStore {
    fn pairs(&self) -> Vec<(String, String)> {
        match self {
            YaakVariableStore::Object(values) => values
                .iter()
                .filter_map(|(key, value)| {
                    crate::data::importers::common::json_scalar_to_string(value)
                        .map(|value| (key.clone(), value))
                })
                .collect(),
            YaakVariableStore::Array(values) => key_value_pairs(values),
            YaakVariableStore::Empty => Vec::new(),
        }
    }
}

pub fn import_from_file(path: &Path) -> Result<Collection> {
    Ok(import_bundle_from_file(path)?.collection)
}

pub fn import_bundle_from_file(path: &Path) -> Result<ImportBundle> {
    let content = super::read_import_file(path)
        .with_context(|| format!("Failed to read Yaak export file: {}", path.display()))?;
    parse_bundle_from_str(&content)
}

pub fn parse_from_str(content: &str) -> Result<Collection> {
    Ok(parse_bundle_from_str(content)?.collection)
}

pub fn parse_bundle_from_str(content: &str) -> Result<ImportBundle> {
    let mut value: serde_json::Value =
        serde_json::from_str(content).context("Invalid Yaak export JSON")?;
    for kind in ["grpcRequests", "websocketRequests"] {
        anyhow::ensure!(
            value["resources"][kind].is_null()
                || value["resources"][kind]
                    .as_array()
                    .is_some_and(Vec::is_empty),
            "Non-HTTP Yaak requests are not supported: {kind}"
        );
    }
    for req in value
        .get_mut("resources")
        .and_then(|r| r.get_mut("httpRequests"))
        .and_then(serde_json::Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        // Explicit null means off. A missing bodyType is an older export
        // that uses body.mimeType instead. Discard dormant fields before conversion.
        if let Some(mode) = req.get("bodyType") {
            if mode.is_null() {
                req["body"] = serde_json::Value::Null;
            } else if let Some(kind) = mode.as_str() {
                let form = matches!(
                    kind,
                    "application/x-www-form-urlencoded" | "multipart/form-data"
                );
                anyhow::ensure!(
                    form || matches!(
                        kind,
                        "text/plain"
                            | "application/json"
                            | "application/xml"
                            | "text/xml"
                            | "text/html"
                    ),
                    "Unsupported Yaak body type: {kind}"
                );
                if let Some(body) = req
                    .get_mut("body")
                    .and_then(serde_json::Value::as_object_mut)
                {
                    body.retain(|key, _| {
                        key == "mimeType"
                            || if form {
                                matches!(key.as_str(), "form" | "formData")
                            } else {
                                key == "text"
                            }
                    });
                }
            }
        }
        if req.get("bodyType").is_some() {
            for field in [
                "url",
                "headers",
                "body",
                "authentication",
                "auth",
                "parameters",
                "urlParameters",
                "cookies",
            ] {
                anyhow::ensure!(!contains_marker(&req[field], "{{"),
                    "Literal double braces in native Yaak request data could be interpreted as Raquet variables; import refused");
            }
        }
        for field in [
            "authentication",
            "auth",
            "cookies",
            "parameters",
            "urlParameters",
        ] {
            anyhow::ensure!(
                !contains_marker(&req[field], "${["),
                "Yaak templates in {field} cannot be preserved; use literal values"
            );
        }
        for field in ["form", "formData", "graphql"] {
            anyhow::ensure!(
                !contains_marker(&req["body"][field], "${["),
                "Yaak templates in structured bodies are not supported"
            );
        }
    }
    for kind in ["folders", "workspaces", "httpRequests"] {
        for resource in value["resources"][kind].as_array().into_iter().flatten() {
            for (key, setting) in resource
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(k, _)| k.starts_with("setting"))
            {
                let supported = if kind != "workspaces" {
                    setting.get("enabled").and_then(|v| v.as_bool()) == Some(false)
                } else {
                    match key.as_str() {
                        "settingValidateCertificates"
                        | "settingFollowRedirects"
                        | "settingSendCookies"
                        | "settingStoreCookies" => setting.as_bool() == Some(true),
                        "settingRequestTimeout" => setting.as_u64() == Some(0),
                        "settingRequestMessageSize" => setting.as_u64() == Some(67108864),
                        "settingHttpVersion" => setting.as_str() == Some("auto"),
                        "settingDnsOverrides" => setting.as_array().is_some_and(Vec::is_empty),
                        _ => false,
                    }
                };
                anyhow::ensure!(supported, "Unsupported Yaak transport override: {key}");
            }
            if kind == "httpRequests" {
                continue;
            }
            for field in ["authentication", "auth", "authenticationType", "headers"] {
                let setting = &resource[field];
                anyhow::ensure!(
                    setting.is_null() || setting.as_object().is_some_and(|v| v.is_empty())
                        || setting.as_array().is_some_and(|v| v.is_empty()),
                    "Inherited Yaak authentication/headers are not supported; make them explicit on requests"
                );
            }
        }
    }
    let export: YaakExport = serde_json::from_value(value).context("Invalid Yaak export JSON")?;
    anyhow::ensure!(
        export.resources.workspaces.len() <= 1,
        "Export one Yaak workspace at a time"
    );
    super::validate_parent_links(
        export
            .resources
            .folders
            .iter()
            .map(|r| (r.id.as_str(), r.parent_id.as_deref())),
    )?;
    let workspace = export.resources.workspaces.first().map(|w| w.id.as_str());
    anyhow::ensure!(
        export
            .resources
            .folders
            .iter()
            .all(|f| f.workspace_id.is_none() || f.workspace_id.as_deref() == workspace),
        "Mismatched Yaak folder workspace"
    );
    let folders: HashSet<_> = export.resources.folders.iter().map(|f| &f.id).collect();
    for request in &export.resources.http_requests {
        anyhow::ensure!(
            export
                .resources
                .workspaces
                .first()
                .is_none_or(
                    |workspace| request.workspace_id.as_deref() == Some(workspace.id.as_str())
                ),
            "Missing or mismatched Yaak request workspace"
        );
        anyhow::ensure!(
            request
                .folder_id
                .as_ref()
                .is_none_or(|id| folders.contains(id)),
            "Missing request folder"
        );
    }
    to_bundle(export)
}

fn to_bundle(export: YaakExport) -> Result<ImportBundle> {
    let environments = collect_imported_environments(&export.resources)?;
    let warnings = unsupported_warnings(&export.resources);
    let collection = to_collection(export)?;
    Ok(ImportBundle {
        collection,
        environments,
        cookies: Vec::new(),
        warnings,
    })
}

fn to_collection(export: YaakExport) -> Result<Collection> {
    let workspace = export.resources.workspaces.first();
    let folder_by_id: HashMap<&str, &YaakFolder> = export
        .resources
        .folders
        .iter()
        .map(|folder| (folder.id.as_str(), folder))
        .collect();
    let ranks = folder_ranks(&export.resources.folders)?;
    let mut path_budget = super::MAX_IMPORT_BYTES as usize;

    let requests = export
        .resources
        .http_requests
        .into_iter()
        .map(|request| {
            let rank = request.folder_id.as_deref().map(|id| ranks[id]);
            to_saved_request(request, &folder_by_id, rank, &mut path_budget)
                .map(CollectionItem::Request)
        })
        .collect::<Result<_>>()?;

    Ok(Collection {
        info: CollectionInfo {
            name: workspace
                .map(|workspace| workspace.name.clone())
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| "Yaak Import".to_string()),
            description: workspace
                .and_then(|workspace| workspace.description.clone())
                .unwrap_or_else(|| "Imported from Yaak".to_string()),
            created_at: Timestamp::now(),
        },
        requests,
    })
}

// Yaak's recursive CLI send visits child folders first, then direct requests.
// Both sibling lists use their exported order, not the GUI's sortPriority.
fn folder_ranks(folders: &[YaakFolder]) -> Result<HashMap<&str, usize>> {
    let mut children: HashMap<Option<&str>, Vec<&str>> = HashMap::new();
    let mut names = HashSet::new();
    for f in folders {
        anyhow::ensure!(
            !f.name.trim().is_empty()
                && !f.name.contains('/')
                && names.insert((f.parent_id.as_deref(), f.name.as_str())),
            "Ambiguous Yaak folder path; use distinct nonempty folder names without slashes"
        );
        children
            .entry(f.parent_id.as_deref())
            .or_default()
            .push(&f.id);
    }
    fn visit<'a>(
        parent: Option<&str>,
        children: &HashMap<Option<&'a str>, Vec<&'a str>>,
        ranks: &mut HashMap<&'a str, usize>,
    ) {
        if let Some(ids) = children.get(&parent) {
            for &id in ids {
                visit(Some(id), children, ranks);
                ranks.insert(id, ranks.len());
            }
        }
    }
    let mut ranks = HashMap::new();
    // validate_parent_links has already checked IDs, cycles and depth.
    visit(None, &children, &mut ranks);
    Ok(ranks)
}

fn collect_imported_environments(resources: &YaakResources) -> Result<Vec<ImportedEnvironment>> {
    let workspace = resources.workspaces.first().map(|w| w.id.as_str());
    let mut ids = HashSet::new();
    let mut own = Vec::new();
    let mut base = None;
    for (i, e) in resources.environments.iter().enumerate() {
        anyhow::ensure!(
            e.workspace_id.is_none() || e.workspace_id.as_deref() == workspace,
            "Mismatched Yaak environment workspace"
        );
        if let Some(id) = e.id.as_deref() {
            anyhow::ensure!(
                !id.is_empty() && ids.insert(id),
                "Invalid or duplicate Yaak environment ID"
            );
        }
        match (e.parent_model.as_deref(), e.parent_id.as_deref()) {
            (Some("workspace"), parent) if parent.is_none() || parent == workspace => {
                anyhow::ensure!(
                    e.id.is_some() && base.replace(i).is_none(),
                    "Ambiguous Yaak workspace base environment"
                );
            }
            (None, None) | (Some("environment"), Some(_)) => (),
            _ => anyhow::bail!(
                "Unsupported Yaak environment scope; export a workspace base and its children"
            ),
        }
        let mut vars = HashMap::new();
        for (key, value) in e.variables.pairs().into_iter().chain(e.data.pairs()) {
            anyhow::ensure!(
                !value.contains("${[") && (e.parent_model.is_none() || !value.contains("{{")),
                "Nested Yaak variable expressions are not supported"
            );
            anyhow::ensure!(
                vars.insert(key, value).is_none(),
                "Duplicate Yaak variable within one environment"
            );
        }
        own.push(vars);
    }
    let mut environments = Vec::new();
    let mut budget = super::MAX_IMPORT_BYTES as usize;
    for (i, e) in resources.environments.iter().enumerate() {
        let mut variables = HashMap::new();
        let parent = if e.parent_model.as_deref() == Some("environment") {
            Some(base.filter(|&p| resources.environments[p].id == e.parent_id)
                .context("Missing or unsupported Yaak parent environment; export the workspace base too")?)
        } else {
            None
        };
        for vars in parent
            .into_iter()
            .chain(std::iter::once(i))
            .map(|n| &own[n])
        {
            for (k, v) in vars {
                budget = budget
                    .checked_sub(k.len() + v.len() + 32)
                    .context("Expanded Yaak environments exceed import limit")?;
                variables.insert(k.clone(), v.clone());
            }
        }
        if !variables.is_empty() {
            environments.push(ImportedEnvironment {
                name: if e.name.trim().is_empty() {
                    "Yaak Environment".into()
                } else {
                    e.name.clone()
                },
                variables,
            });
        }
    }
    Ok(environments)
}

fn contains_marker(v: &serde_json::Value, marker: &str) -> bool {
    use serde_json::Value::*;
    match v {
        String(s) => s.contains(marker),
        Array(a) => a.iter().any(|v| contains_marker(v, marker)),
        Object(o) => o.values().any(|v| contains_marker(v, marker)),
        _ => false,
    }
}

fn translate_tokens(text: &mut String) -> Result<bool> {
    if !text.contains("${[") {
        return Ok(false);
    }
    anyhow::ensure!(
        !text.contains("{{"),
        "Mixed Yaak and Raquet template syntax is not supported"
    );
    let mut rest = text.as_str();
    let mut output = String::with_capacity(text.len());
    while let Some((before, tail)) = rest.split_once("${[") {
        let (expr, after) = tail
            .split_once("]}")
            .context("Unterminated Yaak variable")?;
        let name = expr.trim();
        anyhow::ensure!(!before.ends_with('\\') && name.starts_with(|c:char| c.is_ascii_alphabetic() || c == '_') &&
            name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
            "Only simple Yaak variable names are supported; plugin or computed expressions cannot be imported");
        output.push_str(before);
        output.push_str("{{");
        output.push_str(name);
        output.push_str("}}");
        rest = after;
    }
    output.push_str(rest);
    *text = output;
    Ok(true)
}

fn unsupported_warnings(resources: &YaakResources) -> Vec<String> {
    let mut warnings = Vec::new();
    for request in &resources.http_requests {
        let auth = request.authentication.as_ref().or(request.auth.as_ref());
        if let Some(auth_type) = auth
            .and_then(|auth| field_value(auth, &["type", "authenticationType", "kind"]))
            .or_else(|| request.authentication_type.clone())
            .map(|value| value.to_ascii_lowercase())
            .filter(|auth_type| {
                !matches!(
                    auth_type.as_str(),
                    "none"
                        | "noauth"
                        | "bearer"
                        | "bearer_token"
                        | "basic"
                        | "basic_auth"
                        | "apikey"
                        | "api_key"
                )
            })
        {
            warnings.push(format!(
                "Skipped unsupported Yaak auth type '{}' in request '{}'",
                auth_type, request.name
            ));
        }
    }
    warnings
}

fn to_saved_request(
    mut request: YaakHttpRequest,
    folder_by_id: &HashMap<&str, &YaakFolder>,
    folder_run_rank: Option<usize>,
    path_budget: &mut usize,
) -> Result<SavedRequest> {
    anyhow::ensure!(
        !request.name.contains('/'),
        "Ambiguous slash in Yaak request name; rename it before exporting"
    );
    let mut require_resolved_variables = translate_tokens(&mut request.url)?;
    for h in &mut request.headers {
        anyhow::ensure!(
            !h.name.contains("${["),
            "Templated Yaak header names are not supported"
        );
        require_resolved_variables |= translate_tokens(&mut h.value)?;
    }
    if let Some(text) = request.body.as_mut().and_then(|b| b.text.as_mut()) {
        require_resolved_variables |= translate_tokens(text)?;
    }
    if let Some(kind @ ("application/x-www-form-urlencoded" | "multipart/form-data")) =
        request.body_type.as_deref()
    {
        // The structured-body sender supplies its encoding's Content-Type.
        // Native Yaak can send headerless forms; do not silently change those.
        anyhow::ensure!(request.headers.iter().any(|header|
            header.enabled != Some(false)
                && header.name.eq_ignore_ascii_case("content-type")
                && header.value.split(';').next().is_some_and(|value| value.trim().eq_ignore_ascii_case(kind))),
            "Native Yaak form bodies require an enabled matching Content-Type header; headerless or overridden form encoding is not supported"
        );
    }
    let mut segments = Vec::new();
    let mut folder_id = request.folder_id.as_deref();

    while let Some(id) = folder_id {
        let Some(folder) = folder_by_id.get(id).copied() else {
            break;
        };

        *path_budget = path_budget
            .checked_sub(folder.name.len() + 1)
            .context("Expanded Yaak folder paths exceed import limit")?;
        segments.push(folder.name.as_str());
        folder_id = folder.parent_id.as_deref();
    }

    segments.reverse();
    segments.push(&request.name);

    let mut url = request.url;
    append_query_parameters(&mut url, &key_value_pairs(&request.parameters));
    append_query_parameters(&mut url, &key_value_pairs(&request.url_parameters));
    let disabled_headers = request
        .headers
        .iter()
        .filter(|h| h.enabled == Some(false))
        .map(|h| h.name.clone())
        .chain(
            request
                .authentication
                .as_ref()
                .or(request.auth.as_ref())
                .and_then(|auth| auth.get("type"))
                .and_then(|v| v.as_str())
                .or(request.authentication_type.as_deref())
                .filter(|kind| matches!(*kind, "none" | "noauth"))
                .map(|_| "Authorization".to_string()),
        )
        .collect();
    let mut headers = request
        .headers
        .into_iter()
        .filter(|header| !header.name.trim().is_empty())
        .map(|header| (header.name, header.value))
        .collect();
    append_cookie_header(&mut headers, &key_value_pairs(&request.cookies));
    let auth = request.authentication.as_ref().or(request.auth.as_ref());
    apply_auth(
        auth,
        request.authentication_type.as_deref(),
        &mut headers,
        &mut url,
    );
    let (body, body_kind) = request
        .body
        .map(|body| request_body(body, request.body_type, &mut headers))
        .transpose()?
        .unwrap_or((None, None));

    Ok(SavedRequest {
        name: segments.join("/"),
        request: Request {
            // A 16 MiB import cannot contain u32::MAX separate folders.
            folder_run_rank: folder_run_rank
                .map(|n| u32::try_from(n + 1))
                .transpose()?
                .and_then(std::num::NonZeroU32::new),
            require_resolved_variables,
            encode_url_parameters: false,
            exact_headers: false,
            disabled_headers,
            method: request.method.to_ascii_uppercase(),
            url,
            headers,
            body,
            body_kind,
        },
    })
}

fn request_body(
    body: YaakBody,
    body_type: Option<String>,
    headers: &mut HashMap<String, String>,
) -> Result<(Option<String>, Option<RequestBodyKind>)> {
    if let (Some(kind), Some(mime)) = (&body_type, &body.mime_type) {
        anyhow::ensure!(kind == mime, "Conflicting Yaak bodyType and body mimeType");
    }
    let content_type = body_type.or(body.mime_type);
    anyhow::ensure!(
        content_type.as_deref().is_none_or(|kind| !matches!(
            kind,
            "binary" | "application/octet-stream" | "graphql" | "application/graphql"
        )),
        "Unsupported Yaak body type; use explicit text, JSON, or text-only form fields"
    );
    let form = if body.form.is_empty() {
        body.form_data
    } else {
        body.form
    };
    if !form.is_empty() {
        let pairs = key_value_pairs(&form);
        if pairs.is_empty() {
            return Ok((None, None));
        }
        let content_type =
            content_type.unwrap_or_else(|| "application/x-www-form-urlencoded".to_string());
        anyhow::ensure!(
            matches!(
                content_type.as_str(),
                "application/x-www-form-urlencoded" | "multipart/form-data"
            ),
            "Unsupported Yaak form body type: {content_type}"
        );
        insert_header_if_missing(headers, "Content-Type", content_type.clone());
        if content_type == "multipart/form-data" {
            let parts = pairs
                .iter()
                .map(|(name, value)| crate::models::MultipartPart::Text {
                    name: name.clone(),
                    value: value.clone(),
                })
                .collect();
            return Ok((
                Some(form_encode_pairs(&pairs)),
                Some(RequestBodyKind::Multipart { parts }),
            ));
        }
        let fields = pairs
            .iter()
            .map(|(name, value)| crate::models::FormField {
                name: name.clone(),
                value: value.clone(),
            })
            .collect();
        return Ok((
            Some(form_encode_pairs(&pairs)),
            Some(RequestBodyKind::FormUrlEncoded { fields }),
        ));
    }

    if let Some(graphql) = body.graphql {
        insert_header_if_missing(headers, "Content-Type", "application/json".to_string());
        let graphql_body = graphql_body_from_value(graphql);
        return Ok((
            Some(encode_graphql_body(&graphql_body)),
            Some(RequestBodyKind::Graphql(graphql_body)),
        ));
    }

    // In a native Yaak export bodyType selects the editor/encoding; it does not
    // synthesize a Content-Type header for raw text. Preserve explicit headers.
    Ok((body.text, None))
}

fn graphql_body_from_value(value: serde_json::Value) -> crate::models::GraphQlBody {
    if let Some(query) = value.as_str() {
        return crate::models::GraphQlBody {
            query: query.to_string(),
            variables: None,
            operation_name: None,
        };
    }

    crate::models::GraphQlBody {
        query: field_value(&value, &["query"]).unwrap_or_default(),
        variables: value
            .get("variables")
            .map(|variables| {
                variables
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| variables.to_string())
            })
            .filter(|value| !value.trim().is_empty()),
        operation_name: field_value(&value, &["operationName", "operation_name"]),
    }
}

fn key_value_pairs(items: &[YaakKeyValue]) -> Vec<(String, String)> {
    items
        .iter()
        .filter(|item| item.enabled.unwrap_or(true) && !item.name.trim().is_empty())
        .map(|item| (item.name.clone(), item.value.clone()))
        .collect()
}

fn apply_auth(
    auth: Option<&serde_json::Value>,
    auth_type: Option<&str>,
    headers: &mut HashMap<String, String>,
    url: &mut String,
) {
    if auth.is_none() && auth_type.is_none() {
        return;
    }
    let auth_type = auth
        .and_then(|auth| field_value(auth, &["type", "authenticationType", "kind"]))
        .or_else(|| auth_type.map(str::to_string))
        .unwrap_or_default()
        .to_ascii_lowercase();

    match auth_type.as_str() {
        "bearer" | "bearer_token" => {
            if let Some(token) =
                auth.and_then(|auth| field_value(auth, &["token", "bearerToken", "accessToken"]))
            {
                insert_header_if_missing(headers, "Authorization", format!("Bearer {}", token));
            }
        }
        "basic" | "basic_auth" => {
            let username = auth
                .and_then(|auth| field_value(auth, &["username", "user"]))
                .unwrap_or_default();
            let password = auth
                .and_then(|auth| field_value(auth, &["password", "pass"]))
                .unwrap_or_default();
            if !username.is_empty() || !password.is_empty() {
                insert_header_if_missing(
                    headers,
                    "Authorization",
                    format!(
                        "Basic {}",
                        base64_encode(&format!("{}:{}", username, password))
                    ),
                );
            }
        }
        "apikey" | "api_key" => {
            let key = auth
                .and_then(|auth| field_value(auth, &["key", "name"]))
                .unwrap_or_default();
            let value = auth
                .and_then(|auth| field_value(auth, &["value", "token"]))
                .unwrap_or_default();
            let placement = auth
                .and_then(|auth| field_value(auth, &["in", "addTo", "placement"]))
                .unwrap_or_else(|| "header".to_string())
                .to_ascii_lowercase();
            if key.is_empty() {
                return;
            }
            if placement == "query" || placement == "queryparams" {
                append_query_parameter(url, &key, &value);
            } else {
                insert_header_if_missing(headers, &key, value);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_yaak_export_resources() {
        let json = r#"
{
  "resources": {
    "workspaces": [{ "id": "wrk_1", "model": "workspace", "name": "Yaak API" }],
    "folders": [{ "id": "fld_1", "model": "folder", "name": "Users" }],
    "httpRequests": [
      {
        "id": "req_1",
        "model": "http_request",
        "workspaceId": "wrk_1",
        "folderId": "fld_1",
        "name": "List Users",
        "method": "GET",
        "url": "https://example.com/users",
        "headers": [{ "enabled": true, "name": "Accept", "value": "application/json" }]
      }
    ]
  }
}
        "#;

        let collection = parse_from_str(json).expect("export should parse");
        assert_eq!(collection.info.name, "Yaak API");
        assert_eq!(collection.requests.len(), 1);

        let request = match &collection.requests[0] {
            CollectionItem::Request(request) => request,
            CollectionItem::Folder(_) => panic!("expected request item"),
        };

        assert_eq!(request.name, "Users/List Users");
        assert_eq!(request.request.method, "GET");
        assert_eq!(request.request.url, "https://example.com/users");
        assert_eq!(
            request.request.headers.get("Accept"),
            Some(&"application/json".to_string())
        );
    }
}
