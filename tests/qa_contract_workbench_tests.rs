use serde_json::{json, Value};
use thor::{
    api::HttpService,
    projects::ProjectStore,
    workbench::{command_allowed, Workbench, WorkbenchCommand},
};

async fn invoke_feature(
    engine: &Workbench<'_>,
    slug: &str,
    payload: Value,
) -> Result<Value, String> {
    let command = WorkbenchCommand::FeatureInvoke {
        slug: slug.into(),
        payload,
    };
    assert!(command_allowed(
        &format!("thor://workbench/tools#{slug}"),
        true,
        &command
    ));
    engine.execute(command).await
}

async fn invoke(engine: &Workbench<'_>, payload: Value) -> Result<Value, String> {
    invoke_feature(engine, "contract-testing", payload).await
}

fn fixture_path(case: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "thor-qa-workbench-{case}-{}.sqlite3",
        std::process::id()
    ))
}

#[tokio::test]
async fn launch_workflow_identifies_correct_widgets_and_rejects_contract_regressions() {
    let path = fixture_path("launch");
    let store = ProjectStore::open(&path).unwrap();
    let http = HttpService::new().unwrap();
    let engine = Workbench::new(&http, &store);
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/qa_response_contract.json")).unwrap();

    let passed = invoke(&engine, fixture.clone()).await.unwrap();
    assert_eq!(
        passed["result"],
        json!({"satisfied": true, "failures": [], "verified": 1})
    );

    let mut drifted = fixture.clone();
    drifted["actuals"][0]["status"] = json!(201);
    drifted["actuals"][0]["body"]["available"] = json!("yes");
    let report = invoke(&engine, drifted).await.unwrap();
    assert_eq!(
        report["result"],
        json!({
            "satisfied": false,
            "failures": [
                "GET /widgets/42: status 201 != expected 200",
                "GET /widgets/42: $.available: expected boolean, got string"
            ],
            "verified": 1
        })
    );

    let mut missing_or_null = fixture.clone();
    missing_or_null["actuals"][0]
        .as_object_mut()
        .unwrap()
        .remove("body");
    let missing = invoke(&engine, missing_or_null.clone()).await.unwrap();
    assert_eq!(missing["result"]["satisfied"], false);
    assert_eq!(
        missing["result"]["failures"][0],
        "GET /widgets/42: observed response body is missing; expected JSON to validate"
    );

    missing_or_null["interactions"][0]["response_schema"] = json!({"type":"null"});
    let still_missing = invoke(&engine, missing_or_null.clone()).await.unwrap();
    assert_eq!(still_missing["result"]["satisfied"], false);
    missing_or_null["actuals"][0]["body"] = Value::Null;
    let null_body = invoke(&engine, missing_or_null).await.unwrap();
    assert_eq!(null_body["result"]["satisfied"], true);

    let empty = invoke(&engine, json!({"interactions": [], "actuals": []})).await;
    assert!(empty
        .unwrap_err()
        .contains("at least one expected interaction"));
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn contract_testing_checks_every_matching_capture() {
    let path = fixture_path("capture");
    let store = ProjectStore::open(&path).unwrap();
    let http = HttpService::new().unwrap();
    let engine = Workbench::new(&http, &store);
    let interaction = json!({
        "description": "Read fixture", "method": "GET", "path": "/fixture",
        "expected_status": 200, "response_schema": {"type": "object", "required": ["ok"]}
    });
    let good = json!({"method": "get", "path": "/fixture", "status": 200, "body": {"ok": true}});
    let bad = json!({"method": "GET", "path": "/fixture", "status": 500, "body": {}});
    for captures in [[good.clone(), bad.clone()], [bad.clone(), good.clone()]] {
        let report = invoke(
            &engine,
            json!({"interactions": [interaction], "actuals": captures}),
        )
        .await
        .unwrap();
        assert_eq!(report["result"]["satisfied"], false);
        assert_eq!(report["result"]["verified"], 1);
        let failures = report["result"]["failures"].as_array().unwrap();
        assert_eq!(failures.len(), 2);
        assert!(failures[0].as_str().unwrap().contains("status 500"));
        assert!(failures[1].as_str().unwrap().contains("ok"));
    }
    let report = invoke(
        &engine,
        json!({"interactions": [interaction], "actuals": [good.clone(), good]}),
    )
    .await
    .unwrap();
    assert_eq!(report["result"]["satisfied"], true);
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn contract_drift_requires_observed_bodies_and_accepts_json_null() {
    let path = fixture_path("drift");
    let store = ProjectStore::open(&path).unwrap();
    let http = HttpService::new().unwrap();
    let engine = Workbench::new(&http, &store);
    let baseline = json!([{
        "description": "Read fixture", "method": "GET", "path": "/fixture",
        "expected_status": 200, "response_schema": {"type": "null"}
    }]);
    let valid = json!({"method": "GET", "path": "/fixture", "status": 200, "body": null});
    let missing = json!({"method": "GET", "path": "/fixture", "status": 200});

    let report = invoke_feature(
        &engine,
        "contract-drift-gate",
        json!({"baseline": baseline, "live": [valid.clone(), missing]}),
    )
    .await
    .unwrap();
    assert_eq!(report["result"]["breaking"], true);
    assert_eq!(report["result"]["changes"][0]["kind"], "missing-body");
    assert!(report["result"]["changes"][0]["detail"]
        .as_str()
        .unwrap()
        .contains("body is missing"));

    let report = invoke_feature(
        &engine,
        "contract-drift-gate",
        json!({"baseline": baseline, "live": [valid]}),
    )
    .await
    .unwrap();
    assert_eq!(report["result"]["breaking"], false);
    assert_eq!(report["result"]["changes"], json!([]));
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn visual_regression_clips_masks_to_their_own_rows() {
    let path = fixture_path("mask");
    let store = ProjectStore::open(&path).unwrap();
    let http = HttpService::new().unwrap();
    let engine = Workbench::new(&http, &store);
    let payload = json!({
        "baseline": [0, 0, 0, 0], "candidate": [0, 0, 255, 0],
        "width": 2, "threshold": 0,
        "mask_regions": [{"x": 2, "y": 0, "width": 1, "height": 1}]
    });
    let report = invoke_feature(&engine, "visual-regression", payload.clone())
        .await
        .unwrap();
    assert_eq!(report["result"]["passed"], false);
    assert_eq!(report["result"]["masked_pixels"], 0);
    assert_eq!(report["result"]["pixel_diff_ratio"], 0.25);

    let mut clipped = payload;
    clipped["mask_regions"] = json!([{
        "x": 0, "y": 1, "width": 100, "height": 100
    }]);
    let report = invoke_feature(&engine, "visual-regression", clipped)
        .await
        .unwrap();
    assert_eq!(report["result"]["passed"], true);
    assert_eq!(report["result"]["masked_pixels"], 2);
    assert_eq!(report["result"]["compared_pixels"], 2);

    for width in [None, Some(0)] {
        let mut invalid = json!({
            "baseline": [0], "candidate": [0],
            "mask_regions": [{"x": 0, "y": 0, "width": 1, "height": 1}]
        });
        if let Some(width) = width {
            invalid["width"] = json!(width);
        }
        let error = invoke_feature(&engine, "visual-regression", invalid)
            .await
            .unwrap_err();
        assert!(error.to_lowercase().contains("width"));
    }
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn visual_regression_reports_zero_comparisons_and_normalized_size_changes() {
    let path = fixture_path("size");
    let store = ProjectStore::open(&path).unwrap();
    let http = HttpService::new().unwrap();
    let engine = Workbench::new(&http, &store);
    for payload in [
        json!({"baseline": [], "candidate": []}),
        json!({
            "baseline": [0, 0], "candidate": [0, 0], "width": 2,
            "mask_regions": [{"x": 0, "y": 0, "width": 2, "height": 1}]
        }),
    ] {
        let report = invoke_feature(&engine, "visual-regression", payload)
            .await
            .unwrap();
        assert_eq!(report["result"]["passed"], false);
        assert_eq!(report["result"]["compared_pixels"], 0);
    }
    let report = invoke_feature(
        &engine,
        "visual-regression",
        json!({"baseline": [0], "candidate": [255, 255, 255]}),
    )
    .await
    .unwrap();
    assert_eq!(report["result"]["passed"], false);
    assert_eq!(report["result"]["compared_pixels"], 1);
    assert_eq!(report["result"]["pixel_diff_ratio"], 1.0);
    drop(store);
    let _ = std::fs::remove_file(path);
}
