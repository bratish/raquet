use super::state::{App, PendingResponse};
use crate::data::importers::common::{encode_graphql_body, form_encode_pairs};
use crate::data::{config::AppSettings, history::ResponseData};
use crate::models::{MultipartPart, RequestBodyKind, ResponseMetadata};
use anyhow::{Context, Result};
use jiff::Timestamp;
use reqwest::cookie::{CookieStore, Jar};
use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub struct RequestHandler;

// The URL parser would remove these segments, even if they came from a
// parameter. An imported request must not silently name a different resource.
fn contains_dot_path_segment(url: &str) -> bool {
    url.split(['?', '#'])
        .next()
        .and_then(|s| s.split_once("://"))
        .and_then(|(_, s)| s.split_once('/'))
        .is_some_and(|(_, path)| {
            path.split('/').any(|s| {
                s.len() <= 6
                    && matches!(
                        s.to_ascii_lowercase().replace("%2e", ".").as_str(),
                        "." | ".."
                    )
            })
        })
}

struct PreparedRequestBody {
    bytes: Vec<u8>,
    display: String,
    content_type: Option<String>,
}

impl RequestHandler {
    fn cookie_jar() -> Arc<Jar> {
        static COOKIE_JAR: OnceLock<Arc<Jar>> = OnceLock::new();
        COOKIE_JAR.get_or_init(|| Arc::new(Jar::default())).clone()
    }

    fn client() -> Result<reqwest::Client> {
        static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
        CLIENT
            .get_or_init(|| {
                reqwest::Client::builder()
                    .connect_timeout(Duration::from_secs(10))
                    // API keys can use arbitrary header names, and 307/308 may
                    // replay a body. Show the redirect instead of forwarding
                    // a saved request to a different origin automatically.
                    .redirect(reqwest::redirect::Policy::custom(|attempt| {
                        if attempt
                            .previous()
                            .last()
                            .is_some_and(|from| from.origin() != attempt.url().origin())
                        {
                            attempt.stop()
                        } else {
                            reqwest::redirect::Policy::default().redirect(attempt)
                        }
                    }))
                    .cookie_provider(Self::cookie_jar())
                    .build()
                    .map_err(|error| error.to_string())
            })
            .clone()
            .map_err(anyhow::Error::msg)
    }

    fn collect_response_cookies(
        headers: &reqwest::header::HeaderMap,
        cookie_url: Option<&reqwest::Url>,
    ) -> Vec<String> {
        let mut response_cookies: Vec<String> = headers
            .get_all(reqwest::header::SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok().map(|s| s.to_string()))
            .collect();

        if let Some(url) = cookie_url {
            if let Some(stored_cookies) = Self::cookie_jar().cookies(url) {
                if let Ok(cookies_str) = stored_cookies.to_str() {
                    for cookie in cookies_str
                        .split(';')
                        .map(str::trim)
                        .filter(|cookie| !cookie.is_empty())
                    {
                        if !response_cookies.iter().any(|existing| existing == cookie) {
                            response_cookies.push(cookie.to_string());
                        }
                    }
                }
            }
        }

        response_cookies
    }

    fn parse_cookie_url(url: &str) -> Result<reqwest::Url, String> {
        reqwest::Url::parse(url).map_err(|e| format!("Invalid cookie URL '{}': {}", url, e))
    }

    fn cookie_name(cookie: &str) -> Option<&str> {
        cookie
            .split(';')
            .next()
            .and_then(|part| part.split_once('='))
            .map(|(name, _)| name.trim())
            .filter(|name| !name.is_empty())
    }

