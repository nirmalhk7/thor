use super::{AiEngine, JsonSchemaGuardReport};
use crate::features::backend::BackendEngine;
use serde_json::{Map, Value};

impl AiEngine {
    /// Check `type`, `required`, `properties`, `items`, and `additionalProperties`.
    /// Schema definition errors include branches absent from the captured value.
    pub fn json_schema_guard(&self, value: &Value, schema: &Value) -> JsonSchemaGuardReport {
        const MAX_DEPTH: usize = 32;
        let mut errors = BackendEngine::schema_definition_errors(schema, true, Some(MAX_DEPTH));
        if errors.is_empty() {
            validate_json_schema_min(value, schema, "$", &mut errors);
        }
        JsonSchemaGuardReport {
            ok: errors.is_empty(),
            errors,
        }
    }
}

fn validate_json_schema_min(value: &Value, schema: &Value, path: &str, errors: &mut Vec<String>) {
    if let Some(expected) = schema.get("type").and_then(Value::as_str) {
        if !BackendEngine::schema_type_matches(value, expected) {
            errors.push(format!("{path}: expected {expected}"));
            return;
        }
    }
    match value {
        Value::Object(object) => validate_object(object, schema, path, errors),
        Value::Array(array) => {
            if let Some(items) = schema.get("items") {
                for (index, value) in array.iter().enumerate() {
                    validate_json_schema_min(value, items, &format!("{path}[{index}]"), errors);
                }
            }
        }
        _ => {}
    }
}

fn validate_object(
    object: &Map<String, Value>,
    schema: &Value,
    path: &str,
    errors: &mut Vec<String>,
) {
    if let Some(required) = schema.get("required").and_then(Value::as_array) {
        for key in required.iter().filter_map(Value::as_str) {
            if !object.contains_key(key) {
                errors.push(format!("{path}: missing required '{key}'"));
            }
        }
    }
    let properties = schema.get("properties").and_then(Value::as_object);
    if let Some(properties) = properties {
        for (key, subschema) in properties {
            if let Some(value) = object.get(key) {
                validate_json_schema_min(value, subschema, &format!("{path}.{key}"), errors);
            }
        }
    }
    let Some(additional) = schema.get("additionalProperties") else {
        return;
    };
    for (key, value) in object {
        if properties.is_some_and(|properties| properties.contains_key(key)) {
            continue;
        }
        match additional {
            Value::Bool(false) => {
                errors.push(format!("{path}: additional property '{key}' not allowed"))
            }
            Value::Object(_) => {
                validate_json_schema_min(value, additional, &format!("{path}.{key}"), errors)
            }
            _ => {}
        }
    }
}
