use serde_json::json;
use thor::{
    api::HttpService,
    projects::ProjectStore,
    workbench::{Workbench, WorkbenchCommand},
};

#[tokio::test]
async fn contract_testing_rejects_ambiguous_captures_in_both_orders() {
    let path = std::env::temp_dir().join(format!(
        "thor-contract-matches-{}.sqlite3",
        std::process::id()
    ));
    let store = ProjectStore::open(&path).unwrap();
    let http = HttpService::new().unwrap();
    let engine = Workbench::new(&http, &store);
    let good = json!({"method":"GET","path":"/fixture","status":200,"body":{"ok":true}});
    let bad = json!({"method":"get","path":"/fixture","status":500,"body":{}});
    for actuals in [[good.clone(), bad.clone()], [bad, good]] {
        let response = engine.execute(WorkbenchCommand::FeatureInvoke {
            slug: "contract-testing".into(),
            payload: json!({
                "interactions": [{"description":"Read fixture","method":"GET","path":"/fixture",
                                  "expected_status":200,"response_schema":{"type":"object","required":["ok"]}}],
                "actuals": actuals
            }),
        }).await.unwrap();
        assert_eq!(response["result"]["satisfied"], false);
        assert_eq!(response["result"]["verified"], 0);
        assert_eq!(
            response["result"]["failures"][0],
            "GET /fixture: multiple observed responses match; supply only the intended capture"
        );
    }
    drop(store);
    let _ = std::fs::remove_file(path);
}