    fn cookie_attribute<'a>(cookie: &'a str, name: &str) -> Option<&'a str> {
        cookie.split(';').skip(1).find_map(|part| {
            let (key, value) = part.trim().split_once('=')?;
            if key.trim().eq_ignore_ascii_case(name) {
                Some(value.trim())
            } else {
                None
            }
        })
    }

    pub(crate) fn refresh_stored_cookies(url: &str) -> Result<Vec<String>, String> {
        let parsed_url = Self::parse_cookie_url(url)?;
        Ok(Self::collect_response_cookies(
            &reqwest::header::HeaderMap::new(),
            Some(&parsed_url),
        ))
    }

    pub(crate) fn upsert_cookie(url: &str, cookie: &str) -> Result<(), String> {
        Self::validate_cookie(url, cookie)?;
        let parsed_url = Self::parse_cookie_url(url)?;
        Self::cookie_jar().add_cookie_str(cookie, &parsed_url);
        Ok(())
    }

    pub(crate) fn validate_cookie(url: &str, cookie: &str) -> Result<(), String> {
        let parsed_url = Self::parse_cookie_url(url)?;
        if !matches!(parsed_url.scheme(), "http" | "https") || url.contains("{{") {
            return Err("Cookie URL must resolve to HTTP or HTTPS".into());
        }
        reqwest::header::HeaderValue::from_str(cookie)
            .map_err(|_| "Invalid cookie value".to_string())?;
        if Self::cookie_name(cookie).is_none() {
            return Err("Cookie must be in name=value format".to_string());
        }
        Ok(())
    }

    pub(crate) fn delete_cookie(url: &str, cookie: &str) -> Result<(), String> {
        let parsed_url = Self::parse_cookie_url(url)?;
        let cookie_name = Self::cookie_name(cookie)
            .ok_or_else(|| "Cookie must be in name=value format".to_string())?;
        let path = Self::cookie_attribute(cookie, "Path").unwrap_or("/");
        let mut expired_cookie = format!("{}=; Max-Age=0; Path={}", cookie_name, path);

        if let Some(domain) = Self::cookie_attribute(cookie, "Domain") {
            expired_cookie.push_str(&format!("; Domain={}", domain));
        }

        Self::cookie_jar().add_cookie_str(&expired_cookie, &parsed_url);
        Ok(())
    }

    fn prepare_request_body(
        body: &str,
        body_kind: Option<&RequestBodyKind>,
        env_manager: &crate::data::EnvironmentManager,
    ) -> Result<PreparedRequestBody, String> {
        match body_kind {
            Some(RequestBodyKind::FormUrlEncoded { fields }) => {
                let pairs = fields
                    .iter()
                    .map(|field| {
                        (
                            env_manager.process_variables(&field.name),
                            env_manager.process_variables(&field.value),
                        )
                    })
                    .collect::<Vec<_>>();
                let display = form_encode_pairs(&pairs);
                Ok(PreparedRequestBody {
                    bytes: display.as_bytes().to_vec(),
                    display,
                    content_type: Some("application/x-www-form-urlencoded".to_string()),
                })
            }
            Some(RequestBodyKind::Multipart { parts }) => {
                Self::prepare_multipart_request_body(parts, env_manager)
            }
            Some(RequestBodyKind::Graphql(graphql)) => {
                let graphql = crate::models::GraphQlBody {
                    query: env_manager.process_variables(&graphql.query),
                    variables: graphql
                        .variables
                        .as_ref()
                        .map(|variables| env_manager.process_variables(variables)),
                    operation_name: graphql
                        .operation_name
                        .as_ref()
                        .map(|operation| env_manager.process_variables(operation)),
                };
                if let Some(variables) = graphql
                    .variables
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                {
                    let value: serde_json::Value = serde_json::from_str(variables)
                        .map_err(|_| "GraphQL variables must be a JSON object".to_string())?;
                    if !value.is_object() && !value.is_null() {
                        return Err("GraphQL variables must be a JSON object".into());
                    }
                }
                let display = encode_graphql_body(&graphql);
                Ok(PreparedRequestBody {
                    bytes: display.as_bytes().to_vec(),
                    display,
                    content_type: Some("application/json".to_string()),
                })
            }
            None => {
                let display = env_manager.process_variables(body);
                Ok(PreparedRequestBody {
                    bytes: display.as_bytes().to_vec(),
                    display,
                    content_type: None,
                })
            }
        }
    }

    fn prepare_multipart_request_body(
        parts: &[MultipartPart],
        env_manager: &crate::data::EnvironmentManager,
    ) -> Result<PreparedRequestBody, String> {
        let boundary = format!("raquet-{}", uuid::Uuid::new_v4());
        let mut bytes = Vec::new();
        let mut display = String::new();

        for part in parts {
            match part {
                MultipartPart::Text { name, value } => {
                    let name = env_manager.process_variables(name);
                    let value = env_manager.process_variables(value);
                    if name.contains(['\r', '\n']) {
                        return Err("Multipart field name contains a newline".into());
                    }
                    let header = format!(
                        "--{}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n",
                        boundary,
                        escape_multipart_quoted(&name)
                    );
                    bytes.extend_from_slice(header.as_bytes());
                    bytes.extend_from_slice(value.as_bytes());
                    bytes.extend_from_slice(b"\r\n");
                    display.push_str(&header);
                    display.push_str(&value);
                    display.push_str("\r\n");
                }
                MultipartPart::File {
                    name,
                    path,
                    file_name,
                    content_type,
                } => {
                    let name = env_manager.process_variables(name);
                    let path = env_manager.process_variables(path);
                    let file_bytes = fs::read(&path).map_err(|error| {
                        format!("Failed to read multipart file '{}': {}", path, error)
                    })?;
                    let file_name = file_name
                        .as_ref()
                        .map(|name| env_manager.process_variables(name))
                        .or_else(|| {
                            std::path::Path::new(&path)
                                .file_name()
                                .and_then(|name| name.to_str())
                                .map(str::to_string)
                        })
                        .unwrap_or_else(|| "upload".to_string());
                    let content_type = content_type
                        .as_ref()
                        .map(|value| env_manager.process_variables(value))
                        .unwrap_or_else(|| "application/octet-stream".to_string());
                    if name.contains(['\r', '\n'])
                        || file_name.contains(['\r', '\n'])
                        || content_type.contains(['\r', '\n'])
                    {
                        return Err("Multipart metadata contains a newline".into());
                    }
                    let header = format!(
                        "--{}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
                        boundary,
                        escape_multipart_quoted(&name),
                        escape_multipart_quoted(&file_name),
                        content_type
                    );
                    bytes.extend_from_slice(header.as_bytes());
                    bytes.extend_from_slice(&file_bytes);
                    bytes.extend_from_slice(b"\r\n");
                    display.push_str(&header);
                    display.push_str(&format!("<{} bytes from {}>", file_bytes.len(), path));
                    display.push_str("\r\n");
                }
            }
        }

        let closing = format!("--{}--\r\n", boundary);
        bytes.extend_from_slice(closing.as_bytes());
        display.push_str(&closing);

        Ok(PreparedRequestBody {
            bytes,
            display,
            content_type: Some(format!("multipart/form-data; boundary={}", boundary)),
        })
    }

    pub fn send_request_async(app: &mut App) {
        if app.is_loading {
            app.command_message = Some("A request is already running".to_string());
            return;
        }
        app.is_loading = true;
        app.loading_start_time = Some(Instant::now());
        app.response_metadata = None;
        app.text_selection = None;
        if app.batch_run.is_none() {
            app.clear_events();
        }
        app.add_event(format!("Sending {} request", app.method.as_str()));

        let method = app.method;
        let settings = app.config.app.clone();
        let raw_body = app.body.clone();
        let body_kind = app.body_kind.clone();
        let environment = app.environment_manager.clone();
        let require_resolved = app.require_resolved_variables;
        let encode_url_parameters = app.encode_url_parameters;
        let mut url = if encode_url_parameters {
            app.environment_manager
                .get_active_environment()
                .map_or_else(
                    || app.url.clone(),
                    |env| crate::utils::variables::expand(&app.url, &env.variables, true),
                )
        } else {
            app.environment_manager.process_variables(&app.url)
        };
        if !url.contains("://") {
            url = format!("http://{}", url);
        }
        let headers: HashMap<String, String> = app
            .headers
            .iter()
            .filter(|(key, _)| app.header_enabled.get(*key).copied().unwrap_or(true))
            .map(|(key, value)| {
                (
                    app.environment_manager.process_variables(key),
                    app.environment_manager.process_variables(value),
                )
            })
            .collect();
        let response_tx = app.response_tx.clone();

        tokio::spawn(async move {
            let mut pending = PendingResponse {
                record_history: true,
                response_body: None,
                metadata: None,
                request_url: url.clone(),
                request_method: method,
                request_headers: headers.clone(),
                request_body: None,
                response_data: None,
            };
            let prepared = tokio::task::spawn_blocking(move || {
                Self::prepare_request_body(&raw_body, body_kind.as_ref(), &environment)
            })
            .await;
            let prepared = match prepared
                .map_err(|e| e.to_string())
                .and_then(|result| result)
            {
                Ok(body) => body,
                Err(error) => {
                    pending.response_body = Some(format!("Error preparing request body: {error}"));
                    let _ = response_tx.send(pending);
                    return;
                }
            };
            // An imported collection may not include its private environment.
            if require_resolved
                && (url.contains("{{")
                    || headers
                        .iter()
                        .any(|(k, v)| k.contains("{{") || v.contains("{{"))
                    || prepared.display.contains("{{"))
            {
                pending.response_body = Some(
                    "Request not sent: select an environment that defines all imported variables"
                        .into(),
                );
                pending.record_history = false;
                let _ = response_tx.send(pending);
                return;
            }
            if encode_url_parameters && contains_dot_path_segment(&url) {
                pending.response_body = Some(
                    "Request not sent: dot path segments change the OpenAPI request target".into(),
                );
                pending.record_history = false;
                let _ = response_tx.send(pending);
                return;
            }
            pending.request_body = (!prepared.display.is_empty()).then(|| prepared.display.clone());
            let mut headers = headers;
            if let Some(content_type) = &prepared.content_type {
                apply_prepared_content_type(&mut headers, content_type);
            }
            match Self::execute_request(method.as_str(), &url, headers, prepared.bytes, &settings)
                .await
            {
                Ok((body, metadata, sent_headers)) => {
                    pending.request_headers = sent_headers;
                    pending.response_data = Some(ResponseData {
                        status: Some(metadata.status),
                        status_text: Some(metadata.status_text.clone()),
                        headers: metadata.response_headers.clone(),
                        body: body.clone(),
                        time_ms: metadata.time_ms,
                        size_bytes: metadata.size_bytes,
                    });
                    pending.response_body = Some(body);
                    pending.metadata = Some(metadata);
                }
                Err(error) => pending.response_body = Some(format!("Error: {error:#}")),
            }
            let _ = response_tx.send(pending);
        });
    }

    pub(crate) async fn execute_request(
        method: &str,
        url: &str,
        headers: HashMap<String, String>,
        body: Vec<u8>,
        settings: &AppSettings,
    ) -> Result<(String, ResponseMetadata, HashMap<String, String>)> {
        let url = reqwest::Url::parse(url).context("Invalid URL")?;
        anyhow::ensure!(
            matches!(url.scheme(), "http" | "https"),
            "Only HTTP and HTTPS URLs are supported"
        );
        anyhow::ensure!(
            !url.as_str().contains("{{") && !url.as_str().contains("%7B%7B"),
            "URL contains unresolved variables"
        );
        let method = reqwest::Method::from_bytes(method.as_bytes())?;
        let client = Self::client()?;
        let mut request = client
            .request(method, url.clone())
            .timeout(Duration::from_secs(settings.timeout_seconds));

        let mut sent_headers = HashMap::new();
        let mut header_map = reqwest::header::HeaderMap::new();
        for (key, mut value) in headers {
            // Reqwest supplies framing and authority, including non-default ports.
            if key.eq_ignore_ascii_case("content-length") || key.eq_ignore_ascii_case("host") {
                continue;
            }
            if key.eq_ignore_ascii_case("random-token") && value.starts_with('<') {
                value = uuid::Uuid::new_v4().to_string();
            }
            let name = reqwest::header::HeaderName::from_bytes(key.as_bytes())
                .with_context(|| format!("Invalid header name: {key}"))?;
            let value_header = reqwest::header::HeaderValue::from_str(&value)
                .with_context(|| format!("Invalid value for header {key}"))?;
            anyhow::ensure!(!header_map.contains_key(&name), "Duplicate header: {key}");
            header_map.insert(name, value_header);
            sent_headers.insert(key, value);
        }
        request = request.headers(header_map);
        if !body.is_empty() {
            request = request.body(body);
        }

        let start = Instant::now();
        let mut response = request.send().await.context("Request failed")?;
        let status = response.status();
        let response_url = response.url().clone();
        let response_headers: HashMap<String, String> = response
            .headers()
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_str().unwrap_or("").to_string()))
            .collect();
        let response_cookies =
            Self::collect_response_cookies(response.headers(), Some(&response_url));
        if let Some(length) = response.content_length() {
            anyhow::ensure!(
                length <= settings.max_response_size as u64,
                "Response exceeds max_response_size ({} bytes)",
                settings.max_response_size
            );
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.context("Read response body")? {
            anyhow::ensure!(
                chunk.len() <= settings.max_response_size.saturating_sub(bytes.len()),
                "Response exceeds max_response_size ({} bytes)",
                settings.max_response_size
            );
            bytes.extend_from_slice(&chunk);
        }
        let metadata = ResponseMetadata {
            status: status.as_u16(),
            status_text: status.to_string(),
            time_ms: start.elapsed().as_millis(),
            size_bytes: bytes.len(),
            response_url: response_url.to_string(),
            response_headers,
            response_cookies,
            timestamp: Timestamp::now(),
        };
        Ok((
            String::from_utf8_lossy(&bytes).into_owned(),
            metadata,
            sent_headers,
        ))
    }
}

