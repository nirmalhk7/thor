use axum::{routing::get, Router};
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use thor::{
    api::HttpService,
    projects::ProjectStore,
    workbench::{command_allowed, Workbench, WorkbenchCommand},
};

async fn run_chain(workbench: &Workbench<'_>, steps: Value) -> Result<Value, String> {
    let command = WorkbenchCommand::FeatureInvoke {
        slug: "request-chaining".into(),
        payload: json!({ "steps": steps }),
    };
    assert!(command_allowed(
        "thor://workbench/tools#request-chaining",
        true,
        &command
    ));
    Ok(workbench.execute(command).await?["result"].clone())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn request_chain_reports_missing_captures_and_stops_before_the_next_request() {
    let followups = Arc::new(AtomicUsize::new(0));
    let counter = followups.clone();
    let server = Router::new()
        .route("/read", get(|| async { r#"{"item":"available"}"# }))
        .route("/text", get(|| async { "plain text" }))
        .route(
            "/follow",
            get(move |request: axum::extract::Request| async move {
                counter.fetch_add(1, Ordering::Relaxed);
                assert_eq!(request.uri().query(), Some("item=available"));
                "done"
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server_task = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let project_path =
        std::env::temp_dir().join(format!("thor-chain-{}.sqlite3", std::process::id()));
    let store = ProjectStore::open(&project_path).unwrap();
    let http = HttpService::new().unwrap();
    let workbench = Workbench::new(&http, &store);

    let stages = |path, capture| {
        json!([
            {
                "name": "Read",
                "request": {"method": "GET", "url": format!("{origin}/{path}")},
                "captures": {"item": capture}
            },
            {
                "name": "Follow",
                "request": {"method": "GET", "url": format!("{origin}/follow?item={{{{item}}}}")}
            }
        ])
    };

    let passed = run_chain(&workbench, stages("read", "item")).await.unwrap();
    assert_eq!(passed["ok"], true);
    assert_eq!(passed["vars"], json!({ "item": "available" }));
    assert_eq!(passed["steps"][0]["captured"], json!(["item"]));
    assert_eq!(passed["steps"][1]["status"], 200);

    let mut missing_steps = stages("read", "not_present");
    missing_steps[0]["captures"]["actual"] = json!("item");
    let missing = run_chain(&workbench, json!([missing_steps[0]]))
        .await
        .unwrap();
    assert_eq!(missing["ok"], false);
    assert_eq!(missing["vars"], json!({"actual":"available"}));
    assert_eq!(missing["steps"][0]["captured"], json!(["actual"]));
    assert_eq!(missing["steps"].as_array().unwrap().len(), 1);
    assert!(missing["steps"][0]["capture_errors"]["item"]
        .as_str()
        .unwrap()
        .contains("not_present"));

    let dependent = run_chain(&workbench, missing_steps).await.unwrap();
    assert_eq!(dependent["ok"], false);
    assert_eq!(dependent["steps"].as_array().unwrap().len(), 1);

    let invalid = run_chain(&workbench, stages("text", "item")).await.unwrap();
    assert_eq!(invalid["ok"], false);
    assert_eq!(invalid["steps"][0]["captured"], json!([]));
    assert!(invalid["steps"][0]["capture_errors"]["item"]
        .as_str()
        .unwrap()
        .contains("valid JSON"));
    assert_eq!(followups.load(Ordering::Relaxed), 1);

    let empty = run_chain(&workbench, json!([])).await.unwrap_err();
    assert!(empty.contains("at least one step"));
    server_task.abort();
    drop(store);
    std::fs::remove_file(project_path).unwrap();
}
