"""Run with Python Playwright and THOR_TEST_CHROMIUM set."""

import json
import os
import unittest
from contextlib import closing
from pathlib import Path
from urllib.parse import urlsplit


@unittest.skipUnless(os.environ.get("THOR_TEST_CHROMIUM"), "No test Chromium supplied")
class Web3InspectorUiTests(unittest.TestCase):
    def test_displays_the_requested_block_from_the_local_result(self):
        from playwright.sync_api import expect, sync_playwright

        root = Path(__file__).resolve().parents[1]
        fixture = json.loads((root / "tests/fixtures/web3_balance_call.json").read_text())
        assets = {
            "/web3": "web3.html",
            "/workspace.css": "workspace.css",
            "/json-inspector.js": "json-inspector.js",
            "/web3.js": "web3.js",
        }

        def serve_asset(route):
            url = urlsplit(route.request.url)
            if url.netloc == "thor.invalid" and url.path in assets:
                route.fulfill(path=root / "src/workbench" / assets[url.path])
            else:
                route.abort()

        with (
            sync_playwright() as playwright,
            closing(playwright.chromium.launch(executable_path=os.environ["THOR_TEST_CHROMIUM"])) as browser,
        ):
            page = browser.new_page()
            page.route("**/*", serve_asset)
            page.add_init_script("""
                window.cefQuery = ({request, onSuccess}) => {
                    window.command = JSON.parse(request);
                    window.finish = result => onSuccess(JSON.stringify(result));
                };
            """)
            page.goto("https://thor.invalid/web3")
            request_input = page.get_by_label("Call request (JSON)")
            submit = page.get_by_role("button", name="Inspect call")
            summary = page.locator("#result")
            for state, reference, shown in [
                ("decoded", "latest", '"latest"'),
                ("decoded", "0x1234", '"0x1234"'),
                ("selector_only", {"blockNumber": "0x1234"}, '{"blockNumber":"0x1234"}'),
                ("selector_only", None, "Omitted"),
            ]:
                with self.subTest(state=state, reference=reference):
                    call = fixture["params"][0].copy()
                    if state == "selector_only":
                        call["input"] = "0xdeadbeef"
                    params = [call] if reference is None else [call, reference]
                    request = {**fixture, "params": params}
                    request_input.fill(json.dumps(request))
                    expect(summary).to_be_empty()
                    submit.click()
                    self.assertEqual(page.evaluate("window.command"), {
                        "command": "web3_inspect_call", "request": request,
                    })
                    details = {
                        "state": state, "rpc_method": "eth_call",
                        "selector": call["input"][:10], "contract_address": call["to"],
                    }
                    if state == "decoded":
                        details["signature"] = "balanceOf(address)"
                        details["account_address"] = "0x" + call["input"][-40:]
                    page.evaluate("result => window.finish(result)", {
                        **details, "block_reference": reference,
                    })
                    expect(page.get_by_role("status")).to_have_text(
                        "Call decoded" if state == "decoded" else "Selector only"
                    )
                    block_line, _, shown_details = summary.text_content().partition("\n\n")
                    self.assertEqual(block_line, f"Requested block: {shown}")
                    self.assertEqual(json.loads(shown_details), details)
