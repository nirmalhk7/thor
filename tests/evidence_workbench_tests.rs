use serde_json::{json, Value};
use thor::{
    api::HttpService,
    projects::ProjectStore,
    workbench::{command_allowed, Workbench, WorkbenchCommand},
};

async fn invoke(workbench: &Workbench<'_>, slug: &str, payload: Value) -> Result<Value, String> {
    let command = WorkbenchCommand::FeatureInvoke {
        slug: slug.to_owned(),
        payload,
    };
    assert!(command_allowed(
        &format!("thor://workbench/tools#{slug}"),
        true,
        &command
    ));
    workbench.execute(command).await
}

fn store_path(test: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("thor-{test}-{}.sqlite3", std::process::id()))
}

#[tokio::test]
async fn compression_and_media_gates_require_measurements() {
    let service = HttpService::new().unwrap();
    let path = store_path("media-compression");
    let store = ProjectStore::open(&path).unwrap();
    let workbench = Workbench::new(&service, &store);

    for (slug, payload, reason) in [
        ("compression-budget", json!({"entries": []}), "transfer"),
        (
            "compression-budget",
            json!({"entries": [{"url": "/cached.js", "transfer_bytes": 0, "decoded_bytes": 1000}]}),
            "transfer",
        ),
        ("media-weight-gate", json!({"resources": []}), "resources"),
    ] {
        assert!(invoke(&workbench, slug, payload)
            .await
            .unwrap_err()
            .contains(reason));
    }

    for (threshold, passed) in [(4, true), (2, false)] {
        let result = invoke(&workbench, "compression-budget", json!({
            "entries": [{"url": "/app.js", "transfer_bytes": 1000, "decoded_bytes": 3000, "content_encoding": "br"}],
            "max_inflation_ratio": threshold
        })).await.unwrap();
        assert_eq!(result["result"]["passed"], passed);
    }
    for (threshold, passed) in [(1000, true), (100, false)] {
        let result = invoke(
            &workbench,
            "media-weight-gate",
            json!({
                "resources": [{"url": "/hero.webp", "bytes": 500, "media_type": "image"}],
                "max_image_bytes": threshold
            }),
        )
        .await
        .unwrap();
        assert_eq!(result["result"]["passed"], passed);
    }
    drop(store);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn compression_and_media_gates_reject_malformed_thresholds() {
    let service = HttpService::new().unwrap();
    let path = store_path("invalid-budgets");
    let store = ProjectStore::open(&path).unwrap();
    let workbench = Workbench::new(&service, &store);
    let entries = json!({
        "entries": [{"url": "/app.js", "transfer_bytes": 1000, "decoded_bytes": 3000, "content_encoding": "br"}],
        "max_inflation_ratio": "2"
    });
    let compression = invoke(&workbench, "compression-budget", entries).await;
    let media = ["max_image_bytes", "max_video_bytes", "max_lcp_media_bytes"];
    let mut media_results = Vec::new();
    for field in media {
        let mut payload = json!({
            "resources": [{"url": "/hero.webp", "bytes": 500, "media_type": "image"}]
        });
        payload[field] = json!("100");
        media_results.push((
            field,
            invoke(&workbench, "media-weight-gate", payload).await,
        ));
    }
    assert!(compression.unwrap_err().contains("max_inflation_ratio"));
    for (field, result) in media_results {
        assert!(result.unwrap_err().contains(field));
    }
    drop(store);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn real_vitals_gates_check_only_supported_thresholds_against_measured_data() {
    let service = HttpService::new().unwrap();
    let path = store_path("vitals");
    let store = ProjectStore::open(&path).unwrap();
    let workbench = Workbench::new(&service, &store);
    let mut payload = json!({
        "vitals": {
            "lcp_ms": 1300, "inp_ms": 90, "fid_ms": 15, "cls": 0.02, "fcp_ms": 700,
            "ttfb_ms": 200, "tbt_ms": 50, "dom_content_loaded_ms": 600, "dom_interactive_ms": 650
        },
        "budgets": {}
    });
    let result = invoke(&workbench, "real-vitals-gates", payload.clone())
        .await
        .unwrap();
    assert_eq!(result["result"]["passed"], false);
    assert!(result["result"]["failures"][0]
        .as_str()
        .unwrap()
        .contains("threshold"));

    for budgets in [
        json!({"max_p95_latency_ms": 1}),
        json!({"max_lcp_ms": 2000, "max_lcp": 2000}),
    ] {
        payload["budgets"] = budgets;
        assert!(invoke(&workbench, "real-vitals-gates", payload.clone())
            .await
            .unwrap_err()
            .contains("Unsupported"));
    }

    for (threshold, passed) in [(2000, true), (1000, false)] {
        payload["budgets"] = json!({"max_lcp_ms": threshold});
        let result = invoke(&workbench, "real-vitals-gates", payload.clone())
            .await
            .unwrap();
        assert_eq!(result["result"]["passed"], passed);
    }
    payload["budgets"] = json!({"max_lcp_ms": 2000});
    payload["vitals"]["synthetic"] = json!(true);
    let result = invoke(&workbench, "real-vitals-gates", payload)
        .await
        .unwrap();
    assert_eq!(result["result"]["passed"], false);
    assert!(result["result"]["failures"][0]
        .as_str()
        .unwrap()
        .contains("measured"));
    drop(store);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn replay_comparisons_need_at_least_two_runs() {
    let service = HttpService::new().unwrap();
    let path = store_path("determinism");
    let store = ProjectStore::open(&path).unwrap();
    let workbench = Workbench::new(&service, &store);
    for slug in ["determinism-harness", "deterministic-replay"] {
        for outputs in [json!([]), json!(["only one"])] {
            assert!(invoke(&workbench, slug, json!({"outputs": outputs}))
                .await
                .unwrap_err()
                .contains("two"));
        }

        for (outputs, deterministic) in [
            (json!(["repeat", "repeat"]), true),
            (json!(["first", "second"]), false),
        ] {
            let result = invoke(&workbench, slug, json!({"outputs": outputs}))
                .await
                .unwrap();
            assert_eq!(result["result"]["runs"], 2);
            assert_eq!(result["result"]["deterministic"], deterministic);
        }
    }
    let result = invoke(&workbench, "determinism-harness", json!({"op": "controls"}))
        .await
        .unwrap();
    assert!(result["result"]["cdp_commands"].is_array());
    drop(store);
    std::fs::remove_file(path).unwrap();
}
