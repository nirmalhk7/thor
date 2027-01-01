use serde_json::{json, Value};
use thor::{
    api::HttpService,
    projects::ProjectStore,
    workbench::{command_allowed, Workbench, WorkbenchCommand},
};

async fn invoke(workbench: &Workbench<'_>, slug: &str, payload: Value) -> Value {
    let command = WorkbenchCommand::FeatureInvoke {
        slug: slug.into(),
        payload,
    };
    assert!(command_allowed(
        &format!("thor://workbench/tools#{slug}"),
        true,
        &command,
    ));
    workbench.execute(command).await.unwrap()["result"].clone()
}

#[tokio::test]
async fn schema_tools_report_malformed_and_unsupported_constraints() {
    let path = std::env::temp_dir().join(format!(
        "thor-schema-workbench-{}.sqlite3",
        std::process::id()
    ));
    let store = ProjectStore::open(&path).unwrap();
    let http = HttpService::new().unwrap();
    let workbench = Workbench::new(&http, &store);

    let mut false_passes = Vec::new();
    for slug in ["contract-validation", "json-schema-guard"] {
        for (value, schema, expected) in [
            (json!(1), json!("not a schema"), "schema must be an object"),
            (
                json!(1),
                json!({"type":"number","minimum":10}),
                "unsupported schema keyword 'minimum'",
            ),
            (
                json!({}),
                json!({"properties":{"absent":{"pattern":"^ok$"}}}),
                "$.properties.absent: unsupported schema keyword 'pattern'",
            ),
            (
                json!([]),
                json!({"items":{"type":["string","null"]}}),
                "$.items: schema type must be a string",
            ),
            (
                json!({}),
                json!({"required":["name",3]}),
                "'required' must be an array of strings",
            ),
            (
                json!({}),
                json!({"properties":[]}),
                "'properties' must be an object",
            ),
            (
                json!(1),
                json!({"type":"typo"}),
                "unsupported schema type 'typo'",
            ),
        ] {
            let result = invoke(&workbench, slug, json!({"value":value, "schema":schema})).await;
            let errors = result["errors"].as_array().unwrap();
            if !errors
                .iter()
                .any(|error| error.as_str().unwrap().contains(expected))
                || (slug == "json-schema-guard" && result["ok"] != false)
            {
                false_passes.push(format!("{slug} {result} should report {expected}"));
            }
        }
    }
    assert!(false_passes.is_empty(), "{}", false_passes.join("\n"));

    for slug in ["contract-validation", "json-schema-guard"] {
        let schema = json!({
            "$schema":"https://json-schema.org/draft/2020-12/schema",
            "title":"Fixture", "description":"Expected records", "default":[], "examples":[{"values":[2]}],
            "type":"object", "required":["values"],
            "properties":{"values":{"items":{"type":"integer"}}},
        });
        let valid = invoke(
            &workbench,
            slug,
            json!({"value":{"values":[2, 1.0]}, "schema":schema}),
        )
        .await;
        assert_eq!(valid["errors"], json!([]));
        let invalid = invoke(
            &workbench,
            slug,
            json!({"value":{"values":[1.5]}, "schema":schema}),
        )
        .await;
        assert!(invalid["errors"][0]
            .as_str()
            .unwrap()
            .contains("$.values[0]"));
    }

    let backend = invoke(
        &workbench,
        "contract-validation",
        json!({"value":{}, "schema":{"additionalProperties":false}}),
    )
    .await;
    assert!(backend["errors"][0]
        .as_str()
        .unwrap()
        .contains("unsupported schema keyword 'additionalProperties'"));
    let guard = invoke(
        &workbench,
        "json-schema-guard",
        json!({"value":{"n":true}, "schema":{"additionalProperties":{"type":"string"}}}),
    )
    .await;
    assert_eq!(guard, json!({"ok":false,"errors":["$.n: expected string"]}));

    let expected = json!([{
        "description":"Read fixture", "method":"GET", "path":"/fixture", "expected_status":200,
        "response_schema":{"type":"number","minimum":10},
    }]);
    let captured = json!([{"method":"GET","path":"/fixture","status":200,"body":1}]);
    let testing = invoke(
        &workbench,
        "contract-testing",
        json!({"interactions":expected,"actuals":captured}),
    )
    .await;
    assert_eq!(testing["satisfied"], false);
    assert!(testing["failures"][0]
        .as_str()
        .unwrap()
        .contains("unsupported schema keyword 'minimum'"));
    let drift = invoke(
        &workbench,
        "contract-drift-gate",
        json!({"baseline":expected,"live":captured}),
    )
    .await;
    assert_eq!(drift["breaking"], true);
    assert!(drift["changes"][0]["detail"]
        .as_str()
        .unwrap()
        .contains("unsupported schema keyword 'minimum'"));

    drop(store);
    std::fs::remove_file(path).unwrap();
}
