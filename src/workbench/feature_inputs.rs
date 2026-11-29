use std::{collections::BTreeMap, sync::OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::features::{FeatureEngine, FeatureStatusReport};

use super::commands::encode;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct InputField {
    name: String,
    #[serde(rename = "type")]
    kind: String,
    requirement: String,
    description: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct InputContract {
    fields: Vec<InputField>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    example: Option<Map<String, Value>>,
}

#[derive(Serialize)]
struct CatalogEntry<'a> {
    #[serde(flatten)]
    status: FeatureStatusReport,
    input: &'a InputContract,
}

pub(super) fn list(engine: &FeatureEngine) -> Result<Value, String> {
    static CONTRACTS: OnceLock<Result<BTreeMap<String, InputContract>, serde_json::Error>> =
        OnceLock::new();
    let contracts = CONTRACTS
        .get_or_init(|| serde_json::from_str(include_str!("feature_inputs.json")))
        .as_ref()
        .map_err(|error| format!("Could not read the feature input catalog: {error}"))?;
    let entries = engine
        .status_report()
        .into_iter()
        .map(|status| {
            let input = contracts
                .get(&status.slug)
                .ok_or_else(|| format!("Missing input contract for {}", status.slug))?;
            Ok(CatalogEntry { status, input })
        })
        .collect::<Result<Vec<_>, String>>()?;
    if entries.len() != contracts.len() {
        return Err("The feature input catalog contains unregistered entries.".into());
    }
    encode(entries)
}
