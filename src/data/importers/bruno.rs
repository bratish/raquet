use crate::data::importers::common::{
    append_cookie_header, append_query_parameter, append_query_parameters, base64_encode,
    encode_graphql_body, form_encode_pairs, insert_header_if_missing,
};
use crate::data::importers::{ImportBundle, ImportedEnvironment};
use crate::models::collection::{
    Collection, CollectionInfo, CollectionItem, Request, RequestBodyKind, SavedRequest,
};
use anyhow::{Context, Result};
use jiff::Timestamp;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const HTTP_METHODS: [&str; 8] = [
    "get", "post", "put", "delete", "patch", "head", "options", "trace",
];

pub fn import_from_file(path: &Path) -> Result<Collection> {
    Ok(import_bundle_from_file(path)?.collection)
}

pub fn import_bundle_from_file(path: &Path) -> Result<ImportBundle> {
    if path.is_dir() {
        import_bundle_from_dir(path)
    } else {
        let content = super::read_import_file(path)
            .with_context(|| format!("Failed to read Bruno request file: {}", path.display()))?;
        let fallback_name = path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("Request");
        let mut bundle = ImportBundle::collection_only(Collection {
            info: bruno_collection_info(path),
            requests: vec![CollectionItem::Request(parse_request(
                &content,
                fallback_name,
                None,
            )?)],
        });
        bundle.warnings = unsupported_warnings_for_content(&content, fallback_name);
        Ok(bundle)
    }
}

pub fn parse_from_str(content: &str) -> Result<Collection> {
    Ok(Collection {
        info: CollectionInfo {
            name: "Bruno Import".to_string(),
            description: "Imported from Bruno".to_string(),
            created_at: Timestamp::now(),
        },
        requests: vec![CollectionItem::Request(parse_request(
            content, "Request", None,
        )?)],
    })
}

fn import_bundle_from_dir(path: &Path) -> Result<ImportBundle> {
    let mut files = Vec::new();
    collect_bru_files(path, &mut files)?;
    files.sort();

    let mut requests = Vec::new();
    let mut warnings = Vec::new();
    let mut total_bytes = 0;
    for file in files {
        let content = super::read_import_file(&file)
            .with_context(|| format!("Failed to read Bruno request file: {}", file.display()))?;
        total_bytes += content.len();
        anyhow::ensure!(
            total_bytes <= 16 * 1024 * 1024,
            "Bruno collection exceeds 16 MiB total input"
        );
        let fallback_name = file
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("Request");
        let folder = file
            .parent()
            .and_then(|parent| relative_folder(path, parent));
        requests.push(CollectionItem::Request(parse_request(
            &content,
            fallback_name,
            folder.as_deref(),
        )?));
        warnings.extend(unsupported_warnings_for_content(&content, fallback_name));
    }

    let collection = Collection {
        info: CollectionInfo {
            name: path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("Bruno Import")
                .to_string(),
            description: "Imported from Bruno".to_string(),
            created_at: Timestamp::now(),
        },
        requests,
    };
    Ok(ImportBundle {
        collection,
        environments: import_environments_from_dir(path)?,
        cookies: Vec::new(),
        warnings,
    })
}

fn bruno_collection_info(path: &Path) -> CollectionInfo {
    CollectionInfo {
        name: path
            .parent()
            .and_then(|parent| parent.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("Bruno Import")
            .to_string(),
        description: "Imported from Bruno".to_string(),
        created_at: Timestamp::now(),
    }
}

fn import_environments_from_dir(path: &Path) -> Result<Vec<ImportedEnvironment>> {
    let mut environments = Vec::new();
    let mut total_bytes = 0;
    for dir_name in ["environments", "environment", "env"] {
        let env_dir = path.join(dir_name);
        if !env_dir.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&env_dir).with_context(|| {
            format!(
                "Failed to read Bruno environment dir: {}",
                env_dir.display()
            )
        })? {
            let entry = entry?;
            let entry_path = entry.path();
            if entry_path.extension().and_then(|ext| ext.to_str()) != Some("bru") {
                continue;
            }
            let content = super::read_import_file(&entry_path).with_context(|| {
                format!(
                    "Failed to read Bruno environment file: {}",
                    entry_path.display()
                )
            })?;
            total_bytes += content.len();
            anyhow::ensure!(
                environments.len() < 1000 && total_bytes <= 16 * 1024 * 1024,
                "Bruno environments exceed import limits"
            );
            let variables = parse_dictionary_block(&content, "vars")
                .into_iter()
                .chain(parse_dictionary_block(&content, "variables"))
                .collect::<HashMap<_, _>>();
            if variables.is_empty() {
                continue;
            }
            environments.push(ImportedEnvironment {
                name: entry_path
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .unwrap_or("Bruno Environment")
                    .to_string(),
                variables,
            });
        }
    }
    Ok(environments)
}

fn collect_bru_files(path: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    collect_bru_files_at_depth(path, files, 0)
}