fn escape_multipart_quoted(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn apply_prepared_content_type(headers: &mut HashMap<String, String>, content_type: &str) {
    headers.retain(|key, _| !key.eq_ignore_ascii_case("content-type"));
    headers.insert("Content-Type".to_string(), content_type.to_string());
}

#[cfg(test)]
mod tests {
    use crate::models::{FormField, GraphQlBody, MultipartPart, RequestBodyKind};
    use std::collections::HashMap;

    use super::{apply_prepared_content_type, RequestHandler};

    #[test]
    fn openapi_dot_segments_are_not_filename_extensions_or_query_values() {
        for path in ["/books/.", "/%2E%2e/books", "/book/.%2e"] {
            assert!(super::contains_dot_path_segment(&format!(
                "https://example.invalid{path}"
            )));
        }
        for path in [
            "/books/v1.2",
            "/book?q=..",
            "/book#..",
            "/.well-known",
            "/%252E",
        ] {
            assert!(!super::contains_dot_path_segment(&format!(
                "https://example.invalid{path}"
            )));
        }
    }

    #[test]
    fn collect_response_cookies_includes_stored_cookies_from_redirects() {
        let url = reqwest::Url::parse("https://httpbin.org/cookies").unwrap();
        RequestHandler::cookie_jar().add_cookie_str("freeform=something; Path=/", &url);

        let cookies = RequestHandler::collect_response_cookies(
            &reqwest::header::HeaderMap::new(),
            Some(&url),
        );

        assert!(cookies.iter().any(|cookie| cookie == "freeform=something"));
    }

    #[test]
    fn prepares_structured_form_body() {
        let env = crate::data::EnvironmentManager::in_memory();
        let body = RequestHandler::prepare_request_body(
            "",
            Some(&RequestBodyKind::FormUrlEncoded {
                fields: vec![
                    FormField {
                        name: "email".to_string(),
                        value: "ada@example.com".to_string(),
                    },
                    FormField {
                        name: "next".to_string(),
                        value: "/dashboard".to_string(),
                    },
                ],
            }),
            &env,
        )
        .expect("form body should prepare");

        assert_eq!(body.display, "email=ada%40example.com&next=%2Fdashboard");
        assert_eq!(body.bytes, body.display.as_bytes());
        assert_eq!(
            body.content_type.as_deref(),
            Some("application/x-www-form-urlencoded")
        );
    }

    #[test]
    fn prepares_graphql_body_with_variables_object() {
        let env = crate::data::EnvironmentManager::in_memory();
        let body = RequestHandler::prepare_request_body(
            "",
            Some(&RequestBodyKind::Graphql(GraphQlBody {
                query: "query User($id: ID!) { user(id: $id) { id } }".to_string(),
                variables: Some(r#"{"id":"u_1"}"#.to_string()),
                operation_name: Some("User".to_string()),
            })),
            &env,
        )
        .expect("graphql body should prepare");

        let json: serde_json::Value = serde_json::from_slice(&body.bytes).unwrap();
        assert_eq!(json["variables"]["id"], "u_1");
        assert_eq!(json["operationName"], "User");
        assert_eq!(body.content_type.as_deref(), Some("application/json"));
    }

    #[test]
    fn prepares_multipart_file_body() {
        let file_path = std::env::temp_dir().join(format!(
            "raquet-multipart-test-{}.txt",
            uuid::Uuid::new_v4()
        ));
        std::fs::write(&file_path, "file-content").expect("test file should write");

        let env = crate::data::EnvironmentManager::in_memory();
        let body = RequestHandler::prepare_request_body(
            "",
            Some(&RequestBodyKind::Multipart {
                parts: vec![
                    MultipartPart::Text {
                        name: "description".to_string(),
                        value: "Profile photo".to_string(),
                    },
                    MultipartPart::File {
                        name: "file".to_string(),
                        path: file_path.to_string_lossy().to_string(),
                        file_name: Some("avatar.txt".to_string()),
                        content_type: Some("text/plain".to_string()),
                    },
                ],
            }),
            &env,
        )
        .expect("multipart body should prepare");

        let body_text = String::from_utf8(body.bytes).unwrap();
        assert!(body_text.contains("name=\"description\""));
        assert!(body_text.contains("Profile photo"));
        assert!(body_text.contains("name=\"file\"; filename=\"avatar.txt\""));
        assert!(body_text.contains("Content-Type: text/plain"));
        assert!(body_text.contains("file-content"));
        let content_type = body.content_type.as_deref().unwrap();
        let boundary = content_type
            .strip_prefix("multipart/form-data; boundary=")
            .unwrap();
        assert!(body_text.contains(&format!("--{boundary}\r\n")));
        assert!(body_text.ends_with(&format!("--{boundary}--\r\n")));

        std::fs::remove_file(file_path).ok();
    }

    #[test]
    fn prepared_multipart_content_type_replaces_boundaryless_header() {
        let mut headers = HashMap::from([(
            "Content-Type".to_string(),
            "multipart/form-data".to_string(),
        )]);

        apply_prepared_content_type(
            &mut headers,
            "multipart/form-data; boundary=RAQUET_BOUNDARY",
        );

        assert_eq!(
            headers.get("Content-Type"),
            Some(&"multipart/form-data; boundary=RAQUET_BOUNDARY".to_string())
        );
    }
}
