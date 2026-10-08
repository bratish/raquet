use crate::data::importers::common::{
    append_cookie_header, append_query_parameter, append_query_parameters, apply_variables,
    base64_encode, encode_graphql_body, field_value, form_encode_pairs, insert_header_if_missing,
};
use crate::data::importers::{ImportBundle, ImportedEnvironment};
use crate::models::collection::{
    Collection, CollectionInfo, CollectionItem, Request, RequestBodyKind, SavedRequest,
};
use anyhow::{Context, Result};
use jiff::Timestamp;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Deserialize)]
struct InsomniaExport {
    #[serde(default)]
    resources: Vec<InsomniaResource>,
}

#[derive(Debug, Deserialize)]
struct InsomniaResource {
    #[serde(rename = "_id")]
    id: String,
    #[serde(rename = "_type")]
    resource_type: String,
    #[serde(default, rename = "parentId")]
    parent_id: Option<String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    headers: Vec<InsomniaHeader>,
    #[serde(default)]
    body: Option<InsomniaBody>,
    #[serde(default)]
    data: HashMap<String, serde_json::Value>,
    #[serde(default)]
    authentication: Option<serde_json::Value>,
    #[serde(default)]
    parameters: Vec<InsomniaParameter>,
    #[serde(default)]
    cookies: Vec<InsomniaCookie>,
}

#[derive(Debug, Deserialize)]
struct InsomniaHeader {
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    disabled: bool,
}

#[derive(Debug, Deserialize)]
struct InsomniaBody {
    #[serde(default)]
    text: Option<String>,
    #[serde(default, rename = "mimeType")]
    mime_type: Option<String>,
    #[serde(default)]
    params: Vec<InsomniaParameter>,
}

#[derive(Debug, Deserialize)]
struct InsomniaParameter {
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    disabled: bool,
}

#[derive(Debug, Deserialize)]
struct InsomniaCookie {
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    disabled: bool,
}

pub fn import_from_file(path: &Path) -> Result<Collection> {
    Ok(import_bundle_from_file(path)?.collection)
}

pub fn import_bundle_from_file(path: &Path) -> Result<ImportBundle> {
    let content = super::read_import_file(path)
        .with_context(|| format!("Failed to read Insomnia export file: {}", path.display()))?;
    parse_bundle_from_str(&content)
}

pub fn parse_from_str(content: &str) -> Result<Collection> {
    Ok(parse_bundle_from_str(content)?.collection)
}

pub fn parse_bundle_from_str(content: &str) -> Result<ImportBundle> {
    let export: InsomniaExport =
        serde_json::from_str(content).context("Invalid Insomnia export JSON")?;
    anyhow::ensure!(
        export.resources.iter().filter(|r| r.resource_type == "environment" && !r.data.is_empty()).count() <= 1,
        "Multiple Insomnia environments require an explicit selection; export one environment at a time"
    );
    for resource in &export.resources {
        if resource.resource_type != "request" {
            anyhow::ensure!(
                resource.authentication.as_ref().is_none_or(|auth| auth.is_null() || auth.as_object().is_some_and(|map| map.is_empty()))
                    && resource.headers.is_empty(),
                "Inherited Insomnia authentication/headers are not supported; make them explicit on requests"
            );
        }
    }
    super::validate_parent_links(
        export
            .resources
            .iter()
            .map(|r| (r.id.as_str(), r.parent_id.as_deref())),
    )?;
    Ok(to_bundle(export))
}

fn to_bundle(export: InsomniaExport) -> ImportBundle {
    let environments = collect_imported_environments(&export.resources);
    let warnings = unsupported_warnings(&export.resources);
    let collection = to_collection(export);
    ImportBundle {
        collection,
        environments,
        cookies: Vec::new(),
        warnings,
    }
}

fn to_collection(export: InsomniaExport) -> Collection {
    let variables = collect_variables(&export.resources);
    let resource_by_id: HashMap<&str, &InsomniaResource> = export
        .resources
        .iter()
        .map(|resource| (resource.id.as_str(), resource))
        .collect();

    let requests = export
        .resources
        .iter()
        .filter(|resource| resource.resource_type == "request")
        .map(|resource| {
            CollectionItem::Request(to_saved_request(resource, &resource_by_id, &variables))
        })
        .collect();

    Collection {
        info: CollectionInfo {
            name: collection_name(&export.resources),
            description: "Imported from Insomnia".to_string(),
            created_at: Timestamp::now(),
        },
        requests,
    }
}

fn collection_name(resources: &[InsomniaResource]) -> String {
    resources
        .iter()
        .find(|resource| resource.resource_type == "workspace" && !resource.name.trim().is_empty())
        .map(|resource| resource.name.clone())
        .unwrap_or_else(|| "Insomnia Import".to_string())
}

