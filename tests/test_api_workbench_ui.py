"""Embedded API UI tests. Run with Python Playwright and THOR_TEST_CHROMIUM set."""

import functools
import json
import os
import threading
import unittest
from http.server import ThreadingHTTPServer
from pathlib import Path
from urllib.request import Request, urlopen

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
            window.exports = [];
            window.cancelled = [];
            window.cefQueryCancel = id => window.cancelled.push(id);
            window.cefQuery = ({request, onSuccess, onFailure}) => {
                const command = JSON.parse(request);
                if (command.command === "project_list") onSuccess(JSON.stringify([{id:"p1", name:"Fixture"}]));
                else if (command.command === "request_list") {
                    const saved = JSON.parse(localStorage.getItem("fixture-request"));
                    onSuccess(JSON.stringify(saved ? [saved] : []));
                } else if (command.command === "request_save") {
                    const saved = {...command, id:"r1", revision:(command.revision ?? 0) + 1, request:{
                        ...command.request, headers:command.request.headers ?? [], query:command.request.query ?? []
                    }};
                    localStorage.setItem("fixture-request", JSON.stringify(saved));
                    onSuccess(JSON.stringify(saved));
                } else if (command.command === "request_import") {
                    const [item] = command.requests;
                    localStorage.setItem("fixture-request", JSON.stringify({...item, id:"r1", revision:1}));
                    onSuccess(JSON.stringify({imported:command.requests.length}));
                } else if (command.command === "request_open") onSuccess(localStorage.getItem("fixture-request"));
                else if (command.command === "api_send") window.transfers.push({command, onSuccess, onFailure});
                else if (command.command === "api_export") window.exports.push({command, onSuccess, onFailure});
                return window.transfers.length;
            };
            window.respond = (index, body = "{}") => window.transfers[index].onSuccess(JSON.stringify({
                status:200, total_ms:1, body_bytes:body.length, headers:[{name:"Content-Type", value:"application/json"}],
                body:{encoding:"utf8", data:body}
            }));"""
        )
        self.page.goto(self.url)
        self.expect(self.page.locator("#requests")).to_have_text("Save your first request here.")

    def test_request_option_tabs_support_keyboard_navigation(self):
        tabs = self.page.get_by_role("tablist", name="Request options")
        params = tabs.get_by_role("tab", name="Params")
        checks = tabs.get_by_role("tab", name="Checks")
        params.focus()
        self.page.keyboard.press("ArrowLeft")
        self.expect(checks).to_be_focused(timeout=1000)
        self.expect(checks).to_have_attribute("aria-selected", "true")
        self.expect(params).to_have_attribute("tabindex", "-1")
        self.page.keyboard.press("ArrowRight")
        self.expect(params).to_be_focused()
        self.page.keyboard.press("End")
        self.expect(checks).to_be_focused()
        self.page.keyboard.press("Home")
        self.expect(params).to_be_focused()
        self.page.keyboard.press("Tab")
        self.expect(self.page.locator("#params")).to_be_focused()

    def test_collection_import_keeps_original_project_while_switching(self):
        self.page.evaluate("""() => {
            const project = document.getElementById("project");
            project.add(new Option("Other project", "p2"));
            const original = window.cefQuery;
            window.importCommands = [];
            window.cefQuery = options => {
                const command = JSON.parse(options.request);
                if (command.command !== "request_import") return original(options);
                window.importCommands.push(command);
                window.finishImport = () => options.onSuccess(JSON.stringify({imported: command.requests.length}));
            };
        }""")
        self.page.locator("#collection-file").set_input_files({
            "name": "fixtures.json",
            "mimeType": "application/json",
            "buffer": json.dumps({
                "info": {
                    "name": "Fixtures",
                    "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json",
                },
                "item": [
                    {"name": name, "request": {"method": "GET", "url": f"http://localhost/{name}"}}
                    for name in ("first", "second")
                ],
            }).encode(),
        })
        self.page.wait_for_function("typeof window.finishImport === 'function'")
        self.page.locator("#project").select_option("p2")
        self.page.evaluate("window.finishImport()")
        self.expect(self.page.locator("#message")).to_contain_text("Imported 2 requests")
        commands = self.page.evaluate("window.importCommands")
        self.assertEqual([command["project"] for command in commands], ["p1"])
        self.assertEqual([item["title"] for item in commands[0]["requests"]], ["first", "second"])
        self.expect(self.page.locator("#project")).to_have_value("p2")
        self.assertEqual(self.page.evaluate("window.transfers"), [])

    def test_failed_collection_import_reports_no_writes(self):
        self.page.evaluate("""() => {
            const original = window.cefQuery;
            window.imports = [];
            window.cefQuery = options => {
                const command = JSON.parse(options.request);
                if (command.command !== "request_import") return original(options);
                window.imports.push(command);
                options.onFailure(400, "Request 2 must have a name.");
            };
        }""")
        self.page.locator("#collection-file").set_input_files({
            "name": "invalid.json",
            "mimeType": "application/json",
            "buffer": json.dumps({
                "info": {
                    "name": "Fixtures",
                    "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json",
                },
                "item": [
                    {"name": name, "request": {"url": "http://127.0.0.1:41749/alpha.json"}}
                    for name in ("First", "   ")
                ],
            }).encode(),
        })
        self.expect(self.page.locator("#message")).to_have_text(
            "No requests imported. Request 2 must have a name."
        )
        commands = self.page.evaluate("window.imports")
        self.assertEqual(len(commands), 1)
        self.assertEqual([item["title"] for item in commands[0]["requests"]], ["First", "   "])
        self.expect(self.page.locator("#requests")).to_have_text("Save your first request here.")

    def test_export_waits_for_native_save_and_reports_cancellation_or_failure(self):
        status = self.page.locator("#message")
        export_vars = self.page.get_by_role("button", name="Export variables (redacted)")
        self.page.get_by_role("tab", name="Variables").click()
        self.page.get_by_label("Run variables (JSON object of strings)").fill(
            '{"theme":"dark","sample_token":"fixture-secret"}'
        )
        export_vars.click()
        self.expect(status).to_have_text("Choose a location for the API export.")
        request = self.page.evaluate("window.exports[0].command")
        self.assertEqual(request["kind"], "environment")
        self.assertEqual([entry["value"] for entry in request["document"]["values"]], ["dark", ""])
        self.page.evaluate('window.exports[0].onSuccess(JSON.stringify({saved:false}))')
        self.expect(status).to_have_text("Export cancelled.")

        export_collection = self.page.get_by_role("button", name="Export Postman collection")
        export_collection.click()
        self.expect(export_collection).to_be_disabled()
        request = self.page.evaluate("window.exports[1].command")
        self.assertEqual(request["kind"], "collection")
        self.page.evaluate('window.exports[1].onSuccess(JSON.stringify({saved:true,path:"/tmp/fixture.json"}))')
        self.expect(status).to_have_text("Saved to /tmp/fixture.json")

        export_collection.click()
        self.page.evaluate('window.exports[2].onFailure(400, "Could not save API export")')
        self.expect(status).to_have_text("Could not save API export")
        self.expect(status).to_have_attribute("data-error", "true")

    def test_thor_collection_exports_and_imports_checks(self):
        self.page.get_by_label("Request URL").fill("http://127.0.0.1:41749/alpha.json")
        self.page.get_by_label("Request name").fill("Fixture request")
        self.page.get_by_role("tab", name="Checks").click()
        checks = self.page.get_by_label("Response checks (JSON)")
        checks.fill('{"status":200,"json":{"ok":true}}')
        self.page.get_by_role("button", name="Save request").click()
        self.expect(self.page.locator("#save-status")).to_have_text("Saved to project")

        self.page.get_by_role("button", name="Export Thor collection").click()
        self.page.wait_for_function("window.exports.length === 1")
        command = self.page.evaluate("window.exports[0].command")
        self.assertEqual(command["kind"], "thor_collection")
        self.assertEqual(command["document"]["item"][0]["checks"], {"status": 200, "json": {"ok": True}})
        self.page.evaluate('window.exports[0].onSuccess(JSON.stringify({saved:true,path:"/tmp/fixture.json"}))')
        self.expect(self.page.locator("#message")).to_have_text("Saved to /tmp/fixture.json")

        self.page.evaluate('localStorage.removeItem("fixture-request")')
        self.page.reload()
        self.expect(self.page.locator("#requests")).to_have_text("Save your first request here.")
        self.page.locator("#collection-file").set_input_files({
            "name": "fixture.json",
            "mimeType": "application/json",
            "buffer": json.dumps(command["document"]).encode(),
        })
        self.expect(self.page.locator("#message")).to_contain_text("Imported 1 requests")
        self.page.get_by_role("button", name="Fixture request").click()
        self.page.get_by_role("tab", name="Checks").click()
        self.assertEqual(json.loads(checks.input_value()), {"status": 200, "json": {"ok": True}})
        self.assertEqual(self.page.evaluate("window.transfers"), [])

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

    def test_new_request_clears_response_and_ignores_late_reply(self):
        url = self.page.get_by_label("Request URL")
        new = self.page.get_by_role("button", name="New request")
        copy = self.page.get_by_role("button", name="Copy body")
        send = self.page.locator("#send")
        summary = self.page.locator("#response-summary")
        body = self.page.get_by_label("Response body")
        url.fill("http://localhost/first")
        send.click()
        self.page.evaluate("""window.respond(0, '{"page":"first"}')""")
        self.expect(body).to_contain_text('"page": "first"')
        self.expect(copy).to_be_enabled()
        new.click()
        self.expect(summary).to_have_text("No request sent")
        self.expect(body).to_be_empty()
        self.expect(copy).to_be_disabled()
        self.expect(self.page.locator("#response-headers")).to_be_hidden()
        self.expect(self.page.locator("#response-header-text")).to_be_empty()
        self.expect(self.page.locator("#check-results")).to_be_empty()

        url.fill("http://localhost/slow")
        send.click()
        new.click()
        self.assertEqual(self.page.evaluate("window.cancelled"), [2])
        url.fill("http://localhost/current")
        send.click()
        self.page.evaluate("""window.respond(1, '{"page":"slow"}')""")
        self.expect(summary).to_have_text("Sending…")
        self.expect(copy).to_be_disabled()
        self.page.evaluate("""window.respond(2, '{"page":"current"}')""")
        self.expect(body).to_contain_text('"page": "current"')
        self.expect(copy).to_be_enabled()

    def test_invalid_checks_do_not_send_a_local_post(self):
        posts = []

        class PostCounter(QuietHandler):
            def do_POST(self):
                posts.append(self.path)
                body = b'{"ok":true}'
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.end_headers()
                self.wfile.write(body)

        server = ThreadingHTTPServer(("127.0.0.1", 0), PostCounter)
        self.addCleanup(server.server_close)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.shutdown)
        url = f"http://127.0.0.1:{server.server_port}/counter"

        def send_post(command):
            self.assertEqual(command["request"]["method"], "POST")
            self.assertEqual(command["request"]["url"], url)
            with urlopen(Request(url, method="POST"), timeout=5) as response:
                body = response.read().decode()
                return {
                    "status": response.status, "total_ms": 1, "body_bytes": len(body),
                    "headers": [{"name": "content-type", "value": "application/json"}],
                    "body": {"encoding": "utf8", "data": body},
                }

        self.page.expose_function("sendLocalPost", send_post)
        self.page.evaluate("""() => {
            const original = window.cefQuery;
            window.cefQuery = options => {
                const command = JSON.parse(options.request);
                if (command.command !== "api_send") return original(options);
                window.transfers.push(command);
                window.sendLocalPost(command).then(
                    result => options.onSuccess(JSON.stringify(result)),
                    error => options.onFailure(500, error.message),
                );
            };
        }""")
        self.page.get_by_label("HTTP method").fill("POST")
        self.page.get_by_label("Request URL").fill(url)
        self.page.get_by_role("tab", name="Checks").click()
        checks = self.page.get_by_label("Response checks (JSON)")
        send = self.page.locator("#send")
        for invalid in ('{"status":', '{"headers":{"content-type":42}}'):
            checks.fill(invalid)
            send.click()
            self.expect(self.page.locator("#message")).to_contain_text("No request sent. Invalid response checks:")
            self.assertEqual(self.page.evaluate("window.transfers.length"), 0)
            self.assertEqual(posts, [])

        checks.fill('{"status":200,"json":{"ok":true}}')
        send.click()
        self.expect(self.page.locator("#message")).to_have_text("2/2 response checks passed.")
        self.assertEqual(posts, ["/counter"])

    def test_checks_evaluate_the_submitted_input(self):
        self.page.get_by_label("Request URL").fill("http://localhost/fixture")
        self.page.get_by_role("tab", name="Checks").click()
        checks = self.page.get_by_label("Response checks (JSON)")
        checks.fill('{"status":200}')
        self.page.locator("#send").click()
        checks.fill('{"status":404}')
        self.page.evaluate("window.respond(0)")
        self.expect(self.page.locator("#check-results")).to_have_text("PASS · HTTP status is 200")

    def test_save_acknowledges_only_the_submitted_snapshot(self):
        url = self.page.get_by_label("Request URL")
        title = self.page.get_by_label("Request name")
        checks = self.page.get_by_label("Response checks (JSON)")
        save = self.page.get_by_role("button", name="Save request")
        dirty = self.page.locator("#dirty")
        status = self.page.locator("#save-status")
        url.fill("http://localhost/alpha.json")
        title.fill("Original request")
        self.page.get_by_role("tab", name="Checks").click()
        checks.fill('{"status":200}')
        self.page.evaluate("""() => {
            const original = window.cefQuery;
            window.saves = [];
            window.cefQuery = options => {
                const command = JSON.parse(options.request);
                if (command.command !== "request_save") return original(options);
                window.saves.push({command, finish: () => original(options)});
            };
        }""")

        for index, (field, value) in enumerate((
            (url, "http://localhost/received"),
            (title, "Updated request"),
            (checks, '{"status":201}'),
        )):
            with self.subTest(field=field):
                save.click()
                self.page.wait_for_function(f"window.saves.length === {index + 1}")
                field.fill(value)
                self.expect(dirty).to_have_text("Unsaved changes")
                self.page.evaluate(f"window.saves[{index}].finish()")
                self.expect(status).to_have_text("Earlier changes saved to project")
                self.expect(dirty).to_have_text("Unsaved changes")
                self.expect(field).to_have_value(value)
                self.expect(save).to_be_enabled()

        save.click()
        self.page.wait_for_function("window.saves.length === 4")
        commands = self.page.evaluate("window.saves.map(({command}) => command)")
        self.assertEqual([command.get("id") for command in commands], [None, "r1", "r1", "r1"])
        self.assertEqual([command.get("revision") for command in commands], [None, 1, 2, 3])
        self.assertEqual([command["request"]["url"] for command in commands],
                         ["http://localhost/alpha.json"] + ["http://localhost/received"] * 3)
        self.assertEqual([command["title"] for command in commands],
                         ["Original request", "Original request", "Updated request", "Updated request"])
        self.assertEqual([command["checks"] for command in commands],
                         [{"status": 200}] * 3 + [{"status": 201}])
        self.page.evaluate("window.saves[3].finish()")
        self.expect(status).to_have_text("Saved to project")
        self.expect(dirty).to_have_text("Saved")

    def test_saved_checks_reopen_and_run_with_their_request(self):
        self.page.get_by_label("Request URL").fill("http://localhost/fixture")
        self.page.get_by_label("Request name").fill("Fixture request")
        self.page.get_by_role("tab", name="Checks").click()
        checks = self.page.get_by_label("Response checks (JSON)")
        checks.fill('{"status":200,"json":{"ok":true}}')
        self.page.get_by_role("button", name="Save request").click()
        self.expect(self.page.locator("#save-status")).to_have_text("Saved to project")
        self.page.reload()
        self.page.get_by_role("button", name="Fixture request").click()
        self.page.get_by_role("tab", name="Checks").click()
        self.expect(checks).to_have_value('{\n  "status": 200,\n  "json": {\n    "ok": true\n  }\n}')
        self.page.locator("#send").click()
        self.page.evaluate("""window.respond(0, '{"ok":true}')""")
        self.expect(self.page.locator("#message")).to_have_text("2/2 response checks passed.")
        self.page.get_by_role("button", name="New request").click()
        self.expect(checks).to_have_value("{}")

    def test_pending_open_keeps_checks_with_the_selected_request(self):
        self.page.get_by_label("Request URL").fill("http://fixture.invalid/example")
        self.page.get_by_label("Request name").fill("Fixture request")
        self.page.get_by_role("tab", name="Checks").click()
        checks = self.page.get_by_label("Response checks (JSON)")
        checks.fill('{"status":200}')
        save = self.page.get_by_role("button", name="Save request")
        save.click()
        self.expect(self.page.locator("#save-status")).to_have_text("Saved to project")

        self.page.evaluate("""() => {
            const original = window.cefQuery;
            window.openReplies = [];
            window.cefQuery = options => {
                const command = JSON.parse(options.request);
                if (command.command === "request_save") window.lastSave = command;
                if (command.command !== "request_open") return original(options);
                window.openReplies.push(() => original(options));
            };
        }""")
        saved_request = self.page.get_by_role("button", name="Fixture request")
        saved_request.click()
        checks.evaluate("element => { element.focus(); element.select(); }")
        self.page.keyboard.insert_text('{"status":404}')
        self.expect(checks).to_have_value("{}")
        self.assertFalse(save.evaluate("element => { element.focus(); return document.activeElement === element; }"))
        self.page.keyboard.press("Control+Enter")
        self.assertEqual(self.page.evaluate("window.transfers.length"), 0)
        self.page.evaluate("window.openReplies[0]()")
        self.expect(checks).to_have_value('{\n  "status": 200\n}')

        saved_request.click()
        self.page.get_by_role("button", name="New request").click()
        self.page.get_by_label("Request URL").fill("http://fixture.invalid/new")
        self.page.get_by_label("Request name").fill("New draft")
        checks.fill('{"status":201}')
        self.page.evaluate("window.openReplies[1]()")
        self.expect(checks).to_have_value('{"status":201}')
        save.click()
        self.expect(self.page.locator("#save-status")).to_have_text("Saved to project")
        self.assertNotIn("id", self.page.evaluate("window.lastSave"))
        self.assertEqual(
            self.page.evaluate('JSON.parse(localStorage.getItem("fixture-request")).checks'),
            {"status": 201},
        )
