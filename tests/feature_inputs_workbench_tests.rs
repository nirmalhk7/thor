use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};
use thor::{
    api::HttpService,
    projects::ProjectStore,
    workbench::{command_allowed, Workbench, WorkbenchCommand, TOOLS_URL},
};

#[tokio::test]
async fn control_center_catalog_examples_run_through_the_workbench() {
    let path = std::env::temp_dir().join(format!(
        "thor-feature-inputs-{}.sqlite3",
        std::process::id()
    ));
    let store = ProjectStore::open(&path).unwrap();
    let http = HttpService::new().unwrap();
    let workbench = Workbench::new(&http, &store);
    let response = workbench
        .execute(WorkbenchCommand::FeatureList)
        .await
        .unwrap();
    let rows = response.as_array().unwrap();
    assert_eq!(rows.len(), thor::features::FeatureId::ALL.len());

    // These handlers have no useful fixture-only path, require prior state, or
    // alter the profile. Keep them out of the automatic example runner.
    let no_examples = [
        "api-workbench",
        "authz-matrix-tests",
        "fuzz-repeater",
        "header-contract-fuzzer",
        "identity-fixtures",
        "idor-matrix",
        "oob-listener",
        "performance-sla",
        "quarantine-policy",
        "request-chaining",
        "session-fixation-lab",
        "ssrf-lab-harness",
    ];
    // Other mixed-mode handlers must keep the example on the recorded path.
    let fixture_only_keys = BTreeMap::from([
        ("flake-radar", "scenario"),
        ("model-comparison", "endpoints"),
        ("pagination-auditor", "urls"),
        ("race-window-repeater", "live"),
        ("rate-limit-probe", "url"),
    ]);
    let mut examples_by_domain = BTreeMap::new();
    let mut missing_examples = BTreeSet::new();
    let representative_results = BTreeMap::from([
        ("css-cascade", ("/0/winning_selector", json!(".primary"))),
        ("trace-adjacency", ("/edges/web/0", json!("catalog"))),
        ("response-diff", ("/added_lines/0", json!("published"))),
        ("perf-budgets", ("/checked", json!(2))),
        ("contract-testing", ("/satisfied", json!(true))),
        ("streaming-slo-gates", ("/passed", json!(true))),
    ]);
    for row in rows {
        let slug = row["slug"].as_str().unwrap();
        let contract = &row["input"];
        let fields = contract["fields"].as_array().unwrap();
        let mut field_names = BTreeSet::new();
        for field in fields {
            for key in ["name", "type", "requirement", "description"] {
                assert!(
                    !field[key].as_str().unwrap().trim().is_empty(),
                    "{slug}: {key}"
                );
            }
            assert!(
                field_names.insert(field["name"].as_str().unwrap()),
                "{slug}"
            );
        }
        if no_examples.contains(&slug) {
            assert!(contract.get("example").is_none(), "{slug}");
            assert!(!contract["note"].as_str().unwrap().is_empty(), "{slug}");
            missing_examples.insert(slug);
            continue;
        }
        let example = contract["example"].as_object().expect(slug);
        if fields.is_empty() {
            assert!(contract["note"].as_str().is_some(), "{slug}");
        }
        if let Some(key) = fixture_only_keys.get(slug) {
            assert!(!example.contains_key(*key), "{slug}: {key}");
        }
        for key in [
            "from_active_tab",
            "from_network",
            "from_tamper",
            "lab_consent",
            "execute",
        ] {
            assert!(!example.contains_key(key), "{slug}: {key}");
        }
        for key in example.keys() {
            assert!(
                field_names.contains(key.as_str()),
                "{slug}: missing field {key}"
            );
        }
        if matches!(
            slug,
            "webhook-sink" | "live-stub-server" | "sse-ws-server-lab"
        ) {
            assert!(
                !example.contains_key("op"),
                "{slug}: example must use report mode"
            );
        }
        let command = WorkbenchCommand::FeatureInvoke {
            slug: slug.to_owned(),
            payload: Value::Object(example.clone()),
        };
        assert!(command_allowed(TOOLS_URL, true, &command), "{slug}");
        let report = workbench
            .execute(command)
            .await
            .unwrap_or_else(|error| panic!("{slug}: {error}"));
        assert_eq!(report["slug"], slug);
        assert!(report.get("result").is_some(), "{slug}");
        if let Some((pointer, expected)) = representative_results.get(slug) {
            assert_eq!(report["result"].pointer(pointer), Some(expected), "{slug}");
        }
        *examples_by_domain
            .entry(row["category"].as_str().unwrap())
            .or_insert(0) += 1;
    }
    assert_eq!(missing_examples, BTreeSet::from(no_examples));
    assert_eq!(examples_by_domain.len(), 6);
    assert!(examples_by_domain.values().all(|count| *count > 0));

    for (slug, payload, field) in [
        (
            "css-cascade",
            json!({"declarations":[{"selector":"button","property":"color"}]}),
            "value",
        ),
        (
            "contract-testing",
            json!({"interactions":"missing array"}),
            "interactions",
        ),
        ("streaming-slo-gates", json!({"ttft_ms":"fast"}), "ttft_ms"),
    ] {
        let error = workbench
            .execute(WorkbenchCommand::FeatureInvoke {
                slug: slug.into(),
                payload,
            })
            .await
            .unwrap_err();
        assert!(error.contains(field), "{slug}: {error}");
    }
    drop(store);
    let _ = std::fs::remove_file(path);
}
