use serde_json::{json, Map, Value};

use crate::api::{RequestBody, RequestSpec};
use crate::projects::{DocumentKind, ProjectStore};

use super::commands::{encode, WorkbenchCommand};

pub(super) fn execute(store: &ProjectStore, command: WorkbenchCommand) -> Result<Value, String> {
    match command {
        WorkbenchCommand::ProjectList => encode(store.projects().map_err(message)?),
        WorkbenchCommand::ProjectCreate { name } => {
            encode(store.create_project(&name).map_err(message)?)
        }
        WorkbenchCommand::RequestList { project } => encode(
            store
                .documents(&project, Some(DocumentKind::Request))
                .map_err(message)?,
        ),
        WorkbenchCommand::RequestOpen { id } => {
            let document = store.document(&id).map_err(message)?;
            if document.kind != DocumentKind::Request {
                return Err("Document is not an API request".into());
            }
            let request: RequestSpec = serde_json::from_value(document.payload["request"].clone())
                .map_err(|_| "Invalid saved request".to_string())?;
            let checks = match document.payload.get("checks") {
                Some(value) => value
                    .as_object()
                    .ok_or("Invalid saved response checks")?
                    .clone(),
                None => Map::new(),
            };
            Ok(
                json!({"id":document.id,"revision":document.revision,"project":document.project_id,"title":document.title,"request":request,"checks":checks}),
            )
        }
        WorkbenchCommand::RequestImport { project, requests } => {
            if requests.is_empty() || requests.len() > 1_000 {
                return Err("Import must contain between 1 and 1,000 requests.".into());
            }
            let documents = requests
                .into_iter()
                .enumerate()
                .map(|(index, item)| {
                    let title = item.title.trim();
                    if title.is_empty() {
                        return Err(format!("Request {} must have a name.", index + 1));
                    }
                    let payload = request_payload(item.request, item.checks)
                        .map_err(|error| format!("Request {}: {error}", index + 1))?;
                    Ok((item.title, payload))
                })
                .collect::<Result<Vec<_>, String>>()?;
            let imported = store
                .create_documents(&project, DocumentKind::Request, documents)
                .map_err(message)?;
            Ok(json!({"imported":imported}))
        }
        WorkbenchCommand::RequestSave {
            project,
            title,
            request,
            checks,
            id,
            revision,
        } => {
            let payload = request_payload(request, checks)?;
            let document = match (id, revision) {
                (None, None) => {
                    store.create_document(&project, DocumentKind::Request, &title, payload)
                }
                (Some(id), Some(revision)) => {
                    let document = store.document(&id).map_err(message)?;
                    if document.project_id != project || document.kind != DocumentKind::Request {
                        return Err("Request does not belong to selected project".into());
                    }
                    store.update_document(&id, revision, &title, payload)
                }
                _ => return Err("Updating a request requires its identifier and revision".into()),
            }
            .map_err(message)?;
            encode(document)
        }
        _ => Err("Unsupported project operation".into()),
    }
}

fn request_payload(request: RequestSpec, checks: Map<String, Value>) -> Result<Value, String> {
    safe_to_save(&request)?;
    validate_checks(&checks)?;
    Ok(json!({"version":1,"request":request,"checks":checks}))
}

fn validate_checks(checks: &Map<String, Value>) -> Result<(), String> {
    for (name, value) in checks {
        match name.as_str() {
            "status" => {
                if !value.is_i64() && !value.is_u64() {
                    return Err("Expected status must be an integer.".into());
                }
            }
            "headers" => {
                let headers = value
                    .as_object()
                    .ok_or("Expected headers must be a JSON object of strings.")?;
                for (name, value) in headers {
                    let value = value
                        .as_str()
                        .ok_or("Expected headers must be a JSON object of strings.")?;
                    if secret_value(name, value) {
                        return Err(
                            "Remove literal credentials from response checks before saving.".into(),
                        );
                    }
                }
            }
            "json" => {
                if json_has_secret(value) {
                    return Err(
                        "Remove literal credentials from response checks before saving.".into(),
                    );
                }
            }
            _ => return Err("Checks may contain only status, headers, and json.".into()),
        }
    }
    Ok(())
}

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn sensitive(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "authorization"
            | "proxy-authorization"
            | "cookie"
            | "set-cookie"
            | "x-api-key"
            | "api_key"
            | "apikey"
            | "access_token"
            | "refresh_token"
            | "password"
            | "client_secret"
            | "token"
            | "secret"
    )
}

fn placeholder(value: &str) -> bool {
    let value = value.trim().strip_prefix("Bearer ").unwrap_or(value.trim());
    value.starts_with("{{") && value.ends_with("}}") && value.matches("{{").count() == 1
}

fn secret_value(name: &str, value: &str) -> bool {
    sensitive(name) && !value.is_empty() && !placeholder(value)
}

fn safe_to_save(request: &RequestSpec) -> Result<(), String> {
    let unsafe_headers = request
        .headers
        .iter()
        .chain(&request.query)
        .any(|header| secret_value(&header.name, &header.value));
    let url = reqwest::Url::parse(&request.url).ok();
    let unsafe_url = url.as_ref().is_some_and(|url| {
        !url.username().is_empty()
            || url.password().is_some()
            || url
                .query_pairs()
                .any(|(name, value)| secret_value(&name, &value))
    });
    let unsafe_body = match &request.body {
        RequestBody::Json { value } => json_has_secret(value),
        RequestBody::Form { entries } => entries
            .iter()
            .any(|header| secret_value(&header.name, &header.value)),
        RequestBody::Text { text, .. } => {
            serde_json::from_str(text).is_ok_and(|value| json_has_secret(&value))
        }
        _ => false,
    };
    if unsafe_headers || unsafe_url || unsafe_body {
        return Err(
            "Use credential references or variables for secrets before saving this request".into(),
        );
    }
    Ok(())
}

fn json_has_secret(value: &Value) -> bool {
    match value {
        Value::Object(values) => values.iter().any(|(name, value)| {
            value
                .as_str()
                .is_some_and(|value| secret_value(name, value))
                || json_has_secret(value)
        }),
        Value::Array(values) => values.iter().any(json_has_secret),
        _ => false,
    }
}
