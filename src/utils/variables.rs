use std::collections::HashMap;

pub fn substitute(input: &str, variables: &HashMap<String, String>) -> String {
    expand(input, variables, false)
}

/// Percent-encode a scalar URL component, never the separators of the template.
pub(crate) fn url_component(value: &str) -> String {
    use std::fmt::Write;
    let mut result = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            result.push(char::from(byte));
        } else {
            write!(result, "%{byte:02X}").expect("writing to String");
        }
    }
    result
}

pub(crate) fn expand(input: &str, variables: &HashMap<String, String>, url_params: bool) -> String {
    fn resolve(
        input: &str,
        variables: &HashMap<String, String>,
        stack: &mut Vec<String>,
        remaining: &mut usize,
        nodes: &mut usize,
        url_params: bool,
    ) -> Option<String> {
        if *nodes == 0 || input.len() > *remaining {
            return None;
        }
        *nodes -= 1;
        *remaining -= input.len();
        let mut rest = input;
        let mut result = String::new();
        while let Some(start) = rest.find("{{") {
            result.push_str(&rest[..start]);
            let Some(end) = rest[start + 2..].find("}}") else {
                result.push_str(&rest[start..]);
                return Some(result);
            };
            let end = start + 2 + end;
            let key = rest[start + 2..end].trim();
            if let Some(value) = variables
                .get(key)
                .filter(|_| stack.len() < 16 && !stack.iter().any(|entry| entry == key))
            {
                stack.push(key.to_string());
                let resolved = resolve(value, variables, stack, remaining, nodes, false)?;
                if url_params && !resolved.contains("{{") {
                    let extra = resolved
                        .bytes()
                        .filter(|b| !b.is_ascii_alphanumeric() && !b"-._~".contains(b))
                        .count()
                        * 2;
                    *remaining = remaining.checked_sub(extra)?;
                    result.push_str(&url_component(&resolved));
                } else {
                    result.push_str(&resolved);
                }
                stack.pop();
            } else {
                result.push_str(&rest[start..end + 2]);
            }
            rest = &rest[end + 2..];
        }
        result.push_str(rest);
        Some(result)
    }
    // Preserve the original tokens on excessive expansion rather than allocating
    // unbounded output or silently sending a truncated value.
    resolve(
        input,
        variables,
        &mut Vec::new(),
        &mut (16 * 1024 * 1024),
        &mut 100_000,
        url_params,
    )
    .unwrap_or_else(|| input.to_string())
}
