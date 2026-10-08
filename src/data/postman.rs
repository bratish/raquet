use crate::app::HttpMethod;
use crate::models::collection::{
    Collection, CollectionInfo, CollectionItem, FormField, GraphQlBody, MultipartPart, Request,
    RequestBodyKind, SavedRequest,
};
use anyhow::{bail, ensure, Context, Result};
use base64::Engine;
use jiff::Timestamp;
use serde_json::{json, Value};
use std::{collections::HashMap, path::Path};

pub fn import_from_file(path: &Path) -> Result<Collection> {
    let content = crate::data::importers::read_import_file(path)
        .with_context(|| format!("Read Postman collection {}", path.display()))?;
    parse_from_str(&content)
}

pub fn parse_from_str(content: &str) -> Result<Collection> {
    let value: Value = serde_json::from_str(content).context("Invalid Postman collection JSON")?;
    let name = value
        .pointer("/info/name")
        .and_then(Value::as_str)
        .filter(|name| !name.trim().is_empty())
        .context("Missing Postman collection name")?;
    let items = value
        .get("item")
        .and_then(Value::as_array)
        .context("Expected a Postman v2 collection with an item array")?;
    check_unsupported(&value).context("Collection settings")?;
    let variables = read_variables(value.get("variable"))?;
    let mut requests = Vec::new();
    flatten_items(
        items,
        "",
        &variables,
        value.get("auth"),
        value.get("cookie"),
        &mut requests,
    )?;
    let description = value.pointer("/info/description");
    Ok(Collection {
        info: CollectionInfo {
            name: name.to_string(),
            description: description
                .and_then(Value::as_str)
                .or_else(|| {
                    description
                        .and_then(|value| value.get("content"))
                        .and_then(Value::as_str)
                })
                .unwrap_or("")
                .to_string(),
            created_at: Timestamp::now(),
        },
        requests,
    })
}

fn scalar(value: &Value) -> Result<String> {
    match value {
        Value::String(value) => Ok(value.clone()),
        Value::Null => Ok(String::new()),
        Value::Bool(_) | Value::Number(_) => Ok(value.to_string()),
        _ => bail!("Expected a string, number, or boolean variable"),
    }
}

pub(crate) fn read_variables(value: Option<&Value>) -> Result<HashMap<String, String>> {
    let mut variables = HashMap::new();
    if let Some(value) = value {
        for variable in value.as_array().context("Variables must be an array")? {
            if variable.get("disabled").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let key = variable
                .get("key")
                .and_then(Value::as_str)
                .context("Variable has no key")?;
            if let Some(value) = variable.get("value") {
                variables.insert(key.to_string(), scalar(value)?);
            }
        }
    }
    Ok(variables)
}

fn check_unsupported(value: &Value) -> Result<()> {
    if let Some(events) = value.get("event").and_then(Value::as_array) {
        for event in events {
            if event.get("disabled").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            if let Some(script) = event.get("script") {
                let exec = script.get("exec");
                let has_code = match exec {
                    Some(Value::String(code)) => !code.trim().is_empty(),
                    Some(Value::Array(lines)) => lines
                        .iter()
                        .any(|line| line.as_str().is_some_and(|line| !line.trim().is_empty())),
                    Some(Value::Null) | None => false,
                    _ => true,
                };
                ensure!(
                    !has_code && script.get("src").is_none(),
                    "Postman scripts and tests are not supported; remove them before importing"
                );
            }
        }
    }
    for key in ["protocolProfileBehavior", "proxy", "certificate"] {
        if let Some(setting) = value.get(key) {
            ensure!(
                setting.is_null() || setting.as_object().is_some_and(|map| map.is_empty()),
                "Postman {key} settings are not supported"
            );
        }
    }
    Ok(())
}