fn collect_variables(resources: &[InsomniaResource]) -> HashMap<String, String> {
    let mut variables = HashMap::new();

    for resource in resources
        .iter()
        .filter(|resource| resource.resource_type == "environment")
    {
        for (key, value) in &resource.data {
            if let Some(value) = variable_value(value) {
                variables.insert(key.clone(), value);
            }
        }
    }

    variables
}

fn collect_imported_environments(resources: &[InsomniaResource]) -> Vec<ImportedEnvironment> {
    resources
        .iter()
        .filter(|resource| resource.resource_type == "environment")
        .filter_map(|resource| {
            let variables: HashMap<String, String> = resource
                .data
                .iter()
                .filter_map(|(key, value)| variable_value(value).map(|value| (key.clone(), value)))
                .collect();

            if variables.is_empty() {
                return None;
            }

            Some(ImportedEnvironment {
                name: if resource.name.trim().is_empty() {
                    "Insomnia Environment".to_string()
                } else {
                    resource.name.clone()
                },
                variables,
            })
        })
        .collect()
}

fn variable_value(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(value) => Some(value.clone()),
        serde_json::Value::Number(value) => Some(value.to_string()),
        serde_json::Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

fn unsupported_warnings(resources: &[InsomniaResource]) -> Vec<String> {
    let mut warnings = Vec::new();
    for resource in resources
        .iter()
        .filter(|resource| resource.resource_type == "request")
    {
        if let Some(auth_type) = resource
            .authentication
            .as_ref()
            .and_then(|auth| field_value(auth, &["type", "authenticationType"]))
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
                "Skipped unsupported Insomnia auth type '{}' in request '{}'",
                auth_type, resource.name
            ));
        }
    }
    warnings
}

fn to_saved_request(
    resource: &InsomniaResource,
    resource_by_id: &HashMap<&str, &InsomniaResource>,
    variables: &HashMap<String, String>,
) -> SavedRequest {
    let name = request_name(resource, resource_by_id);
    let method = resource
        .method
        .clone()
        .unwrap_or_else(|| "GET".to_string())
        .to_uppercase();
    let mut url = apply_variables(resource.url.as_deref().unwrap_or_default(), variables, true);
    append_query_parameters(
        &mut url,
        &parameters_to_pairs(&resource.parameters, variables),
    );

    let mut headers = resource
        .headers
        .iter()
        .filter(|header| !header.name.trim().is_empty())
        .map(|header| {
            (
                header.name.clone(),
                apply_variables(&header.value, variables, true),
            )
        })
        .collect();

    let (body, body_kind) = resource
        .body
        .as_ref()
        .map(|body| request_body(body, &mut headers, variables))
        .unwrap_or((None, None));

    append_cookie_header(
        &mut headers,
        &resource
            .cookies
            .iter()
            .filter(|cookie| !cookie.disabled && !cookie.name.trim().is_empty())
            .map(|cookie| {
                (
                    apply_variables(&cookie.name, variables, true),
                    apply_variables(&cookie.value, variables, true),
                )
            })
            .collect::<Vec<_>>(),
    );

    apply_auth(
        resource.authentication.as_ref(),
        &mut headers,
        &mut url,
        variables,
    );

    SavedRequest {
        name,
        request: Request {
            exact_headers: false,
            require_resolved_variables: false,
            encode_url_parameters: false,
            folder_run_rank: None,
            disabled_headers: resource
                .headers
                .iter()
                .filter(|header| header.disabled)
                .map(|header| header.name.clone())
                .chain(
                    resource
                        .authentication
                        .as_ref()
                        .and_then(|auth| auth.get("type"))
                        .and_then(|v| v.as_str())
                        .filter(|kind| matches!(*kind, "none" | "noauth"))
                        .map(|_| "Authorization".to_string()),
                )
                .collect(),
            method,
            url,
            headers,
            body,
            body_kind,
        },
    }
}

