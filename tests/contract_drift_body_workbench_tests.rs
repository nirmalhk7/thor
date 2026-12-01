use serde_json::{json, Value};
use thor::{
    api::HttpService,
    projects::ProjectStore,
    workbench::{Workbench, WorkbenchCommand},
};

#[tokio::test]
async fn drift_gate_distinguishes_missing_body_from_json_null() {
    let path = std::env::temp_dir().join(format!("thor-drift-body-{}.sqlite3", std::process::id()));
    let store = ProjectStore::open(&path).unwrap();
    let http = HttpService::new().unwrap();
    let engine = Workbench::new(&http, &store);
    let run = |payload| {
        engine.execute(WorkbenchCommand::FeatureInvoke {
            slug: "contract-drift-gate".into(),
            payload,
        })
    };
    let mut payload = json!({
        "baseline": [{"description":"Read fixture","method":"GET","path":"/fixture",
                      "expected_status":200,"response_schema":{"type":"object","required":["ok"]}}],
        "live": [{"method":"GET","path":"/fixture","status":200}]
    });
    let missing = run(payload.clone()).await.unwrap();
    assert_eq!(missing["result"]["breaking"], true);
    assert_eq!(
        missing["result"]["changes"][0]["kind"],
        "missing-response-body"
    );
    payload["live"][0]["body"] = Value::Null;
    let invalid_null = run(payload.clone()).await.unwrap();
    assert_eq!(
        invalid_null["result"]["changes"][0]["kind"],
        "schema-breaking"
    );
    payload["baseline"][0]["response_schema"] = json!({"type":"null"});
    let valid_null = run(payload).await.unwrap();
    assert_eq!(valid_null["result"]["breaking"], false);
    assert_eq!(valid_null["result"]["changes"], json!([]));
    drop(store);
    let _ = std::fs::remove_file(path);
}