fn flatten_items(
    items: &[Value],
    prefix: &str,
    variables: &HashMap<String, String>,
    inherited_auth: Option<&Value>,
    inherited_cookies: Option<&Value>,
    output: &mut Vec<CollectionItem>,
) -> Result<()> {
    for item in items {
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .context("Collection item has no name")?;
        let name = if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}/{name}")
        };
        check_unsupported(item).with_context(|| name.clone())?;
        let mut scoped = variables.clone();
        scoped.extend(read_variables(item.get("variable"))?);
        let auth = item
            .get("auth")
            .filter(|value| !value.is_null())
            .or(inherited_auth);
        let cookies = item.get("cookie").or(inherited_cookies);
        if let Some(request) = item.get("request") {
            let request = if let Some(url) = request.as_str() {
                json!({"method": "GET", "url": url})
            } else {
                request.clone()
            };
            output.push(CollectionItem::Request(
                to_saved_request(&name, &request, &scoped, auth, cookies)
                    .with_context(|| format!("Request '{name}'"))?,
            ));
        }
        if let Some(children) = item.get("item") {
            flatten_items(
                children
                    .as_array()
                    .context("Folder item must be an array")?,
                &name,
                &scoped,
                auth,
                cookies,
                output,
            )?;
        }
    }
    Ok(())
}