fn apply_auth(
    auth: Option<&serde_json::Value>,
    headers: &mut HashMap<String, String>,
    url: &mut String,
    variables: &HashMap<String, String>,
) {
    let Some(auth) = auth else {
        return;
    };
    let auth_type = field_value(auth, &["type", "authenticationType"])
        .unwrap_or_default()
        .to_ascii_lowercase();

    match auth_type.as_str() {
        "bearer" | "bearer_token" => {
            if let Some(token) = field_value(auth, &["token", "bearerToken", "accessToken"]) {
                insert_header_if_missing(
                    headers,
                    "Authorization",
                    format!("Bearer {}", apply_variables(&token, variables, true)),
                );
            }
        }
        "basic" | "basic_auth" => {
            let username = field_value(auth, &["username", "user"])
                .map(|value| apply_variables(&value, variables, true))
                .unwrap_or_default();
            let password = field_value(auth, &["password", "pass"])
                .map(|value| apply_variables(&value, variables, true))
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
            let key = field_value(auth, &["key", "name"]).unwrap_or_default();
            let value = field_value(auth, &["value", "token"])
                .map(|value| apply_variables(&value, variables, true))
                .unwrap_or_default();
            let placement = field_value(auth, &["in", "addTo", "placement"])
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

fn request_body(
    body: &InsomniaBody,
    headers: &mut HashMap<String, String>,
    variables: &HashMap<String, String>,
) -> (Option<String>, Option<RequestBodyKind>) {
    if !body.params.is_empty() {
        let pairs = parameters_to_pairs(&body.params, variables);
        if pairs.is_empty() {
            return (None, None);
        }
        let content_type = body
            .mime_type
            .clone()
            .unwrap_or_else(|| "application/x-www-form-urlencoded".to_string());
        insert_header_if_missing(headers, "Content-Type", content_type.clone());
        if content_type == "multipart/form-data" {
            let parts = pairs
                .iter()
                .map(|(name, value)| crate::models::MultipartPart::Text {
                    name: name.clone(),
                    value: value.clone(),
                })
                .collect();
            return (
                Some(form_encode_pairs(&pairs)),
                Some(RequestBodyKind::Multipart { parts }),
            );
        }
        let fields = pairs
            .iter()
            .map(|(name, value)| crate::models::FormField {
                name: name.clone(),
                value: value.clone(),
            })
            .collect();
        return (
            Some(form_encode_pairs(&pairs)),
            Some(RequestBodyKind::FormUrlEncoded { fields }),
        );
    }

    let text = body
        .text
        .as_ref()
        .map(|body| apply_variables(body, variables, true));
    if body.mime_type.as_deref() == Some("application/graphql") {
        if let Some(query) = text {
            insert_header_if_missing(headers, "Content-Type", "application/json".to_string());
            let graphql = crate::models::GraphQlBody {
                query,
                variables: None,
                operation_name: None,
            };
            return (
                Some(encode_graphql_body(&graphql)),
                Some(RequestBodyKind::Graphql(graphql)),
            );
        }
    }
    (text, None)
}

fn parameters_to_pairs(
    parameters: &[InsomniaParameter],
    variables: &HashMap<String, String>,
) -> Vec<(String, String)> {
    parameters
        .iter()
        .filter(|parameter| !parameter.disabled && !parameter.name.trim().is_empty())
        .map(|parameter| {
            (
                apply_variables(&parameter.name, variables, true),
                apply_variables(&parameter.value, variables, true),
            )
        })
        .collect()
}

fn request_name(
    resource: &InsomniaResource,
    resource_by_id: &HashMap<&str, &InsomniaResource>,
) -> String {
    let mut segments = Vec::new();
    let mut parent_id = resource.parent_id.as_deref();

    while let Some(id) = parent_id {
        let Some(parent) = resource_by_id.get(id).copied() else {
            break;
        };

        if parent.resource_type == "request_group" && !parent.name.trim().is_empty() {
            segments.push(parent.name.clone());
        }

        parent_id = parent.parent_id.as_deref();
    }

    segments.reverse();
    segments.push(resource.name.clone());
    segments.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_insomnia_export_and_flattens_request_groups() {
        let json = r#"
{
  "_type": "export",
  "__export_format": 4,
  "resources": [
    { "_id": "wrk_1", "_type": "workspace", "name": "Insomnia API" },
    {
      "_id": "env_1",
      "_type": "environment",
      "parentId": "wrk_1",
      "name": "Base Environment",
      "data": { "base_url": "https://example.com", "token": "abc123" }
    },
    { "_id": "grp_1", "_type": "request_group", "parentId": "wrk_1", "name": "Users" },
    {
      "_id": "req_1",
      "_type": "request",
      "parentId": "grp_1",
      "name": "List Users",
      "method": "GET",
      "url": "{{ _.base_url }}/users",
      "headers": [{ "name": "Authorization", "value": "Bearer {{ token }}" }]
    }
  ]
}
        "#;

        let collection = parse_from_str(json).expect("export should parse");
        assert_eq!(collection.info.name, "Insomnia API");
        assert_eq!(collection.requests.len(), 1);

        let request = match &collection.requests[0] {
            CollectionItem::Request(request) => request,
            CollectionItem::Folder(_) => panic!("expected request item"),
        };

        assert_eq!(request.name, "Users/List Users");
        assert_eq!(request.request.method, "GET");
        assert_eq!(request.request.url, "https://example.com/users");
        assert_eq!(
            request.request.headers.get("Authorization"),
            Some(&"Bearer abc123".to_string())
        );
    }
}
