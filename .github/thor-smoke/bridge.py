"""Exercise the real packaged thor-labs binary against the foreground Thor app."""

import json
import os
from pathlib import Path
import subprocess
import sys
import time


def fixture_snapshot(state):
    known_paths = ("/alpha.html", "/beta.html", "/opener.html", "/popup.html")
    fixture_paths = {f"http://127.0.0.1:64791{path}": path for path in known_paths}
    known_titles = {"Fixture Alpha", "Fixture Beta", "Fixture Opener", "Fixture Popup"}
    return {
        "active_id": state["active_target"]["id"],
        "pages": [
            {
                "id": page["target"]["id"],
                "identity": page["identity_id"],
                "path": fixture_paths.get(page["url"], ""),
                "title": page["title"] if page["title"] in known_titles else "",
            }
            for page in state["tabs"]
        ],
    }


def main():
    binary, pid, *options = sys.argv[1:]
    show_snapshot = options == ["--snapshot"]
    descriptor = Path(os.environ["THOR_DATA_DIR"]) / "Mcp" / "connection.json"
    deadline = time.monotonic() + 30
    while not descriptor.is_file():
        if time.monotonic() >= deadline:
            raise RuntimeError("The packaged browser did not publish the MCP descriptor")
        time.sleep(0.2)
    requests = [
        {"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}},
        {"id": 2, "method": "tools/call", "params": {"name": "thor_tabs_list"}},
    ]
    payload = "".join(json.dumps({"jsonrpc": "2.0", **request}) + "\n" for request in requests)
    for _ in range(1 if show_snapshot else 2):
        result = subprocess.run(
            [binary, "--stdio"], input=payload, text=True, capture_output=True, check=True, timeout=15
        )
        initialize, snapshot = map(json.loads, result.stdout.splitlines())
        assert initialize["result"]["serverInfo"]["name"] == "Thor"
        state = json.loads(snapshot["result"]["content"][0]["text"])
        assert state["runtime_status"] == "CEF running" and state["active_target"] is not None
        os.kill(int(pid), 0)
    if show_snapshot:
        print(json.dumps(fixture_snapshot(state)))
    else:
        print("PASS packaged stdio initializes and reads the browser state without closing Thor")


if __name__ == "__main__":
    main()
