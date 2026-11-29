use serde_json::Value;

use super::commands::encode;

const MAX_REQUEST_BYTES: usize = 256 * 1024;

pub(super) fn inspect_request(mut body: Value) -> Result<Value, String> {
    if serde_json::to_vec(&body)
        .map_err(|_| "Invalid request JSON")?
        .len()
        > MAX_REQUEST_BYTES
    {
        return Err("Use request JSON no larger than 256 KiB.".into());
    }
    if !body
        .get("model")
        .and_then(Value::as_str)
        .is_some_and(|model| !model.trim().is_empty())
    {
        return Err("Add a non-empty model name to the request body.".into());
    }

    let prompt = body.get("prompt").cloned();
    match (body.get_mut("messages"), prompt) {
        (Some(Value::Array(messages)), None) if !messages.is_empty() => {
            for (index, message) in messages.iter_mut().enumerate() {
                normalize_message(message).map_err(|error| {
                    format!("Message {} in the messages array: {error}", index + 1)
                })?;
            }
        }
        (None, Some(Value::String(prompt))) if !prompt.trim().is_empty() => {}
        _ => {
            return Err(
                "Supply either a text prompt or a non-empty messages array with a role and text content for each message."
                    .into(),
            )
        }
    }

    let summary = crate::AppState::global()
        .features()
        .ai()
        .inspect_request(&body);
    encode(summary)
}

fn normalize_message(message: &mut Value) -> Result<(), String> {
    if !message
        .get("role")
        .and_then(Value::as_str)
        .is_some_and(|role| !role.trim().is_empty())
    {
        return Err("Add a non-empty role.".into());
    }

    match message.get_mut("content") {
        Some(Value::String(_)) => Ok(()),
        Some(Value::Array(parts)) if !parts.is_empty() => {
            let mut joined = String::new();
            for (index, part) in parts.iter().enumerate() {
                let text = part.get("text").and_then(Value::as_str);
                match (part.get("type").and_then(Value::as_str), text) {
                    (Some("text"), Some(text)) => joined.push_str(text),
                    _ => return Err(format!(
                        "Content part {} must have type text and a string text field. Remove unsupported parts to inspect this request.",
                        index + 1
                    )),
                }
            }
            message["content"] = Value::String(joined);
            Ok(())
        }
        _ => Err("Content must be a string or a non-empty array of text parts.".into()),
    }
}
