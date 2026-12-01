use serde_json::json;
use thor::{
    api::HttpService,
    projects::ProjectStore,
    workbench::{Workbench, WorkbenchCommand},
};

#[tokio::test]
async fn visual_regression_requires_comparable_pixels_and_clips_masks_per_row() {
    let path = std::env::temp_dir().join(format!("thor-visual-{}.sqlite3", std::process::id()));
    let store = ProjectStore::open(&path).unwrap();
    let http = HttpService::new().unwrap();
    let engine = Workbench::new(&http, &store);
    let run = |payload| {
        engine.execute(WorkbenchCommand::FeatureInvoke {
            slug: "visual-regression".into(),
            payload,
        })
    };
    let mut payload = json!({"baseline":[0,0,0,0],"candidate":[0,0,255,0],"width":2,
                            "mask_regions":[{"x":2,"y":0,"width":1,"height":1}],"threshold":0});
    let off_image = run(payload.clone()).await.unwrap();
    assert_eq!(off_image["result"]["passed"], false);
    assert_eq!(off_image["result"]["pixel_diff_ratio"], 0.25);
    assert_eq!(off_image["result"]["masked_pixels"], 0);

    payload["mask_regions"] = json!([{"x":0,"y":1,"width":3,"height":2}]);
    let edge = run(payload.clone()).await.unwrap();
    assert_eq!(edge["result"]["passed"], true);
    assert_eq!(edge["result"]["masked_pixels"], 2);
    payload["mask_regions"] = json!([{"x":0,"y":0,"width":2,"height":2}]);
    assert!(run(payload)
        .await
        .unwrap_err()
        .contains("every pixel is masked"));
    assert!(run(json!({"baseline":[],"candidate":[]}))
        .await
        .unwrap_err()
        .contains("no pixels"));
    assert!(run(json!({"baseline":[0],"candidate":[255,255,255]}))
        .await
        .unwrap_err()
        .contains("dimension mismatch"));
    drop(store);
    let _ = std::fs::remove_file(path);
}