fn collect_bru_files_at_depth(path: &Path, files: &mut Vec<PathBuf>, depth: usize) -> Result<()> {
    anyhow::ensure!(
        depth <= 32 && files.len() < 1000,
        "Bruno import exceeds directory or request-count limit"
    );
    anyhow::ensure!(
        !fs::symlink_metadata(path)?.file_type().is_symlink(),
        "Bruno import must not follow directory symlinks"
    );
    for entry in fs::read_dir(path).with_context(|| {
        format!(
            "Failed to read Bruno collection directory: {}",
            path.display()
        )
    })? {
        let entry = entry?;
        let entry_path = entry.path();
        anyhow::ensure!(
            !entry.file_type()?.is_symlink(),
            "Bruno import must not follow symlinks"
        );
        if entry_path.is_dir() {
            if !is_environment_dir(&entry_path) {
                collect_bru_files_at_depth(&entry_path, files, depth + 1)?;
            }
        } else if entry_path.extension().and_then(|ext| ext.to_str()) == Some("bru") {
            files.push(entry_path);
        }
    }

    Ok(())
}

fn is_environment_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(|name| matches!(name, "environments" | "environment" | "env"))
        .unwrap_or(false)
}

fn relative_folder(root: &Path, parent: &Path) -> Option<String> {
    let relative = parent.strip_prefix(root).ok()?;
    if relative.as_os_str().is_empty() {
        return None;
    }

    Some(
        relative
            .components()
            .filter_map(|component| component.as_os_str().to_str())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

fn parse_request(content: &str, fallback_name: &str, folder: Option<&str>) -> Result<SavedRequest> {
    for block in [
        "script:pre-request",
        "script:post-response",
        "tests",
        "assert",
        "body:file",
    ] {
        anyhow::ensure!(
            extract_block(content, block).is_none(),
            "Unsupported Bruno execution block: {block}"
        );
    }
    let warnings = unsupported_warnings_for_content(content, fallback_name);
    anyhow::ensure!(
        warnings.is_empty(),
        "Cannot preserve imported request behavior: {}",
        warnings.join("; ")
    );
    let meta = parse_dictionary_block(content, "meta");
    let request_name = meta
        .get("name")
        .cloned()
        .unwrap_or_else(|| fallback_name.to_string());
    let name = if let Some(folder) = folder {
        format!("{}/{}", folder, request_name)
    } else {
        request_name
    };

    let (method, request_block) = parse_method_block(content)?;
    let mut url = request_block.get("url").cloned().unwrap_or_default();
    let mut headers = parse_dictionary_block(content, "headers");
    let mut disabled_headers = Vec::new();
    for line in extract_block(content, "headers")
        .unwrap_or_default()
        .lines()
    {
        if let Some((key, value)) = line
            .trim()
            .strip_prefix('~')
            .and_then(|s| s.split_once(':'))
        {
            headers.insert(key.trim().to_string(), value.trim().to_string());
            disabled_headers.push(key.trim().to_string());
        }
    }
    if request_block.get("auth").is_some_and(|kind| kind == "none") {
        disabled_headers.push("Authorization".to_string());
    }
    append_query_parameters(&mut url, &parse_pairs_block(content, "params:query"));
    append_cookie_header(&mut headers, &parse_pairs_block(content, "cookies"));
    let (body, body_kind) = parse_body_block(content, &mut headers);
    apply_auth(
        content,
        request_block.get("auth").map(String::as_str),
        &mut headers,
        &mut url,
    );

    Ok(SavedRequest {
        name,
        request: Request {
            exact_headers: false,
            require_resolved_variables: false,
            encode_url_parameters: false,
            folder_run_rank: None,
            disabled_headers,
            method: method.to_ascii_uppercase(),
            url,
            headers,
            body,
            body_kind,
        },
    })
}

fn apply_auth(
    content: &str,
    auth_type: Option<&str>,
    headers: &mut HashMap<String, String>,
    url: &mut String,
) {
    let Some(auth_type) = auth_type else {
        return;
    };

    match auth_type {
        "bearer" => {
            let auth = parse_dictionary_block(content, "auth:bearer");
            if let Some(token) = auth.get("token") {
                insert_header_if_missing(headers, "Authorization", format!("Bearer {}", token));
            }
        }
        "basic" => {
            let auth = parse_dictionary_block(content, "auth:basic");
            let username = auth.get("username").cloned().unwrap_or_default();
            let password = auth.get("password").cloned().unwrap_or_default();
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
        "apikey" | "apiKey" => {
            let auth = parse_dictionary_block(content, "auth:apikey");
            let key = auth
                .get("key")
                .or_else(|| auth.get("name"))
                .cloned()
                .unwrap_or_default();
            let value = auth
                .get("value")
                .or_else(|| auth.get("token"))
                .cloned()
                .unwrap_or_default();
            let placement = auth
                .get("placement")
                .or_else(|| auth.get("in"))
                .or_else(|| auth.get("addTo"))
                .map(|value| value.to_ascii_lowercase())
                .unwrap_or_else(|| "header".to_string());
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

fn unsupported_warnings_for_content(content: &str, request_name: &str) -> Vec<String> {
    let mut warnings = Vec::new();
    if let Ok((_, request_block)) = parse_method_block(content) {
        if let Some(auth_type) = request_block.get("auth").filter(|auth_type| {
            !matches!(
                auth_type.as_str(),
                "none" | "inherit" | "bearer" | "basic" | "apikey" | "apiKey"
            )
        }) {
            warnings.push(format!(
                "Skipped unsupported Bruno auth type '{}' in request '{}'",
                auth_type, request_name
            ));
        }
    }
    warnings
}

fn parse_method_block(content: &str) -> Result<(String, HashMap<String, String>)> {
    for method in HTTP_METHODS {
        if let Some(block) = extract_block(content, method) {
            return Ok((method.to_string(), parse_key_values(&block)));
        }
    }

    anyhow::bail!("Bruno request does not contain an HTTP method block")
}

fn parse_dictionary_block(content: &str, name: &str) -> HashMap<String, String> {
    extract_block(content, name)
        .map(|block| parse_key_values(&block))
        .unwrap_or_default()
}

fn parse_key_values(block: &str) -> HashMap<String, String> {
    block
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('~') || line.starts_with("//") {
                return None;
            }

            let (key, value) = line.split_once(':')?;
            let key = key.trim();
            if key.is_empty() {
                return None;
            }

            Some((key.to_string(), value.trim().to_string()))
        })
        .collect()
}

fn parse_body_block(
    content: &str,
    headers: &mut HashMap<String, String>,
) -> (Option<String>, Option<RequestBodyKind>) {
    if let Some(body) = extract_block(content, "body:json") {
        insert_header_if_missing(headers, "Content-Type", "application/json".to_string());
        return (trimmed_body(body), None);
    }
    if let Some(body) = extract_block(content, "body:graphql") {
        insert_header_if_missing(headers, "Content-Type", "application/json".to_string());
        return trimmed_body(body).map_or((None, None), |query| {
            let graphql = crate::models::GraphQlBody {
                query,
                variables: None,
                operation_name: None,
            };
            (
                Some(encode_graphql_body(&graphql)),
                Some(RequestBodyKind::Graphql(graphql)),
            )
        });
    }

    let pairs = parse_pairs_block(content, "body:form-urlencoded");
    if !pairs.is_empty() {
        insert_header_if_missing(
            headers,
            "Content-Type",
            "application/x-www-form-urlencoded".to_string(),
        );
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

    for block_name in ["body:multipart-form", "body:multipart"] {
        let pairs = parse_pairs_block(content, block_name);
        if !pairs.is_empty() {
            insert_header_if_missing(headers, "Content-Type", "multipart/form-data".to_string());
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
    }

    (extract_block(content, "body").and_then(trimmed_body), None)
}

fn trimmed_body(body: String) -> Option<String> {
    Some(body.trim().to_string()).filter(|body| !body.is_empty())
}

fn parse_pairs_block(content: &str, name: &str) -> Vec<(String, String)> {
    let mut pairs: Vec<_> = parse_dictionary_block(content, name).into_iter().collect();
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    pairs
}

fn extract_block(content: &str, name: &str) -> Option<String> {
    let lines: Vec<&str> = content.lines().collect();
    let mut start_index = None;

    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed == format!("{} {{", name) || trimmed == format!("{}{{", name) {
            start_index = Some(index + 1);
            break;
        }
    }

    let start_index = start_index?;
    let mut depth = 1usize;
    let mut block_lines = Vec::new();

    for line in lines.iter().skip(start_index) {
        let trimmed = line.trim();
        let opens = trimmed.chars().filter(|ch| *ch == '{').count();
        let closes = trimmed.chars().filter(|ch| *ch == '}').count();

        if depth == 1 && closes > opens && trimmed == "}" {
            break;
        }

        block_lines.push(*line);
        depth = depth.saturating_add(opens).saturating_sub(closes);
    }

    Some(block_lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bru_request_file() {
        let content = r#"
meta {
  name: Create User
  type: http
  seq: 1
}

post {
  url: https://example.com/users
  body: json
}

headers {
  Content-Type: application/json
  Authorization: Bearer token
  ~X-Disabled: nope
}

body:json {
  {
    "name": "Ada"
  }
}
        "#;

        let collection = parse_from_str(content).expect("request should parse");
        assert_eq!(collection.requests.len(), 1);

        let request = match &collection.requests[0] {
            CollectionItem::Request(request) => request,
            CollectionItem::Folder(_) => panic!("expected request item"),
        };

        assert_eq!(request.name, "Create User");
        assert_eq!(request.request.method, "POST");
        assert_eq!(request.request.url, "https://example.com/users");
        assert_eq!(
            request.request.headers.get("Content-Type"),
            Some(&"application/json".to_string())
        );
        assert!(request.request.headers.contains_key("X-Disabled"));
        assert!(request
            .request
            .disabled_headers
            .contains(&"X-Disabled".to_string()));
        assert_eq!(
            request.request.body,
            Some("{\n    \"name\": \"Ada\"\n  }".to_string())
        );
    }
}
