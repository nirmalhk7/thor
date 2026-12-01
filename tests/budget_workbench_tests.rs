use serde_json::json;
use thor::{
    api::HttpService,
    projects::ProjectStore,
    workbench::{Workbench, WorkbenchCommand},
};

#[tokio::test]
async fn control_center_budget_gates_require_measured_evidence() {
    let service = HttpService::new().unwrap();
    let path = std::env::temp_dir().join(format!(
        "thor-budget-workbench-{}.sqlite3",
        std::process::id()
    ));
    let store = ProjectStore::open(&path).unwrap();
    let workbench = Workbench::new(&service, &store);
    let invoke = |slug: &str, payload| {
        workbench.execute(WorkbenchCommand::FeatureInvoke {
            slug: slug.to_owned(),
            payload,
        })
    };

    let catalog = workbench
        .execute(WorkbenchCommand::FeatureList)
        .await
        .unwrap();
    let budgets = catalog
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["slug"] == "perf-budgets")
        .unwrap();
    let mut example = budgets["input"]["example"].clone();
    let report = invoke("perf-budgets", example.clone()).await.unwrap();
    assert_eq!(report["result"]["checked"], 2);
    assert_eq!(report["result"]["passed"], true);

    example["load"]["p95_latency_ms"] = json!(140);
    let report = invoke("perf-budgets", example.clone()).await.unwrap();
    assert_eq!(report["result"]["passed"], false);
    assert_eq!(
        report["result"]["violations"][0]["metric"],
        "p95_latency_ms"
    );
    example["load"]
        .as_object_mut()
        .unwrap()
        .remove("status_codes");
    assert!(invoke("perf-budgets", example)
        .await
        .unwrap_err()
        .contains("status_codes"));

    for payload in [
        json!({}),
        json!({"vitals": {}}),
        json!({"budgets": {}, "vitals": {"lcp_ms": 25}}),
    ] {
        assert!(invoke("perf-budgets", payload)
            .await
            .unwrap_err()
            .contains("Insufficient"));
    }
    assert!(
        invoke("perf-budgets", json!({"vitals": {"lcp_ms": "5000"}}))
            .await
            .unwrap_err()
            .contains("lcp_ms")
    );
    for (lcp_ms, passed) in [(1000, true), (5000, false)] {
        let report = invoke("perf-budgets", json!({"vitals": {"lcp_ms": lcp_ms}}))
            .await
            .unwrap();
        assert_eq!(report["result"]["checked"], 1);
        assert_eq!(report["result"]["passed"], passed);
    }

    for payload in [
        json!({}),
        json!({"ttft_ms": "700"}),
        json!({"ttft_ms": 700, "tokens_per_sec": 25}),
    ] {
        assert!(invoke("streaming-slo-gates", payload).await.is_err());
    }
    let flat = json!({"ttft_ms": 700, "tokens_per_sec": 25, "max_gap_ms": 100});
    let report = invoke("streaming-slo-gates", flat.clone()).await.unwrap();
    assert_eq!(report["result"]["passed"], false);
    let mut tuned = flat;
    tuned["ttft_budget_ms"] = json!(750);
    assert_eq!(
        invoke("streaming-slo-gates", tuned.clone()).await.unwrap()["result"]["passed"],
        true
    );
    tuned["ttft_budget_ms"] = json!("750");
    assert!(invoke("streaming-slo-gates", tuned)
        .await
        .unwrap_err()
        .contains("ttft_budget_ms"));

    let mut waterfall = json!({"ttft_ms": 10, "total_tokens": 3, "tokens_per_sec": 25,
        "inter_token_gaps_ms": [30, 40], "max_gap_ms": 40, "total_duration_ms": 80});
    assert_eq!(
        invoke("streaming-slo-gates", json!({"waterfall": waterfall}))
            .await
            .unwrap()["result"]["passed"],
        true
    );
    waterfall["total_tokens"] = json!(0);
    assert!(
        invoke("streaming-slo-gates", json!({"waterfall": waterfall}))
            .await
            .unwrap_err()
            .contains("no tokens")
    );
    drop(store);
    let _ = std::fs::remove_file(path);
}
