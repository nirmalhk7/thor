use super::{
    json_path, BTreeMap, BackendEngine, ChainRunResult, ChainStep, ChainStepResult, HashMap,
};

impl BackendEngine {
    /// Execute a request chain end-to-end: resolve variables, send each step for
    /// real, capture response fields into the variable map, and thread them into
    /// downstream steps.
    pub fn run_chain(&self, steps: &[ChainStep]) -> Result<ChainRunResult, String> {
        if steps.is_empty() {
            return Err("Request chaining requires at least one step.".into());
        }
        self.resolve_chain(steps)?;
        let mut vars: HashMap<String, String> = HashMap::new();
        let mut results = Vec::new();
        let mut ok = true;
        for step in steps {
            let req = self.build_request(step.request.clone(), &vars);
            let resp = self.send_blocking(&req)?;
            let capture_errors = if step.captures.is_empty() {
                BTreeMap::new()
            } else {
                match serde_json::from_str(&resp.body) {
                    Ok(json) => self.apply_captures(step, &json, &mut vars),
                    Err(_) => step
                        .captures
                        .keys()
                        .map(|var| (var.clone(), "The response body is not valid JSON.".into()))
                        .collect(),
                }
            };
            let mut captured: Vec<_> = step
                .captures
                .keys()
                .filter(|var| !capture_errors.contains_key(*var))
                .cloned()
                .collect();
            captured.sort();
            let capture_failed = !capture_errors.is_empty();
            ok &= !capture_failed && (200..300).contains(&resp.status);
            results.push(ChainStepResult {
                name: step.name.clone(),
                status: resp.status,
                latency_ms: resp.latency_ms,
                captured,
                capture_errors,
            });
            // A later step may need a missing value or accidentally reuse an old value.
            if capture_failed {
                break;
            }
        }
        Ok(ChainRunResult {
            steps: results,
            vars,
            ok,
        })
    }

    // 6. Request Chaining ---------------------------------------------------
    /// Statically resolve which variables each step captures and validate that
    /// every `{{var}}` referenced downstream is produced by an earlier step.
    pub fn resolve_chain(&self, steps: &[ChainStep]) -> Result<Vec<String>, String> {
        let mut available: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut order = Vec::new();
        for step in steps {
            for var in referenced_vars(&step.request.url).into_iter().chain(
                step.request
                    .body
                    .as_deref()
                    .map(referenced_vars)
                    .unwrap_or_default(),
            ) {
                if !available.contains(&var) {
                    return Err(format!(
                        "step '{}' references '{{{{{}}}}}' before it is captured",
                        step.name, var
                    ));
                }
            }
            for key in step.captures.keys() {
                available.insert(key.clone());
            }
            order.push(step.name.clone());
        }
        Ok(order)
    }

    /// Apply captured variables and report any paths missing from the response.
    pub fn apply_captures(
        &self,
        step: &ChainStep,
        response_json: &serde_json::Value,
        vars: &mut HashMap<String, String>,
    ) -> BTreeMap<String, String> {
        let mut errors = BTreeMap::new();
        for (var, path) in &step.captures {
            if let Some(v) = json_path(response_json, path) {
                let s = match v {
                    serde_json::Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                vars.insert(var.clone(), s);
            } else {
                errors.insert(var.clone(), format!("JSON path '{path}' was not found."));
            }
        }
        errors
    }
}
fn referenced_vars(input: &str) -> Vec<String> {
    let mut vars = Vec::new();
    let mut rest = input;
    while let Some(start) = rest.find("{{") {
        if let Some(end) = rest[start + 2..].find("}}") {
            let name = rest[start + 2..start + 2 + end].trim().to_string();
            if !name.is_empty() {
                vars.push(name);
            }
            rest = &rest[start + 2 + end + 2..];
        } else {
            break;
        }
    }
    vars
}
