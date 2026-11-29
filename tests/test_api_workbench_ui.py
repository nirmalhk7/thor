"""Embedded API UI tests. Run with Python Playwright and THOR_TEST_CHROMIUM set."""

import functools
import os
import threading
import unittest
from http.server import ThreadingHTTPServer
from pathlib import Path

from test_control_center_ui import QuietHandler


@unittest.skipUnless(os.environ.get("THOR_TEST_CHROMIUM"), "No test Chromium supplied")
class ApiWorkbenchUiTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        from playwright.sync_api import expect, sync_playwright

        cls.expect = staticmethod(expect)
        root = Path(__file__).resolve().parents[1] / "src" / "workbench"
        server = ThreadingHTTPServer(
            ("127.0.0.1", 0), functools.partial(QuietHandler, directory=root)
        )
        cls.addClassCleanup(server.server_close)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        cls.addClassCleanup(server.shutdown)
        cls.url = f"http://127.0.0.1:{server.server_port}/api.html"
        playwright = sync_playwright().start()
        cls.addClassCleanup(playwright.stop)
        cls.browser = playwright.chromium.launch(executable_path=os.environ["THOR_TEST_CHROMIUM"])
        cls.addClassCleanup(cls.browser.close)

    def setUp(self):
        self.page = self.browser.new_page()
        self.addCleanup(self.page.close)
        self.page.add_init_script(
            """window.transfers = [];
            window.cefQueryCancel = () => {};
            window.cefQuery = ({request, onSuccess, onFailure}) => {
                const command = JSON.parse(request);
                if (command.command === "project_list") onSuccess(JSON.stringify([{id:"p1", name:"Fixture"}]));
                else if (command.command === "request_list") onSuccess("[]");
                else if (command.command === "api_send") window.transfers.push({command, onSuccess, onFailure});
                return window.transfers.length;
            };
            window.respond = (index, body = "{}") => window.transfers[index].onSuccess(JSON.stringify({
                status:200, total_ms:1, body_bytes:body.length, headers:[],
                body:{encoding:"utf8", data:body}
            }));"""
        )
        self.page.goto(self.url)
        self.expect(self.page.locator("#requests")).to_have_text("Save your first request here.")

    def test_send_reports_zero_checks_and_missing_empty_object(self):
        self.page.get_by_label("Request URL").fill("http://localhost/fixture")
        send = self.page.locator("#send")
        send.click()
        self.page.evaluate("window.respond(0)")
        self.expect(self.page.locator("#check-results")).to_have_text("No response checks evaluated.")
        self.page.get_by_role("tab", name="Checks").click()
        self.page.get_by_label("Response checks (JSON)").fill('{"json":{"profile":{}}}')
        send.click()
        self.page.evaluate("window.respond(1)")
        self.expect(self.page.locator("#check-results")).to_have_text("FAIL · JSON profile matches")
