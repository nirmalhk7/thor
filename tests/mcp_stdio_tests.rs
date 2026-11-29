use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};

#[tokio::test]
async fn stdio_bridge_forwards_requests_and_recovers_after_invalid_json() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = thor::mcp::server::build_mcp_router(None, [5; 32]);
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let directory = std::env::temp_dir().join(format!(
        "thor-stdio-test-{}-{}",
        std::process::id(),
        address.port()
    ));
    let credentials = thor::mcp::connection::publish(&directory, address, [5; 32]).unwrap();
    let info = thor::mcp::connection::load(&directory.join("connection.json")).unwrap();
    let (mut client, stream) = tokio::io::duplex(8192);
    let (read, write) = tokio::io::split(stream);
    let bridge = tokio::spawn(thor::mcp::stdio::bridge(info, BufReader::new(read), write));
    client
        .write_all(b"invalid json\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n")
        .await
        .unwrap();
    client.shutdown().await.unwrap();
    let mut output = String::new();
    client.read_to_string(&mut output).await.unwrap();
    bridge.await.unwrap().unwrap();
    let replies: Vec<serde_json::Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0]["error"]["code"], -32700);
    assert_eq!(replies[1]["id"], 2);
    assert!(replies[1]["result"].is_object());
    drop(credentials);
    std::fs::remove_dir(directory).unwrap();
    server.abort();
}

#[tokio::test]
async fn stdio_bridge_rejects_oversized_input_before_sending_it() {
    let directory =
        std::env::temp_dir().join(format!("thor-stdio-limit-test-{}", std::process::id()));
    let credentials =
        thor::mcp::connection::publish(&directory, "127.0.0.1:1".parse().unwrap(), [1; 32])
            .unwrap();
    let info = thor::mcp::connection::load(&directory.join("connection.json")).unwrap();
    let input = vec![b'x'; 300_000];
    let result =
        thor::mcp::stdio::bridge(info, BufReader::new(input.as_slice()), tokio::io::sink()).await;
    assert!(result.unwrap_err().to_string().contains("size limit"));
    drop(credentials);
    std::fs::remove_dir(directory).unwrap();
}

#[tokio::test]
async fn stdio_binary_reads_native_bridge_state_and_leaves_the_listener_running() {
    use serde_json::{json, Value};
    use std::process::Stdio;
    use std::time::Duration;
    use thor::browser::session::BrowserSession;
    use thor::engine::engine_coordinator::{BrowserSnapshot, EngineHandle};
    use thor::mcp::{connection, server::BrowserStateBridge};
    use tokio::{
        process::Command,
        sync::{mpsc, watch},
    };

    let profile =
        std::env::temp_dir().join(format!("thor-native-bridge-test-{}", std::process::id()));
    let directory = profile.join("Mcp");
    let mut session = BrowserSession::default();
    let page = session.open_tab(0).unwrap();
    session
        .record_navigation(page, "http://localhost/fixture", "Fixture")
        .unwrap();
    let (cmd_tx, mut commands) = mpsc::channel(2);
    let (snapshots, snapshot_rx) = watch::channel(BrowserSnapshot {
        active_target: Some(session.target(page).unwrap()),
        tab_details: session.summaries(),
        runtime_status: "CEF running".into(),
        ..Default::default()
    });
    let bridge = BrowserStateBridge::start(
        EngineHandle {
            cmd_tx,
            snapshot_rx,
        },
        &directory,
    )
    .unwrap();
    let connection_path = directory.join("connection.json");
    let endpoint = connection::load(&connection_path).unwrap().url();

    let initialize = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}});
    let tools = json!({"jsonrpc":"2.0","id":2,"method":"tools/list"});
    let state =
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"thor_tabs_list"}});
    let mutation =
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"thor_tabs_close"}});
    let input = format!("{initialize}\n{tools}\n{state}\n{mutation}\n");
    for _ in 0..2 {
        let mut child = Command::new(env!("CARGO_BIN_EXE_thor-labs"))
            .arg("--stdio")
            .env("THOR_DATA_DIR", &profile)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut writer = child.stdin.take().unwrap();
        writer.write_all(input.as_bytes()).await.unwrap();
        writer.shutdown().await.unwrap();
        drop(writer);
        let result = tokio::time::timeout(Duration::from_secs(10), child.wait_with_output())
            .await
            .unwrap()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let outputs: Vec<Value> = String::from_utf8(result.stdout)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(outputs[0]["result"]["serverInfo"]["name"], "Thor");
        assert_eq!(outputs[1]["result"]["tools"].as_array().unwrap().len(), 1);
        let state: Value =
            serde_json::from_str(outputs[2]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(state["tabs"][0]["url"], "http://localhost/fixture");
        assert_eq!(outputs[3]["error"]["code"], -32602);
        assert!(matches!(
            commands.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        assert!(connection_path.exists());
    }
    drop(bridge);
    assert!(!connection_path.exists());
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while client.post(&endpoint).send().await.is_ok() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    drop(snapshots);
    std::fs::remove_dir_all(profile).unwrap();
}