fn to_saved_request(
    name: &str,
    request: &Value,
    variables: &HashMap<String, String>,
    inherited_auth: Option<&Value>,
    inherited_cookies: Option<&Value>,
) -> Result<SavedRequest> {
    check_unsupported(request)?;
    let method = request
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("GET")
        .to_uppercase();
    ensure!(
        HttpMethod::parse(&method).is_some(),
        "Unsupported HTTP method: {method}"
    );
    let mut url = extract_url(
        request.get("url").context("Missing request URL")?,
        variables,
    )?;
    let mut headers = HashMap::new();
    let mut disabled_headers = Vec::new();
    if let Some(list) = request.get("header") {
        for header in list.as_array().context("Headers must be an array")? {
            let key = header
                .get("key")
                .and_then(Value::as_str)
                .context("Header has no key")?;
            if key.trim().is_empty() {
                continue;
            }
            if header.get("disabled").and_then(Value::as_bool) == Some(true) {
                disabled_headers.push(key.to_string());
            }
            ensure!(
                !headers
                    .keys()
                    .any(|existing: &String| existing.eq_ignore_ascii_case(key)),
                "Duplicate header '{key}' cannot be represented"
            );
            let value = header
                .get("value")
                .map(scalar)
                .transpose()?
                .unwrap_or_default();
            headers.insert(key.to_string(), apply_variables(&value, variables));
        }
    }

    let mut body = None;
    let mut body_kind = None;
    if let Some(value) = request.get("body").filter(|value| !value.is_null()) {
        if value.get("disabled").and_then(Value::as_bool) != Some(true) {
            let mode = value.get("mode").and_then(Value::as_str).unwrap_or("raw");
            if mode == "raw" {
                body = value
                    .get("raw")
                    .and_then(Value::as_str)
                    .map(|raw| apply_variables(raw, variables));
            } else {
                let (display, kind, content_type) = structured_body(value, mode, variables)?;
                body = Some(display);
                body_kind = Some(kind);
                headers.retain(|key, _| !key.eq_ignore_ascii_case("content-type"));
                headers.insert("Content-Type".to_string(), content_type.to_string());
            }
            if body.as_ref().is_some_and(|body| !body.is_empty())
                && !headers
                    .keys()
                    .any(|key| key.eq_ignore_ascii_case("content-type"))
                && !disabled_headers
                    .iter()
                    .any(|key| key.eq_ignore_ascii_case("content-type"))
            {
                let language = value
                    .pointer("/options/raw/language")
                    .and_then(Value::as_str);
                let content_type = match language {
                    Some("json") => "application/json",
                    Some("xml") => "application/xml",
                    Some("html") => "text/html",
                    _ if body
                        .as_ref()
                        .is_some_and(|body| serde_json::from_str::<Value>(body).is_ok()) =>
                    {
                        "application/json"
                    }
                    _ => "text/plain",
                };
                headers.insert("Content-Type".to_string(), content_type.to_string());
            }
        }
    }

    let auth = request
        .get("auth")
        .filter(|value| !value.is_null())
        .or(inherited_auth);
    if let Some(auth) = auth {
        let kind = auth
            .get("type")
            .and_then(Value::as_str)
            .context("Auth has no type")?;
        let attributes = auth.get(kind).and_then(Value::as_array);
        let attribute = |key: &str| -> Result<String> {
            let value = attributes
                .and_then(|attrs| {
                    attrs
                        .iter()
                        .find(|attr| attr.get("key").and_then(Value::as_str) == Some(key))
                })
                .and_then(|attr| attr.get("value"))
                .with_context(|| format!("Missing {kind} auth attribute: {key}"))?;
            Ok(apply_variables(&scalar(value)?, variables))
        };
        let authorization = match kind {
            "noauth" => None,
            "bearer" => Some(format!("Bearer {}", attribute("token")?)),
            "basic" => {
                let username = attribute("username")?;
                let password = attribute("password")?;
                ensure!(
                    !username.contains("{{") && !password.contains("{{"),
                    "Basic auth variables must have collection values before import"
                );
                Some(format!(
                    "Basic {}",
                    base64::engine::general_purpose::STANDARD
                        .encode(format!("{username}:{password}"))
                ))
            }
            "apikey" => {
                let key = attribute("key")?;
                let value = attribute("value")?;
                match attribute("in")?.as_str() {
                    "header" => {
                        headers.retain(|existing, _| !existing.eq_ignore_ascii_case(&key));
                        headers.insert(key, value);
                    }
                    "query" => {
                        ensure!(
                            !key.contains("{{") && !value.contains("{{"),
                            "API key query variables must have collection values before import"
                        );
                        crate::data::importers::common::append_query_parameter(
                            &mut url, &key, &value,
                        );
                    }
                    other => bail!("Unsupported API key location: {other}"),
                }
                None
            }
            _ => bail!("Postman auth type '{kind}' is not supported; use an Authorization header"),
        };
        if let Some(authorization) = authorization {
            headers.retain(|key, _| !key.eq_ignore_ascii_case("authorization"));
            disabled_headers.retain(|key| !key.eq_ignore_ascii_case("authorization"));
            headers.insert("Authorization".to_string(), authorization);
        } else if !headers
            .keys()
            .any(|key| key.eq_ignore_ascii_case("authorization"))
        {
            disabled_headers.push("Authorization".to_string());
        }
    }
    if let Some(cookies) = request.get("cookie").or(inherited_cookies) {
        let pairs = cookies
            .as_array()
            .context("Cookies must be an array")?
            .iter()
            .filter(|cookie| cookie.get("disabled").and_then(Value::as_bool) != Some(true))
            .map(|cookie| {
                let name = cookie
                    .get("name")
                    .or_else(|| cookie.get("key"))
                    .and_then(Value::as_str)
                    .context("Cookie has no name")?;
                let value = cookie
                    .get("value")
                    .map(scalar)
                    .transpose()?
                    .unwrap_or_default();
                Ok((
                    apply_variables(name, variables),
                    apply_variables(&value, variables),
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        crate::data::importers::common::append_cookie_header(&mut headers, &pairs);
    }
    if !headers.keys().any(|key| key.eq_ignore_ascii_case("accept"))
        && !disabled_headers
            .iter()
            .any(|key| key.eq_ignore_ascii_case("accept"))
    {
        headers.insert("Accept".to_string(), "*/*".to_string());
    }
    Ok(SavedRequest {
        name: name.to_string(),
        request: Request {
            exact_headers: false,
            require_resolved_variables: false,
            encode_url_parameters: false,
            folder_run_rank: None,
            method,
            url,
            headers,
            disabled_headers,
            body,
            body_kind,
        },
    })
}

pub(crate) fn extract_url(value: &Value, variables: &HashMap<String, String>) -> Result<String> {
    let mut url = if let Some(raw) = value
        .as_str()
        .or_else(|| value.get("raw").and_then(Value::as_str))
        .filter(|url| !url.is_empty())
    {
        raw.to_string()
    } else {
        let join_parts = |value: Option<&Value>, separator: &str| -> Result<String> {
            match value {
                Some(Value::String(text)) => Ok(text.clone()),
                Some(Value::Array(parts)) => parts
                    .iter()
                    .map(|part| part.as_str().context("URL component must be a string"))
                    .collect::<Result<Vec<_>>>()
                    .map(|parts| parts.join(separator)),
                None => Ok(String::new()),
                _ => bail!("Invalid structured URL component"),
            }
        };
        let protocol = value
            .get("protocol")
            .and_then(Value::as_str)
            .unwrap_or("https");
        let host = join_parts(value.get("host"), ".")?;
        ensure!(!host.is_empty(), "URL has neither raw text nor a host");
        let port = value
            .get("port")
            .and_then(Value::as_str)
            .map(|port| format!(":{port}"))
            .unwrap_or_default();
        let path = join_parts(value.get("path"), "/")?;
        let fragment = value
            .get("hash")
            .and_then(Value::as_str)
            .map(|hash| format!("#{hash}"))
            .unwrap_or_default();
        format!(
            "{protocol}://{host}{port}/{}{fragment}",
            path.trim_start_matches('/')
        )
    };
    url = apply_variables(&url, variables);
    let path_variables = read_variables(value.get("variable"))?;
    let suffix_start = url.find(['?', '#']).unwrap_or(url.len());
    let (path, suffix) = url.split_at(suffix_start);
    let path = path
        .split('/')
        .map(|part| {
            part.strip_prefix(':')
                .and_then(|key| path_variables.get(key))
                .map(|value| apply_variables(value, variables))
                .unwrap_or_else(|| part.to_string())
        })
        .collect::<Vec<_>>()
        .join("/");
    url = format!("{path}{suffix}");
    if let Some(query) = value.get("query").and_then(Value::as_array) {
        let mut serializer = reqwest::Url::parse("http://localhost")?;
        {
            let mut pairs = serializer.query_pairs_mut();
            for pair in query {
                if pair.get("disabled").and_then(Value::as_bool) == Some(true) {
                    continue;
                }
                let key = pair
                    .get("key")
                    .and_then(Value::as_str)
                    .context("Query parameter has no key")?;
                let value = pair
                    .get("value")
                    .map(scalar)
                    .transpose()?
                    .unwrap_or_default();
                let key = apply_variables(key, variables);
                let value = apply_variables(&value, variables);
                ensure!(
                    !key.contains("{{") && !value.contains("{{"),
                    "Structured query variables must have collection values before import"
                );
                pairs.append_pair(&key, &value);
            }
        }
        let (base, fragment) = url
            .split_once('#')
            .map(|(base, fragment)| (base.to_string(), format!("#{fragment}")))
            .unwrap_or((url.clone(), String::new()));
        url = base.split('?').next().unwrap_or(&base).to_string();
        if let Some(query) = serializer.query().filter(|query| !query.is_empty()) {
            url.push('?');
            url.push_str(query);
        }
        url.push_str(&fragment);
    }
    ensure!(!url.trim().is_empty(), "Empty request URL");
    Ok(url)
}

fn structured_body(
    value: &Value,
    mode: &str,
    variables: &HashMap<String, String>,
) -> Result<(String, RequestBodyKind, &'static str)> {
    use crate::data::importers::common::{encode_graphql_body, form_encode_pairs};
    match mode {
        "urlencoded" | "formdata" => {
            let source = value
                .get(mode)
                .and_then(Value::as_array)
                .context("Structured body fields must be an array")?;
            let fields = source
                .iter()
                .filter(|field| field.get("disabled").and_then(Value::as_bool) != Some(true))
                .map(|field| {
                    ensure!(
                        field
                            .get("type")
                            .and_then(Value::as_str)
                            .is_none_or(|kind| kind == "text"),
                        "Imported file uploads are not supported; do not import local file paths"
                    );
                    let name = field
                        .get("key")
                        .and_then(Value::as_str)
                        .context("Body field has no key")?;
                    let value = field
                        .get("value")
                        .map(scalar)
                        .transpose()?
                        .unwrap_or_default();
                    Ok((
                        apply_variables(name, variables),
                        apply_variables(&value, variables),
                    ))
                })
                .collect::<Result<Vec<_>>>()?;
            let display = form_encode_pairs(&fields);
            if mode == "urlencoded" {
                Ok((
                    display,
                    RequestBodyKind::FormUrlEncoded {
                        fields: fields
                            .into_iter()
                            .map(|(name, value)| FormField { name, value })
                            .collect(),
                    },
                    "application/x-www-form-urlencoded",
                ))
            } else {
                Ok((
                    display,
                    RequestBodyKind::Multipart {
                        parts: fields
                            .into_iter()
                            .map(|(name, value)| MultipartPart::Text { name, value })
                            .collect(),
                    },
                    "multipart/form-data",
                ))
            }
        }
        "graphql" => {
            let value = value.get("graphql").context("Missing GraphQL body")?;
            let query = value
                .get("query")
                .and_then(Value::as_str)
                .context("Missing GraphQL query")?;
            let variables_text = value
                .get("variables")
                .filter(|v| !v.is_null())
                .map(|v| match v {
                    Value::String(s) => apply_variables(s, variables),
                    other => apply_variables(&other.to_string(), variables),
                });
            let graphql = GraphQlBody {
                query: apply_variables(query, variables),
                variables: variables_text,
                operation_name: value
                    .get("operationName")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            };
            Ok((
                encode_graphql_body(&graphql),
                RequestBodyKind::Graphql(graphql),
                "application/json",
            ))
        }
        _ => bail!("Postman body mode '{mode}' is not supported"),
    }
}

fn apply_variables(input: &str, variables: &HashMap<String, String>) -> String {
    crate::utils::variables::substitute(input, variables)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_postman_collection_and_flattens_folders() {
        let json = r#"
{
  "info": { "name": "API Collection", "description": "Test collection" },
  "variable": [{ "key": "base_url", "value": "https://example.com" }],
  "item": [
    {
      "name": "Users",
      "item": [
        {
          "name": "List Users",
          "request": {
            "method": "GET",
            "url": "{{base_url}}/users",
            "header": [{ "key": "Accept", "value": "application/json" }]
          }
        }
      ]
    }
  ]
}
        "#;

        let collection = parse_from_str(json).expect("collection should parse");
        assert_eq!(collection.info.name, "API Collection");
        assert_eq!(collection.requests.len(), 1);

        let request = match &collection.requests[0] {
            CollectionItem::Request(saved) => saved,
            _ => panic!("expected request item"),
        };

        assert_eq!(request.name, "Users/List Users");
        assert_eq!(request.request.method, "GET");
        assert_eq!(request.request.url, "https://example.com/users");
        assert_eq!(
            request.request.headers.get("Accept"),
            Some(&"application/json".to_string())
        );
    }

    #[test]
    fn adds_content_type_for_body_when_missing() {
        let json = r#"
{
  "info": { "name": "Body Collection" },
  "item": [
    {
      "name": "Create User",
      "request": {
        "method": "POST",
        "url": "https://example.com/users",
        "body": { "raw": "{\"name\":\"Ada\"}" }
      }
    }
  ]
}
        "#;

        let collection = parse_from_str(json).expect("collection should parse");
        let request = match &collection.requests[0] {
            CollectionItem::Request(saved) => saved,
            _ => panic!("expected request item"),
        };

        assert_eq!(
            request.request.headers.get("Content-Type"),
            Some(&"application/json".to_string())
        );
        assert_eq!(
            request.request.headers.get("Accept"),
            Some(&"*/*".to_string())
        );
    }

    #[test]
    fn preserves_existing_headers_from_postman() {
        let json = r#"
{
  "info": { "name": "Header Collection" },
  "item": [
    {
      "name": "Create User",
      "request": {
        "method": "POST",
        "url": "https://example.com/users",
        "header": [
          { "key": "Accept", "value": "application/xml" },
          { "key": "Content-Type", "value": "text/plain" }
        ],
        "body": { "raw": "hello" }
      }
    }
  ]
}
        "#;

        let collection = parse_from_str(json).expect("collection should parse");
        let request = match &collection.requests[0] {
            CollectionItem::Request(saved) => saved,
            _ => panic!("expected request item"),
        };

        assert_eq!(
            request.request.headers.get("Accept"),
            Some(&"application/xml".to_string())
        );
        assert_eq!(
            request.request.headers.get("Content-Type"),
            Some(&"text/plain".to_string())
        );
    }
}
