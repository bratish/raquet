use std::collections::HashMap;

pub fn apply_variables(input: &str, variables: &HashMap<String, String>, spaced: bool) -> String {
    let mut expanded = variables.clone();
    if spaced {
        expanded.extend(
            variables
                .iter()
                .map(|(key, value)| (format!("_.{key}"), value.clone())),
        );
    }
    crate::utils::variables::substitute(input, &expanded)
}

pub fn json_scalar_to_string(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(value) => Some(value.clone()),
        serde_json::Value::Number(value) => Some(value.to_string()),
        serde_json::Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

pub fn json_value_to_string(value: &serde_json::Value) -> String {
    json_scalar_to_string(value).unwrap_or_else(|| value.to_string())
}

pub fn field_value(value: &serde_json::Value, names: &[&str]) -> Option<String> {
    let object = value.as_object()?;
    for name in names {
        if let Some(value) = object.get(*name).and_then(json_scalar_to_string) {
            return Some(value);
        }
    }
    None
}

pub fn insert_header_if_missing(headers: &mut HashMap<String, String>, name: &str, value: String) {
    if headers.keys().any(|key| key.eq_ignore_ascii_case(name)) {
        return;
    }

    headers.insert(name.to_string(), value);
}

pub fn append_query_parameter(url: &mut String, name: &str, value: &str) {
    let fragment = url.find('#').map(|index| url.split_off(index));
    let separator = if url.contains('?') { '&' } else { '?' };
    url.push(separator);
    url.push_str(&form_percent_encode(name));
    url.push('=');
    url.push_str(&form_percent_encode(value));
    if let Some(fragment) = fragment {
        url.push_str(&fragment);
    }
}

pub fn append_query_parameters(url: &mut String, parameters: &[(String, String)]) {
    for (name, value) in parameters {
        append_query_parameter(url, name, value);
    }
}

pub fn form_encode_pairs(parameters: &[(String, String)]) -> String {
    parameters
        .iter()
        .map(|(name, value)| {
            format!(
                "{}={}",
                form_percent_encode(name),
                form_percent_encode(value)
            )
        })
        .collect::<Vec<_>>()
        .join("&")
}

pub fn form_percent_encode(value: &str) -> String {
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

pub fn append_cookie_header(headers: &mut HashMap<String, String>, cookies: &[(String, String)]) {
    let cookie_value = cookies
        .iter()
        .filter(|(name, _)| !name.trim().is_empty())
        .map(|(name, value)| format!("{}={}", name, value))
        .collect::<Vec<_>>()
        .join("; ");

    if cookie_value.is_empty() {
        return;
    }

    if let Some((_, existing)) = headers
        .iter_mut()
        .find(|(name, _)| name.eq_ignore_ascii_case("Cookie"))
    {
        if !existing.trim().is_empty() {
            existing.push_str("; ");
        }
        existing.push_str(&cookie_value);
    } else {
        headers.insert("Cookie".to_string(), cookie_value);
    }
}

pub fn base64_encode(input: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = input.as_bytes();
    let mut encoded = String::new();

    for chunk in bytes.chunks(3) {
        let first = chunk[0];
        let second = *chunk.get(1).unwrap_or(&0);
        let third = *chunk.get(2).unwrap_or(&0);
        let triple = ((first as u32) << 16) | ((second as u32) << 8) | third as u32;

        encoded.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        encoded.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            encoded.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            encoded.push('=');
        }
        if chunk.len() > 2 {
            encoded.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            encoded.push('=');
        }
    }

    encoded
}

pub fn encode_graphql_body(body: &crate::models::GraphQlBody) -> String {
    let variables = body
        .variables
        .as_deref()
        .and_then(|variables| serde_json::from_str::<serde_json::Value>(variables).ok())
        .unwrap_or(serde_json::Value::Null);

    let mut object = serde_json::Map::new();
    object.insert(
        "query".to_string(),
        serde_json::Value::String(body.query.clone()),
    );
    if !variables.is_null() {
        object.insert("variables".to_string(), variables);
    }
    if let Some(operation_name) = body
        .operation_name
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        object.insert(
            "operationName".to_string(),
            serde_json::Value::String(operation_name.to_string()),
        );
    }

    serde_json::Value::Object(object).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::GraphQlBody;

    #[test]
    fn applies_common_variable_styles() {
        let variables = HashMap::from([
            ("base_url".to_string(), "https://example.com".to_string()),
            ("token".to_string(), "abc".to_string()),
        ]);

        assert_eq!(
            apply_variables("{{base_url}}/{{ token }}/{{_.token}}", &variables, true),
            "https://example.com/abc/abc"
        );
    }

    #[test]
    fn appends_query_parameters_with_encoding() {
        let mut url = "https://example.com/search?existing=1".to_string();
        append_query_parameter(&mut url, "q", "Ada Lovelace");

        assert_eq!(url, "https://example.com/search?existing=1&q=Ada+Lovelace");
    }

    #[test]
    fn appends_cookie_header_without_overwriting_existing_values() {
        let mut headers = HashMap::from([("Cookie".to_string(), "a=1".to_string())]);

        append_cookie_header(
            &mut headers,
            &[
                ("b".to_string(), "2".to_string()),
                ("".to_string(), "x".to_string()),
            ],
        );

        assert_eq!(headers.get("Cookie"), Some(&"a=1; b=2".to_string()));
    }

    #[test]
    fn encodes_graphql_variables_as_json_when_valid() {
        let encoded = encode_graphql_body(&GraphQlBody {
            query: "query User { user { id } }".to_string(),
            variables: Some(r#"{"id":"u_1"}"#.to_string()),
            operation_name: Some("User".to_string()),
        });
        let json: serde_json::Value = serde_json::from_str(&encoded).unwrap();

        assert_eq!(json["variables"]["id"], "u_1");
        assert_eq!(json["operationName"], "User");
    }
}
