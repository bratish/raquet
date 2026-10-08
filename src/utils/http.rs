use serde_json::Value;

pub fn format_response_body(content_type: &str, body: &str) -> String {
    match content_type.split(';').next().unwrap_or("").trim() {
        "application/json" => {
            if let Ok(json) = serde_json::from_str::<Value>(body) {
                serde_json::to_string_pretty(&json).unwrap_or_else(|_| body.to_string())
            } else {
                body.to_string()
            }
        }
        _ => body.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pretty_prints_json_response_with_charset() {
        let formatted = format_response_body(
            "application/json; charset=utf-8",
            r#"{"name":"Ada","roles":["admin"]}"#,
        );

        assert!(formatted.contains("\n"));
        assert!(formatted.contains("\"name\": \"Ada\""));
    }

    #[test]
    fn leaves_invalid_json_and_plain_text_unchanged() {
        assert_eq!(
            format_response_body("application/json", "{broken"),
            "{broken"
        );
        assert_eq!(
            format_response_body("text/plain", "{\"ok\":true}"),
            "{\"ok\":true}"
        );
    }
}
