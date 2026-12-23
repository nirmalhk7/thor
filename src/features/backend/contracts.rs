use super::BackendEngine;
use serde_json::Value;

impl BackendEngine {
    // 3. Contract Validation ------------------------------------------------
    /// Check `type`, `required`, `properties`, and `items` on an object schema.
    /// Unsupported constraints and malformed schema definitions are reported before
    /// evaluating the captured value.
    pub fn validate_contract(&self, value: &Value, schema: &Value) -> Vec<String> {
        let mut errs = Self::schema_definition_errors(schema, false, None);
        if errs.is_empty() {
            validate_json(value, schema, "$", &mut errs);
        }
        errs
    }

    pub(crate) fn schema_definition_errors(
        schema: &Value,
        allow_additional_properties: bool,
        max_depth: Option<usize>,
    ) -> Vec<String> {
        let mut errors = Vec::new();
        validate_schema(
            schema,
            "$",
            0,
            max_depth,
            allow_additional_properties,
            &mut errors,
        );
        errors
    }

    pub(crate) fn schema_type_matches(value: &Value, expected: &str) -> bool {
        match expected {
            "integer" => {
                value.is_i64()
                    || value.is_u64()
                    || value.as_f64().is_some_and(|number| number.fract() == 0.0)
            }
            "number" => value.is_number(),
            other => other == json_type_name(value),
        }
    }
}

fn validate_schema(
    schema: &Value,
    path: &str,
    depth: usize,
    max_depth: Option<usize>,
    allow_additional_properties: bool,
    errors: &mut Vec<String>,
) {
    if let Some(limit) = max_depth.filter(|limit| depth > *limit) {
        errors.push(format!("{path}: exceeded max schema depth {limit}"));
        return;
    }
    let Some(schema) = schema.as_object() else {
        errors.push(format!("{path}: schema must be an object"));
        return;
    };
    for (keyword, definition) in schema {
        match keyword.as_str() {
            "type" => match definition.as_str() {
                Some("object" | "array" | "string" | "number" | "integer" | "boolean" | "null") => {
                }
                Some(kind) => errors.push(format!("{path}: unsupported schema type '{kind}'")),
                None => errors.push(format!("{path}: schema type must be a string")),
            },
            "required" => {
                if !definition
                    .as_array()
                    .is_some_and(|keys| keys.iter().all(Value::is_string))
                {
                    errors.push(format!("{path}: 'required' must be an array of strings"));
                }
            }
            "properties" => {
                if let Some(properties) = definition.as_object() {
                    for (key, subschema) in properties {
                        validate_schema(
                            subschema,
                            &format!("{path}.properties.{key}"),
                            depth + 1,
                            max_depth,
                            allow_additional_properties,
                            errors,
                        );
                    }
                } else {
                    errors.push(format!("{path}: 'properties' must be an object"));
                }
            }
            "additionalProperties" if allow_additional_properties && definition.is_boolean() => {}
            "items" | "additionalProperties"
                if keyword == "items" || allow_additional_properties =>
            {
                validate_schema(
                    definition,
                    &format!("{path}.{keyword}"),
                    depth + 1,
                    max_depth,
                    allow_additional_properties,
                    errors,
                );
            }
            // Schema identity and annotations do not constrain the instance.
            "$schema" | "$id" | "$comment" | "title" | "description" => {
                if !definition.is_string() {
                    errors.push(format!("{path}: '{keyword}' must be a string"));
                }
            }
            "examples" => {
                if !definition.is_array() {
                    errors.push(format!("{path}: '{keyword}' must be an array"));
                }
            }
            "readOnly" | "writeOnly" | "deprecated" => {
                if !definition.is_boolean() {
                    errors.push(format!("{path}: '{keyword}' must be a boolean"));
                }
            }
            "default" => {}
            _ => errors.push(format!("{path}: unsupported schema keyword '{keyword}'")),
        }
    }
}

fn validate_json(value: &Value, schema: &Value, path: &str, errs: &mut Vec<String>) {
    if let Some(expected) = schema.get("type").and_then(|t| t.as_str()) {
        if !BackendEngine::schema_type_matches(value, expected) {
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
    let Some(props) = schema.get("properties").and_then(|p| p.as_object()) else {
        return;
    };
    for (key, sub_schema) in props {
        if let Some(value) = obj.get(key) {
            validate_json(value, sub_schema, &format!("{path}.{key}"), errs);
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
