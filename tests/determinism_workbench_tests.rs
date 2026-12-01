use serde_json::{json, Value};
use thor::{
    api::HttpService,
    projects::ProjectStore,
    workbench::{Workbench, WorkbenchCommand},
};

#[tokio::test]
async fn determinism_features_require_repeated_observations() {
    let path =
        std::env::temp_dir().join(format!("thor-determinism-{}.sqlite3", std::process::id()));
    let store = ProjectStore::open(&path).unwrap();
    let http = HttpService::new().unwrap();
    let engine = Workbench::new(&http, &store);
    for slug in ["determinism-harness", "deterministic-replay"] {
        for (outputs, verdict) in [
            (json!([]), Value::Null),
            (json!(["one result"]), Value::Null),
            (json!(["same", "same"]), json!(true)),
            (json!(["same", "different"]), json!(false)),
        ] {
            let result = engine
                .execute(WorkbenchCommand::FeatureInvoke {
                    slug: slug.into(),
                    payload: json!({"outputs": outputs}),
                })
                .await
                .unwrap();
            let report = &result["result"];
            assert_eq!(report["deterministic"], verdict, "{slug}");
            let runs = outputs.as_array().unwrap().len();
            assert_eq!(report["runs"], runs);
            if slug == "determinism-harness" {
                if runs < 2 {
                    assert_eq!(
                        report["insufficient_evidence"],
                        "At least two runs are required"
                    );
                }
                match runs {
                    0 => assert_eq!(report["majority_ratio"], Value::Null),
                    1 => assert_eq!(report["majority_ratio"], json!(1.0)),
                    _ => {}
                }
            } else if runs < 2 {
                assert!(report["verdict"]
                    .as_str()
                    .unwrap()
                    .contains("Insufficient evidence"));
            }
        }
    }
    drop(store);
    let _ = std::fs::remove_file(path);
}
