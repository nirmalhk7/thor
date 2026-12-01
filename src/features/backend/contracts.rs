use super::BackendEngine;
use serde_json::Value;

impl BackendEngine {
    // 3. Contract Validation ------------------------------------------------
    /// Validate against Thor's supported JSON Schema subset. Returns schema
    /// definition errors or value violations.
    pub fn validate_contract(
        &self,
        value: &serde_json::Value,
        schema: &serde_json::Value,
    ) -> Vec<String> {
        validate_schema_value(value, schema)
    }
}
pub(in crate::features) fn validate_schema_value(value: &Value, schema: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    // Inspect the complete schema before matching values so absent optional
    // properties and empty arrays cannot hide invalid or over-deep schemas.
    check_schema(schema, "$", 0, &mut errors);
    if errors.is_empty() {
        validate_json(value, schema, "$", &mut errors);
    }
    errors
}

fn check_schema(schema: &Value, path: &str, depth: usize, errors: &mut Vec<String>) {
    const MAX_DEPTH: usize = 32;
    if depth > MAX_DEPTH {
        errors.push(format!("{path}: schema exceeds maximum depth {MAX_DEPTH}"));
        return;
    }
    if schema.is_boolean() {
        return;
    }
    let Some(keywords) = schema.as_object() else {
        errors.push(format!("{path}: schema must be an object or boolean"));
        return;
    };
    for (name, value) in keywords {
        let location = format!("{path}.{name}");
        match name.as_str() {
            "type" => {
                if !matches!(
                    value.as_str(),
                    Some("null" | "boolean" | "number" | "integer" | "string" | "array" | "object")
                ) {
                    errors.push(format!("{location}: expected one supported JSON type name"));
                }
            }
            "required" => {
                let Some(keys) = value.as_array() else {
                    errors.push(format!("{location}: expected an array of unique strings"));
                    continue;
                };
                let mut seen = std::collections::HashSet::new();
                for (index, key) in keys.iter().enumerate() {
                    match key.as_str() {
                        Some(name) if seen.insert(name) => {}
                        Some(name) => errors.push(format!(
                            "{location}[{index}]: duplicate required property '{name}'"
                        )),
                        None => errors.push(format!(
                            "{location}[{index}]: expected a property name string"
                        )),
                    }
                }
            }
            "properties" => match value.as_object() {
                Some(properties) => {
                    for (key, child) in properties {
                        check_schema(child, &format!("{location}.{key}"), depth + 1, errors);
                    }
                }
                None => errors.push(format!("{location}: expected an object of schemas")),
            },
            "items" | "additionalProperties" => check_schema(value, &location, depth + 1, errors),
            _ => errors.push(format!("{location}: unsupported schema keyword")),
        }
    }
}

fn validate_json(
    value: &serde_json::Value,
    schema: &serde_json::Value,
    path: &str,
    errs: &mut Vec<String>,
) {
    if let Some(allow) = schema.as_bool() {
        if !allow {
            errs.push(format!("{path}: value is disallowed by the schema"));
        }
        return;
    }
    if let Some(expected) = schema.get("type").and_then(|t| t.as_str()) {
        if !matches_type(value, expected) {
            errs.push(format!(
                "{path}: expected {expected}, got {}",
                json_type_name(value)
            ));
            return;
        }
    }
    match value {
        serde_json::Value::Object(obj) => validate_object(obj, schema, path, errs),
        serde_json::Value::Array(arr) => validate_array(arr, schema, path, errs),
        _ => {}
    }
}

fn matches_type(value: &serde_json::Value, expected: &str) -> bool {
    match expected {
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        other => other == json_type_name(value),
    }
}

fn validate_object(
    obj: &serde_json::Map<String, serde_json::Value>,
    schema: &serde_json::Value,
    path: &str,
    errs: &mut Vec<String>,
) {
    if let Some(required) = schema.get("required").and_then(|r| r.as_array()) {
        for key in required.iter().filter_map(|r| r.as_str()) {
            if !obj.contains_key(key) {
                errs.push(format!("{path}: missing required property '{key}'"));
            }
        }
    }
    let properties = schema.get("properties").and_then(Value::as_object);
    if let Some(properties) = properties {
        for (key, sub_schema) in properties {
            if let Some(value) = obj.get(key) {
                validate_json(value, sub_schema, &format!("{path}.{key}"), errs);
            }
        }
    }
    if let Some(additional) = schema.get("additionalProperties") {
        for (key, value) in obj {
            if !properties.is_some_and(|properties| properties.contains_key(key)) {
                if additional == &Value::Bool(false) {
                    errs.push(format!("{path}: additional property '{key}' not allowed"));
                } else {
                    validate_json(value, additional, &format!("{path}.{key}"), errs);
                }
            }
        }
    }
}

fn validate_array(
    arr: &[serde_json::Value],
    schema: &serde_json::Value,
    path: &str,
    errs: &mut Vec<String>,
) {
    let Some(items) = schema.get("items") else {
        return;
    };
    for (i, value) in arr.iter().enumerate() {
        validate_json(value, items, &format!("{path}[{i}]"), errs);
    }
}

fn json_type_name(v: &serde_json::Value) -> &'static str {
    use serde_json::Value;
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}
