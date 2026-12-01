use super::{AiEngine, JsonSchemaGuardReport};
use crate::features::backend::contracts::validate_schema_value;

impl AiEngine {
    pub fn json_schema_guard(
        &self,
        value: &serde_json::Value,
        schema: &serde_json::Value,
    ) -> JsonSchemaGuardReport {
        let errors = validate_schema_value(value, schema);
        JsonSchemaGuardReport {
            ok: errors.is_empty(),
            errors,
        }
    }
}
