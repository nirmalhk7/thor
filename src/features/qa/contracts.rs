use super::{
    ActualInteraction, ContractDriftChange, ContractDriftReport, ContractInteraction,
    ContractResult, QaEngine,
};

impl QaEngine {
    // 7. Contract Testing ---------------------------------------------------
    pub fn verify_contract(
        &self,
        interactions: &[ContractInteraction],
        actuals: &[ActualInteraction],
    ) -> ContractResult {
        let mut failures = Vec::new();
        let mut verified = 0;
        let backend = crate::features::backend::BackendEngine::new();
        for expected in interactions {
            let mut matched = actuals
                .iter()
                .filter(|a| {
                    a.method.eq_ignore_ascii_case(&expected.method) && a.path == expected.path
                })
                .peekable();
            if matched.peek().is_none() {
                failures.push(format!(
                    "no actual interaction for {} {}",
                    expected.method, expected.path
                ));
                continue;
            }
            verified += 1;
            for actual in matched {
                if actual.status != expected.expected_status {
                    failures.push(format!(
                        "{} {}: status {} != expected {}",
                        expected.method, expected.path, actual.status, expected.expected_status
                    ));
                }
                if let Some(schema) = &expected.response_schema {
                    let Some(body) = &actual.body else {
                        failures.push(format!(
                            "{} {}: observed response body is missing; expected JSON to validate",
                            expected.method, expected.path
                        ));
                        continue;
                    };
                    for error in backend.validate_contract(body, schema) {
                        failures.push(format!("{} {}: {}", expected.method, expected.path, error));
                    }
                }
            }
        }
        ContractResult {
            satisfied: failures.is_empty(),
            failures,
            verified,
        }
    }

    /// Diff a baseline contract against live traffic / OpenAPI-shaped actuals and
    /// report breaking changes (removed paths, status shifts, schema breaks).
    pub fn contract_drift_gate(
        &self,
        baseline: &[ContractInteraction],
        live: &[ActualInteraction],
    ) -> ContractDriftReport {
        let mut changes = Vec::new();
        let backend = crate::features::backend::BackendEngine::new();
        for expected in baseline {
            let mut matched = live
                .iter()
                .filter(|a| {
                    a.method.eq_ignore_ascii_case(&expected.method) && a.path == expected.path
                })
                .peekable();
            let path = format!("{} {}", expected.method, expected.path);
            if matched.peek().is_none() {
                changes.push(ContractDriftChange {
                    path,
                    kind: "removed".into(),
                    detail: "baseline interaction missing from live traffic".into(),
                    breaking: true,
                });
                continue;
            }
            for actual in matched {
                if actual.status != expected.expected_status {
                    changes.push(ContractDriftChange {
                        path: path.clone(),
                        kind: "status-changed".into(),
                        detail: format!("{} → {}", expected.expected_status, actual.status),
                        breaking: true,
                    });
                }
                if let Some(schema) = &expected.response_schema {
                    let Some(body) = &actual.body else {
                        changes.push(ContractDriftChange {
                            path: path.clone(),
                            kind: "missing-body".into(),
                            detail: "observed response body is missing; expected JSON to validate"
                                .into(),
                            breaking: true,
                        });
                        continue;
                    };
                    for error in backend.validate_contract(body, schema) {
                        changes.push(ContractDriftChange {
                            path: path.clone(),
                            kind: "schema-breaking".into(),
                            detail: error,
                            breaking: true,
                        });
                    }
                }
            }
        }
        for actual in live {
            let known = baseline
                .iter()
                .any(|b| b.method.eq_ignore_ascii_case(&actual.method) && b.path == actual.path);
            if !known {
                changes.push(ContractDriftChange {
                    path: format!("{} {}", actual.method, actual.path),
                    kind: "added".into(),
                    detail: "live path not in baseline contract".into(),
                    breaking: false,
                });
            }
        }
        ContractDriftReport {
            breaking: changes.iter().any(|c| c.breaking),
            changes,
            baseline_count: baseline.len(),
            live_count: live.len(),
        }
    }
}
