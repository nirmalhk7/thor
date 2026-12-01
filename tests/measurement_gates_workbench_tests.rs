use serde_json::json;
use thor::{
    api::HttpService,
    projects::ProjectStore,
    workbench::{Workbench, WorkbenchCommand},
};

#[tokio::test]
async fn compression_media_and_vitals_require_applicable_evidence() {
    let path = std::env::temp_dir().join(format!(
        "thor-measured-gates-{}.sqlite3",
        std::process::id()
    ));
    let store = ProjectStore::open(&path).unwrap();
    let http = HttpService::new().unwrap();
    let engine = Workbench::new(&http, &store);
    let run = |slug: &str, payload| {
        engine.execute(WorkbenchCommand::FeatureInvoke {
            slug: slug.into(),
            payload,
        })
    };
    for (slug, payload) in [
        ("compression-budget", json!({"entries":[]})),
        (
            "compression-budget",
            json!({"entries":[{"url":"fixture","transfer_bytes":0,"decoded_bytes":10}]}),
        ),
        ("media-weight-gate", json!({"resources":[]})),
        (
            "media-weight-gate",
            json!({"resources":[{"url":"fixture","media_type":"other","bytes":10}]}),
        ),
    ] {
        let response = run(slug, payload).await.unwrap();
        assert_eq!(response["result"]["checked"], 0, "{slug}");
        assert_eq!(response["result"]["passed"], false, "{slug}");
    }
    for (slug, payload) in [
        (
            "compression-budget",
            json!({"entries": [], "max_transfer_bytes":10}),
        ),
        (
            "media-weight-gate",
            json!({"resources": [], "max_transfer_bytes":10}),
        ),
    ] {
        assert!(run(slug, payload)
            .await
            .unwrap_err()
            .contains("max_transfer_bytes"));
    }
    for (ratio, passed) in [(2.0, true), (1.0, false)] {
        let report = run("compression-budget", json!({"entries":[{"url":"fixture","transfer_bytes":10,"decoded_bytes":20}],"max_inflation_ratio":ratio})).await.unwrap();
        assert_eq!(report["result"]["checked"], 1);
        assert_eq!(report["result"]["passed"], passed);
    }
    for (bytes, passed) in [(5, true), (15, false)] {
        let report = run("media-weight-gate", json!({"resources":[{"url":"fixture","media_type":"image","bytes":bytes}],"max_image_bytes":10})).await.unwrap();
        assert_eq!(report["result"]["checked"], 1);
        assert_eq!(report["result"]["passed"], passed);
    }

    let catalog = engine.execute(WorkbenchCommand::FeatureList).await.unwrap();
    let mut payload = catalog
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["slug"] == "real-vitals-gates")
        .unwrap()["input"]["example"]
        .clone();
    payload["budgets"] = json!({});
    assert!(run("real-vitals-gates", payload.clone())
        .await
        .unwrap_err()
        .contains("threshold"));
    payload["budgets"] = json!({"max_p95_latency_ms":1});
    assert!(run("real-vitals-gates", payload.clone())
        .await
        .unwrap_err()
        .contains("max_p95_latency_ms"));
    for (lcp, passed) in [(1000, true), (5000, false)] {
        payload["vitals"]["lcp_ms"] = json!(lcp);
        payload["budgets"] = json!({"max_lcp_ms":2500});
        let report = run("real-vitals-gates", payload.clone()).await.unwrap();
        assert_eq!(report["result"]["checked"], 1);
        assert_eq!(report["result"]["passed"], passed);
    }
    payload["vitals"]["synthetic"] = json!(true);
    assert!(run("real-vitals-gates", payload)
        .await
        .unwrap_err()
        .contains("measured browser vitals"));
    drop(store);
    let _ = std::fs::remove_file(path);
}
