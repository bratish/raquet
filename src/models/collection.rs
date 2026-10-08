use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Collection {
    pub info: CollectionInfo,
    #[serde(default)]
    pub requests: Vec<CollectionItem>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SavedRequest {
    pub name: String,
    pub request: Request,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Request {
    /// For folder batches only. Stable ties keep direct requests in export order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_run_rank: Option<std::num::NonZeroU32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub require_resolved_variables: bool,
    /// OpenAPI templates interpolate scalar URL components, not raw URL fragments.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub encode_url_parameters: bool,
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    /// Published 0.1 saved requests replace, rather than overlay, configured headers.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exact_headers: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled_headers: Vec<String>,
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_kind: Option<RequestBodyKind>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RequestBodyKind {
    FormUrlEncoded { fields: Vec<FormField> },
    Multipart { parts: Vec<MultipartPart> },
    Graphql(GraphQlBody),
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct FormField {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MultipartPart {
    Text {
        name: String,
        value: String,
    },
    File {
        name: String,
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file_name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content_type: Option<String>,
    },
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct GraphQlBody {
    pub query: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variables: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum CollectionItem {
    Request(SavedRequest),
    Folder(Folder),
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Folder {
    pub name: String,
    pub item: Vec<CollectionItem>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CollectionInfo {
    pub name: String,
    pub description: String,
    #[serde(deserialize_with = "crate::utils::timestamp::deserialize")]
    pub created_at: Timestamp,
}

// Function to create default collection
pub fn create_default_collection() -> Collection {
    Collection {
        info: CollectionInfo {
            name: "Default Collection".to_string(),
            description: "Default collection for saved requests".to_string(),
            created_at: Timestamp::now(),
        },
        requests: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_body_kind_is_backward_compatible_when_missing() {
        let json = r#"
{
  "method": "POST",
  "url": "https://example.com",
  "headers": { "Content-Type": "application/json" },
  "body": "{\"ok\":true}"
}
        "#;

        let request: Request = serde_json::from_str(json).expect("legacy request should parse");

        assert_eq!(request.method, "POST");
        assert_eq!(request.body_kind, None);
    }

    #[test]
    fn request_body_kind_round_trips_for_structured_bodies() {
        let request = Request {
            folder_run_rank: None,
            require_resolved_variables: false,
            encode_url_parameters: false,
            exact_headers: false,
            disabled_headers: Vec::new(),
            method: "POST".to_string(),
            url: "https://example.com/upload".to_string(),
            headers: HashMap::new(),
            body: Some("display body".to_string()),
            body_kind: Some(RequestBodyKind::Multipart {
                parts: vec![
                    MultipartPart::Text {
                        name: "description".to_string(),
                        value: "Avatar".to_string(),
                    },
                    MultipartPart::File {
                        name: "file".to_string(),
                        path: "./avatar.png".to_string(),
                        file_name: Some("avatar.png".to_string()),
                        content_type: Some("image/png".to_string()),
                    },
                ],
            }),
        };

        let json = serde_json::to_string(&request).expect("request should serialize");
        let parsed: Request = serde_json::from_str(&json).expect("request should deserialize");

        assert_eq!(parsed.body_kind, request.body_kind);
    }
}
