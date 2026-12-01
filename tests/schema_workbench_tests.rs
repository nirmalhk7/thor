use serde_json::json;
use thor::{
    api::HttpService,
    projects::ProjectStore,
    workbench::{Workbench, WorkbenchCommand},
};

#[tokio::test]
async fn rejects_invalid_and_unsupported_schemas_across_contract_and_guard_tools() {
    let path = std::env::temp_dir().join(format!("thor-schema-{}.sqlite3", std::process::id()));
    let store = ProjectStore::open(&path).unwrap();
    let http = HttpService::new().unwrap();
    let engine = Workbench::new(&http, &store);
    let run = |slug: &str, payload| {
        engine.execute(WorkbenchCommand::FeatureInvoke {
            slug: slug.into(),
            payload,
        })
    };

    for (value, schema, message) in [
        (
            json!(1),
            json!("not a schema"),
            "schema must be an object or boolean",
        ),
        (
            json!(1),
            json!({"type":"number","minimum":10}),
            "$.minimum: unsupported",
        ),
        (
            json!({}),
            json!({"properties":{"optional":{"minimum":10}}}),
            "$.properties.optional.minimum: unsupported",
        ),
        (
            json!([]),
            json!({"items":{"required":["name",1]}}),
            "$.items.required[1]: expected",
        ),
        (
            json!({}),
            json!({"additionalProperties":{"items":"invalid"}}),
            "$.additionalProperties.items: schema must",
        ),
        (json!(1.5), json!({"type":"integer"}), "expected integer"),
    ] {
        for slug in ["contract-validation", "json-schema-guard"] {
            let response = run(slug, json!({"value":value,"schema":schema}))
                .await
                .unwrap();
            let report = &response["result"];
            assert!(
                report["errors"][0].as_str().unwrap().contains(message),
                "{slug}: {report}"
            );
            if slug == "json-schema-guard" {
                assert_eq!(report["ok"], false);
            }
        }
        let expected = json!([{"description":"Read fixture","method":"GET","path":"/fixture",
                               "expected_status":200,"response_schema":schema}]);
        let observed = json!([{"method":"GET","path":"/fixture","status":200,"body":value}]);
        let tested = run(
            "contract-testing",
            json!({"interactions":expected,"actuals":observed}),
        )
        .await
        .unwrap();
        assert_eq!(tested["result"]["satisfied"], false);
        assert!(tested["result"]["failures"][0]
            .as_str()
            .unwrap()
            .contains(message));
        let drifted = run(
            "contract-drift-gate",
            json!({"baseline":expected,"live":observed}),
        )
        .await
        .unwrap();
        assert_eq!(drifted["result"]["breaking"], true);
        assert!(drifted["result"]["changes"][0]["detail"]
            .as_str()
            .unwrap()
            .contains(message));
    }
    for slug in ["contract-validation", "json-schema-guard"] {
        for schema in [
            json!(true),
            json!({"type":"object","required":["name"],"properties":{"name":{"type":"string"}},
                   "additionalProperties":false}),
        ] {
            let result = run(slug, json!({"value":{"name":"fixture"},"schema":schema}))
                .await
                .unwrap();
            assert_eq!(result["result"]["errors"], json!([]));
        }
    }
    drop(store);
    let _ = std::fs::remove_file(path);
}
