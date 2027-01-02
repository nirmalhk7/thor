"""Embedded API UI tests. Run with Python Playwright and THOR_TEST_CHROMIUM set."""

import functools
import json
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
                    if (!command.title.trim()) return onFailure(400, "Name must not be empty");
                    const saved = {...command, id:"r1", revision:1, request:{
                        ...command.request, headers:command.request.headers ?? [], query:command.request.query ?? []
                    }};
                    localStorage.setItem("fixture-request", JSON.stringify(saved));
                    onSuccess(JSON.stringify(saved));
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

    def import_collection(self, *names):
        self.upload_collection([
            {"name": name, "request": {"method": "GET", "url": f"http://localhost/{index}"}}
            for index, name in enumerate(names)
        ])

    def upload_collection(self, items):
        self.page.locator("#collection-file").set_input_files({
            "name": "fixtures.json",
            "mimeType": "application/json",
            "buffer": json.dumps({
                "info": {
                    "name": "Fixtures",
                    "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json",
                },
                "item": items,
            }).encode(),
        })

    def test_collection_import_keeps_original_project_while_switching(self):
        self.page.evaluate("""() => {
            const project = document.getElementById("project");
            project.add(new Option("Other project", "p2"));
            const original = window.cefQuery;
            window.importProjects = [];
            window.cefQuery = options => {
                const command = JSON.parse(options.request);
                if (command.command !== "request_save") return original(options);
                window.importProjects.push(command.project);
                const finish = () => options.onSuccess("{}");
                if (window.importProjects.length === 1) window.finishImport = finish;
                else finish();
            };
        }""")
        self.import_collection("first", "second")
        self.page.wait_for_function("typeof window.finishImport === 'function'")
        self.page.locator("#project").select_option("p2")
        self.page.evaluate("window.finishImport()")
        self.expect(self.page.locator("#message")).to_have_text("Enter a URL and send a request.")
        self.assertEqual(self.page.evaluate("window.importProjects"), ["p1", "p1"])
        self.expect(self.page.locator("#project")).to_have_value("p2")
        self.expect(self.page.locator("#project-notice")).to_be_hidden()
        self.assertEqual(self.page.evaluate("window.transfers"), [])
        self.page.locator("#project").select_option("p1")
        self.expect(self.page.locator("#project-notice")).to_contain_text("Imported 2 requests")

    def test_completed_import_reports_saves_when_refresh_fails(self):
        self.page.get_by_label("Request URL").fill("http://localhost/draft")
        self.page.get_by_label("Request name").fill("Current draft")
        self.page.get_by_role("tab", name="Checks").click()
        checks = self.page.get_by_label("Response checks (JSON)")
        checks.fill("{")
        self.page.get_by_role("button", name="Send").click()
        active_message = self.page.locator("#message").inner_text()
        self.assertIn("No request was sent.", active_message)
        self.page.evaluate("""() => {
            const original = window.cefQuery;
            window.cefQuery = options => {
                if (JSON.parse(options.request).command === "request_list") {
                    window.cefQuery = original;
                    return options.onFailure(500, "List unavailable.");
                }
                return original(options);
            };
        }""")
        self.import_collection("First")
        message = self.page.locator("#message")
        self.expect(message).to_have_text(active_message)
        notice = self.page.locator("#project-notice")
        self.expect(notice).to_have_attribute("data-error", "true", timeout=1500)
        self.assertEqual(self.page.evaluate('JSON.parse(localStorage.getItem("fixture-request")).title'), "First")
        self.expect(notice).to_contain_text("Imported 1", timeout=1000)
        self.expect(notice).to_contain_text("could not be refreshed")
        self.expect(notice).to_contain_text("Fixture")
        self.expect(self.page.locator("#collection-file")).to_be_enabled()
        self.page.reload()
        self.expect(self.page.locator("#requests").get_by_role("button")).to_have_text("First")

    def test_saved_requests_remain_openable_after_a_failed_list_refresh(self):
        self.import_collection("First")
        saved = self.page.locator("#requests").get_by_role("button", name="First")
        self.expect(saved).to_be_visible()
        self.page.evaluate("""() => {
            const original = window.cefQuery;
            window.cefQuery = options => {
                if (JSON.parse(options.request).command === "request_list") {
                    window.cefQuery = original;
                    return options.onFailure(500, "List temporarily unavailable.");
                }
                return original(options);
            };
        }""")
        saved.click()
        self.expect(self.page.locator("#message")).to_have_text("Saved request opened.")
        self.expect(self.page.locator("#project-notice")).to_contain_text("Opened “First” from project “Fixture”")
        self.expect(self.page.locator("#project-notice")).to_contain_text("List temporarily unavailable.")
        self.expect(saved).to_have_attribute("aria-current", "true", timeout=1200)
        saved.click()
        self.expect(self.page.locator("#message")).to_have_text("Saved request opened.")
        self.expect(self.page.locator("#project-notice")).to_contain_text("Opened “First” from project “Fixture”")
        self.expect(self.page.get_by_label("Request URL")).to_have_value("http://localhost/0")

    def test_late_save_refresh_failure_keeps_rows_and_reports_without_replacing_new_draft(self):
        self.import_collection("Existing")
        existing = self.page.locator("#requests").get_by_role("button", name="Existing")
        self.expect(existing).to_be_visible()
        self.page.get_by_label("Request URL").fill("http://localhost/late-save")
        self.page.get_by_label("Request name").fill("Late save")
        self.page.evaluate("""() => {
            const original = window.cefQuery;
            window.cefQuery = options => {
                const command = JSON.parse(options.request);
                if (command.command === "request_save") {
                    window.finishLateSave = () => {
                        const saved = {...command, id:"r2", revision:1};
                        localStorage.setItem("fixture-request-late", JSON.stringify(saved));
                        options.onSuccess(JSON.stringify(saved));
                    };
                    return;
                }
                if (command.command === "request_list") {
                    window.cefQuery = original;
                    return options.onFailure(500, "List temporarily unavailable.");
                }
                return original(options);
            };
        }""")
        self.page.get_by_role("button", name="Save request").click()
        self.page.wait_for_function("typeof window.finishLateSave === 'function'")
        self.page.get_by_role("button", name="New request").click()
        url = self.page.get_by_label("Request URL")
        title = self.page.get_by_label("Request name")
        url.fill("http://localhost/newer-draft")
        title.fill("Newer draft")
        self.page.get_by_role("tab", name="Checks").click()
        checks = self.page.get_by_label("Response checks (JSON)")
        checks.fill("{")
        self.page.get_by_role("button", name="Send").click()
        active_message = self.page.locator("#message").inner_text()
        self.assertIn("No request was sent.", active_message)
        self.page.evaluate("window.finishLateSave()")
        self.expect(self.page.locator("#message")).to_have_text(active_message)
        notice = self.page.locator("#project-notice")
        self.expect(notice).to_have_attribute("data-error", "true", timeout=1500)
        self.expect(notice).to_contain_text("Late save")
        self.expect(notice).to_contain_text("Fixture")
        self.expect(notice).to_contain_text("List temporarily unavailable.")
        self.expect(existing).to_be_visible()
        self.expect(url).to_have_value("http://localhost/newer-draft")
        self.expect(title).to_have_value("Newer draft")
        self.expect(self.page.locator("#dirty")).to_have_text("Unsaved changes")

    def test_late_save_failure_reports_origin_without_replacing_newer_feedback(self):
        self.delay_saves()
        self.page.get_by_label("Request URL").fill("http://localhost/late-write")
        self.page.get_by_label("Request name").fill("Late write")
        self.page.get_by_role("button", name="Save request").click()
        self.page.wait_for_function("window.saves?.length === 1")
        self.page.get_by_role("button", name="New request").click()
        self.page.get_by_label("Request URL").fill("http://localhost/newer-draft")
        self.page.get_by_label("Request name").fill("Newer draft")
        self.page.get_by_role("tab", name="Checks").click()
        self.page.get_by_label("Response checks (JSON)").fill("{")
        self.page.get_by_role("button", name="Send").click()
        active_message = self.page.locator("#message").inner_text()
        self.assertIn("No request was sent.", active_message)
        self.page.evaluate("window.saves[0].fail()")
        self.expect(self.page.locator("#message")).to_have_text(active_message)
        notice = self.page.locator("#project-notice")
        self.expect(notice).to_have_attribute("data-error", "true", timeout=1500)
        self.expect(notice).to_contain_text("Late write")
        self.expect(notice).to_contain_text("Fixture")
        self.expect(notice).to_contain_text("Fixture write failed.")
        self.expect(self.page.get_by_label("Request URL")).to_have_value("http://localhost/newer-draft")
        self.expect(self.page.get_by_label("Request name")).to_have_value("Newer draft")

    def test_late_save_failure_does_not_replace_cancelled_feedback(self):
        self.delay_saves()
        self.page.get_by_label("Request URL").fill("http://localhost/late-write")
        self.page.get_by_label("Request name").fill("Late write")
        self.page.get_by_role("button", name="Save request").click()
        self.page.wait_for_function("window.saves?.length === 1")
        self.page.get_by_role("button", name="New request").click()
        self.page.get_by_label("Request URL").fill("http://localhost/cancelled")
        self.page.get_by_role("button", name="Send").click()
        self.page.get_by_role("button", name="Cancel").click()
        self.expect(self.page.locator("#message")).to_have_text("Request cancelled.")
        self.page.evaluate("window.saves[0].fail()")
        self.expect(self.page.locator("#message")).to_have_text("Request cancelled.")
        self.expect(self.page.locator("#project-notice")).to_contain_text("Late write")
        self.expect(self.page.locator("#project-notice")).to_contain_text("Fixture write failed.")

    def test_same_draft_late_save_failure_does_not_replace_validation_feedback(self):
        self.delay_saves()
        self.page.get_by_label("Request URL").fill("http://localhost/late-write")
        self.page.get_by_label("Request name").fill("Late write")
        self.page.get_by_role("button", name="Save request").click()
        self.page.wait_for_function("window.saves?.length === 1")
        self.page.get_by_role("tab", name="Checks").click()
        self.page.get_by_label("Response checks (JSON)").fill("{")
        self.page.get_by_role("button", name="Send").click()
        validation_message = self.page.locator("#message").inner_text()
        self.assertIn("No request was sent.", validation_message)

        self.page.evaluate("window.saves[0].fail()")

        self.expect(self.page.locator("#message")).to_have_text(validation_message)
        notice = self.page.locator("#project-notice")
        self.expect(notice).to_have_attribute("data-error", "true", timeout=1500)
        self.expect(notice).to_contain_text("Late write")
        self.expect(notice).to_contain_text("Fixture")
        self.expect(notice).to_contain_text("Fixture write failed.")

    def test_same_draft_late_save_failure_does_not_replace_cancelled_feedback(self):
        self.delay_saves()
        self.page.get_by_label("Request URL").fill("http://localhost/late-write")
        self.page.get_by_label("Request name").fill("Late write")
        self.page.get_by_role("button", name="Save request").click()
        self.page.wait_for_function("window.saves?.length === 1")
        self.page.get_by_role("button", name="Send").click()
        self.expect(self.page.get_by_role("button", name="Cancel")).to_be_enabled()
        self.page.get_by_role("button", name="Cancel").click()
        self.expect(self.page.locator("#message")).to_have_text("Request cancelled.")

        self.page.evaluate("window.saves[0].fail()")

        self.expect(self.page.locator("#message")).to_have_text("Request cancelled.")
        notice = self.page.locator("#project-notice")
        self.expect(notice).to_have_attribute("data-error", "true", timeout=1500)
        self.expect(notice).to_contain_text("Late write")
        self.expect(notice).to_contain_text("Fixture")
        self.expect(notice).to_contain_text("Fixture write failed.")

    def test_obsolete_refresh_failure_does_not_surface_after_newer_import_refresh(self):
        self.page.get_by_label("Request URL").fill("http://localhost/late-save")
        self.page.get_by_label("Request name").fill("Late save")
        self.page.evaluate("""() => {
            const original = window.cefQuery;
            window.cefQuery = options => {
                const command = JSON.parse(options.request);
                if (command.command === "request_save" && command.title === "Late save") {
                    window.finishLateSave = () => options.onSuccess(JSON.stringify({...command, id:"r2", revision:1}));
                    return;
                }
                if (command.command === "request_list" && !window.delayOldList) {
                    window.delayOldList = true;
                    window.rejectOldList = () => options.onFailure(500, "Obsolete refresh failed.");
                    return;
                }
                return original(options);
            };
        }""")
        self.page.get_by_role("button", name="Save request").click()
        self.page.wait_for_function("typeof window.finishLateSave === 'function'")
        self.page.evaluate("window.finishLateSave()")
        self.page.wait_for_function("typeof window.rejectOldList === 'function'")
        self.import_collection("Imported while refreshing")
        notice = self.page.locator("#project-notice")
        self.expect(notice).to_contain_text("Imported 1 request")
        self.page.evaluate("window.rejectOldList()")
        self.expect(notice).to_contain_text("Imported 1 request")
        self.expect(notice).not_to_contain_text("Obsolete refresh failed.")

    def test_open_refresh_failure_does_not_replace_newer_feedback(self):
        self.import_collection("Opened request")
        self.page.evaluate("""() => {
            const original = window.cefQuery;
            window.cefQuery = options => {
                if (JSON.parse(options.request).command === "request_list") {
                    window.rejectOpenRefresh = () => options.onFailure(500, "Open list unavailable.");
                    window.cefQuery = original;
                    return;
                }
                return original(options);
            };
        }""")
        self.page.locator("#requests").get_by_role("button", name="Opened request").click()
        self.page.wait_for_function("typeof window.rejectOpenRefresh === 'function'")
        self.page.get_by_label("Request URL").fill("http://localhost/newer-open-draft")
        self.page.get_by_label("Request name").fill("Newer open draft")
        self.page.get_by_role("tab", name="Checks").click()
        self.page.get_by_label("Response checks (JSON)").fill("{")
        self.page.get_by_role("button", name="Send").click()
        active_message = self.page.locator("#message").inner_text()
        self.assertIn("No request was sent.", active_message)
        self.page.evaluate("window.rejectOpenRefresh()")
        self.expect(self.page.locator("#message")).to_have_text(active_message)
        notice = self.page.locator("#project-notice")
        self.expect(notice).to_have_attribute("data-error", "true", timeout=1500)
        self.expect(notice).to_contain_text("Opened request")
        self.expect(notice).to_contain_text("Fixture")
        self.expect(notice).to_contain_text("Open list unavailable.")

    def test_old_list_failure_does_not_overwrite_the_current_project(self):
        self.import_collection("First")
        saved = self.page.locator("#requests").get_by_role("button", name="First")
        self.expect(saved).to_be_visible()
        self.page.evaluate("""() => {
            document.getElementById("project").add(new Option("Other project", "p2"));
            const original = window.cefQuery;
            window.cefQuery = options => {
                const command = JSON.parse(options.request);
                if (command.command !== "request_list") return original(options);
                if (command.project === "p2") {
                    window.rejectOldList = () => options.onFailure(500, "Old list unavailable.");
                    return;
                }
                return original(options);
            };
        }""")
        project = self.page.locator("#project")
        project.select_option("p2")
        self.expect(saved).to_have_count(0)
        project.select_option("p1")
        self.expect(saved).to_be_visible()
        self.page.evaluate("window.rejectOldList()")
        self.expect(self.page.locator("#message")).to_have_text("Enter a URL and send a request.")

    def test_failed_save_preserves_draft_for_retry(self):
        url = self.page.get_by_label("Request URL")
        title = self.page.get_by_label("Request name")
        url.fill("http://localhost/draft")
        title.fill("Retry fixture")
        self.page.evaluate("""() => {
            const original = window.cefQuery;
            window.cefQuery = options => {
                if (JSON.parse(options.request).command !== "request_save") return original(options);
                window.cefQuery = original;
                return options.onFailure(500, "Fixture disk write interrupted.");
            };
        }""")
        save = self.page.get_by_role("button", name="Save request")
        save.click()
        self.expect(self.page.locator("#message")).to_have_text("Fixture disk write interrupted.")
        self.expect(self.page.locator("#dirty")).to_have_text("Unsaved changes")
        self.expect(url).to_have_value("http://localhost/draft")
        self.expect(title).to_have_value("Retry fixture")
        self.assertIsNone(self.page.evaluate('localStorage.getItem("fixture-request")'))
        save.click()
        self.expect(self.page.locator("#save-status")).to_have_text("Saved to project")
        self.page.reload()
        self.page.get_by_role("button", name="Retry fixture").click()
        self.expect(url).to_have_value("http://localhost/draft")

    def test_title_only_save_preserves_imported_text_body_after_a_failed_write(self):
        raw = "Café\r\n東京\r👩🏽‍💻\n"
        self.upload_collection([{
            "name": "Imported text",
            "request": {
                "method": "POST", "url": "http://localhost/fixture",
                "body": {"mode": "raw", "raw": raw},
            },
        }])
        self.page.get_by_role("button", name="Imported text").click()
        title = self.page.get_by_label("Request name")
        self.expect(title).to_have_value("Imported text")
        title.fill("Renamed text")
        self.delay_saves()
        save = self.page.get_by_role("button", name="Save request")
        save.click()
        self.page.evaluate("window.saves[0].fail()")
        self.expect(self.page.locator("#message")).to_contain_text("Fixture write failed")
        self.expect(self.page.locator("#dirty")).to_have_text("Unsaved changes")
        stored_body = 'JSON.parse(localStorage.getItem("fixture-request")).request.body.text'
        self.assertEqual(self.page.evaluate(stored_body), raw)
        save.click()
        self.page.evaluate("window.saves[1].finish()")
        self.expect(self.page.locator("#save-status")).to_have_text("Saved to project")
        self.assertEqual(self.page.evaluate(stored_body), raw)

        self.page.reload()
        self.page.get_by_role("button", name="Renamed text").click()
        self.expect(title).to_have_value("Renamed text")
        self.page.get_by_role("tab", name="Body").click()
        self.page.get_by_label("Request body").fill("Edited\n東京")
        save.click()
        self.expect(self.page.locator("#save-status")).to_have_text("Saved to project")
        self.assertEqual(self.page.evaluate(stored_body), "Edited\n東京")

    def test_rejects_json_body_numbers_that_would_change_on_save(self):
        self.page.get_by_label("Request URL").fill("http://localhost/fixture")
        self.page.get_by_label("Request name").fill("Order")
        self.page.get_by_role("tab", name="Body").click()
        self.page.get_by_label("Body format").select_option("json")
        body = self.page.get_by_label("Request body")
        save = self.page.get_by_role("button", name="Save request")
        for value in ("9007199254740993", "9007199254740991.1", "1e-400"):
            original = '{"order":' + value + '}'
            body.fill(original)
            save.click()
            self.expect(self.page.locator("#message")).to_contain_text("without losing precision", timeout=1500)
            self.expect(body).to_have_value(original)
            self.assertIsNone(self.page.evaluate('localStorage.getItem("fixture-request")'))
        body.fill('{"quoted":"9007199254740993","safe":9007199254740991,"decimal":1.20e-1}')
        save.click()
        self.expect(self.page.locator("#save-status")).to_have_text("Saved to project")
        self.assertEqual(
            self.page.evaluate('JSON.parse(localStorage.getItem("fixture-request")).request.body.value'),
            {"quoted": "9007199254740993", "safe": 9007199254740991, "decimal": 0.12},
        )

    def test_collection_import_rejects_whitespace_title_before_writing(self):
        self.import_collection("First", "   ")
        self.expect(self.page.locator("#project-notice")).to_contain_text("Request 2 needs a non-empty name.", timeout=1000)
        self.assertIsNone(self.page.evaluate('localStorage.getItem("fixture-request")'))
        self.expect(self.page.locator("#requests")).to_have_text("Save your first request here.")

    def test_collection_import_reports_and_lists_requests_saved_before_failure(self):
        self.page.evaluate("""() => {
            const original = window.cefQuery;
            window.cefQuery = options => {
                const command = JSON.parse(options.request);
                if (command.command === "request_save" && command.title === "Second") {
                    return options.onFailure(500, "Fixture write failed.");
                }
                return original(options);
            };
        }""")
        self.import_collection("First", "Second", "Third")
        self.expect(self.page.locator("#project-notice")).to_contain_text("Saved the first 1 of 3 requests", timeout=1000)
        self.expect(self.page.locator("#project-notice")).to_contain_text("Fixture write failed.")
        self.expect(self.page.locator("#requests").get_by_role("button")).to_have_text("First")
        self.assertEqual(self.page.evaluate("window.transfers"), [])

    def test_opened_request_keeps_its_query_pairs_until_params_are_edited(self):
        self.upload_collection([{
            "name": "Imported query",
            "request": {
                "method": "GET",
                "url": "http://127.0.0.1/fixture?greeting=%20%20hello%20%20&feature%3Dflag=on",
            },
        }])
        self.page.get_by_role("button", name="Imported query").click()
        self.page.get_by_label("Request URL").fill("http://127.0.0.1/updated")
        send = self.page.locator("#send")
        send.click()
        query = [
            {"name": "greeting", "value": "  hello  "},
            {"name": "feature=flag", "value": "on"},
        ]
        self.assertEqual(self.page.evaluate("window.transfers[0].command.request.query"), query)
        self.page.evaluate("window.respond(0)")
        self.page.get_by_role("button", name="Save request").click()
        self.expect(self.page.locator("#save-status")).to_have_text("Saved to project")
        self.assertEqual(self.page.evaluate('JSON.parse(localStorage.getItem("fixture-request")).request.query'), query)

        self.page.get_by_label("Query parameters").fill(" feature = flag=off ")
        send.click()
        self.assertEqual(self.page.evaluate("window.transfers[1].command.request.query"), [
            {"name": "feature", "value": "flag=off"},
        ])

    def test_opened_form_keeps_its_pairs_until_the_body_is_edited(self):
        self.upload_collection([{
            "name": "Imported form",
            "request": {
                "method": "POST",
                "url": "http://127.0.0.1/fixture",
                "body": {"mode": "urlencoded", "urlencoded": [
                    {"key": "greeting", "value": "  hello  "},
                    {"key": "feature=flag", "value": "on"},
                ]},
            },
        }])
        self.page.get_by_role("button", name="Imported form").click()
        send = self.page.locator("#send")
        send.click()
        entries = [
            {"name": "greeting", "value": "  hello  "},
            {"name": "feature=flag", "value": "on"},
        ]
        self.assertEqual(self.page.evaluate("window.transfers[0].command.request.body.entries"), entries)
        self.page.evaluate("window.respond(0)")
        self.page.get_by_role("button", name="Save request").click()
        self.expect(self.page.locator("#save-status")).to_have_text("Saved to project")
        self.assertEqual(
            self.page.evaluate('JSON.parse(localStorage.getItem("fixture-request")).request.body.entries'), entries,
        )

        self.page.get_by_role("tab", name="Body").click()
        self.page.get_by_label("Request body").fill(" feature = flag=off ")
        send.click()
        self.assertEqual(self.page.evaluate("window.transfers[1].command.request.body.entries"), [
            {"name": "feature", "value": "flag=off"},
        ])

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

        export_collection = self.page.get_by_role("button", name="Export saved requests")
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

    def test_checks_evaluate_the_submitted_input(self):
        self.page.get_by_label("Request URL").fill("http://localhost/fixture")
        self.page.get_by_role("tab", name="Checks").click()
        checks = self.page.get_by_label("Response checks (JSON)")
        checks.fill('{"status":200}')
        self.page.locator("#send").click()
        checks.fill('{"status":404}')
        self.page.evaluate("window.respond(0)")
        self.expect(self.page.locator("#check-results")).to_have_text("PASS · HTTP status is 200")

    def test_invalid_checks_clear_prior_success_before_retry(self):
        self.page.get_by_label("Request URL").fill("http://localhost/first")
        self.page.get_by_role("tab", name="Checks").click()
        checks = self.page.get_by_label("Response checks (JSON)")
        checks.fill('{"status":200}')
        send = self.page.locator("#send")
        send.click()
        self.page.evaluate("window.respond(0, 'first response')")
        results = self.page.locator("#check-results")
        self.expect(results).to_contain_text("PASS")
        self.page.get_by_label("Request URL").fill("http://localhost/second")
        checks.fill('{"status":')
        send.click()
        self.assertEqual(self.page.evaluate("window.transfers.length"), 1)
        self.expect(results).to_be_empty(timeout=1000)
        self.expect(self.page.locator("#response-body")).to_be_empty()
        self.expect(self.page.locator("#copy-response")).to_be_disabled()
        self.expect(self.page.locator("#response-summary")).to_have_text("No request sent")
        checks.fill('{"status":201}')
        send.click()
        self.page.evaluate("window.respond(1)")
        self.expect(results).to_have_text("FAIL · HTTP status is 201")

    def test_invalid_response_checks_do_not_send_post(self):
        self.page.get_by_label("HTTP method").fill("POST")
        self.page.get_by_label("Request URL").fill("http://127.0.0.1/fixture")
        self.page.get_by_role("tab", name="Checks").click()
        checks = self.page.get_by_label("Response checks (JSON)")
        send = self.page.locator("#send")
        checks.fill('{"status":')
        send.click()
        self.assertEqual(self.page.evaluate("window.transfers.length"), 0)
        self.expect(self.page.locator("#message")).to_contain_text("No request was sent.")

        checks.fill('{"headers":{"Accept":false}}')
        send.click()
        self.assertEqual(self.page.evaluate("window.transfers.length"), 0)
        self.expect(self.page.locator("#message")).to_contain_text("Expected headers must be a JSON object of strings.")

        checks.fill('{"status":200}')
        send.click()
        self.assertEqual(self.page.evaluate("window.transfers[0].command.request.method"), "POST")
        self.page.evaluate("window.respond(0)")
        self.expect(self.page.locator("#check-results")).to_have_text("PASS · HTTP status is 200")

    def delay_saves(self):
        self.page.evaluate("""() => {
            const original = window.cefQuery;
            window.saves = [];
            window.cefQuery = options => {
                const command = JSON.parse(options.request);
                if (command.command !== "request_save") return original(options);
                const finish = () => original({...options, onSuccess: value => {
                    const saved = {...JSON.parse(value), revision: window.saves.length};
                    localStorage.setItem("fixture-request", JSON.stringify(saved));
                    options.onSuccess(JSON.stringify(saved));
                }});
                const fail = () => options.onFailure(500, "Fixture write failed.");
                window.saves.push({command, finish, fail});
            };
        }""")

    def test_save_completing_after_new_request_refreshes_only_the_list(self):
        self.delay_saves()
        url = self.page.get_by_label("Request URL")
        url.fill("http://localhost/first")
        self.page.get_by_label("Request name").fill("First")
        self.page.locator("#save").click()
        self.page.locator("#new-request").click()
        url.fill("http://localhost/second")
        self.page.evaluate("window.saves[0].finish()")
        saved = self.page.locator("#requests").get_by_role("button", name="First")
        self.expect(saved).to_be_visible(timeout=2000)
        self.expect(saved).to_have_attribute("aria-current", "false")
        self.expect(url).to_have_value("http://localhost/second")
        self.expect(self.page.locator("#dirty")).to_have_text("Unsaved changes")
        self.expect(self.page.locator("#save-status")).to_be_empty()

    def test_save_completion_keeps_newer_edits_unsaved(self):
        self.delay_saves()
        url = self.page.get_by_label("Request URL")
        title = self.page.get_by_label("Request name")
        save = self.page.get_by_role("button", name="Save request")
        self.page.get_by_role("tab", name="Checks").click()
        checks = self.page.get_by_label("Response checks (JSON)")
        dirty = self.page.locator("#dirty")
        url.fill("http://127.0.0.1/first")
        title.fill("First")
        checks.fill('{"status":200}')
        save.click()
        url.fill("http://127.0.0.1/second")
        title.fill("Second")
        checks.fill('{"status":201}')
        self.page.evaluate("window.saves[0].finish()")
        self.expect(self.page.get_by_role("button", name="First", exact=True)).to_be_visible()
        self.expect(dirty).to_have_text("Unsaved changes", timeout=1000)
        self.expect(self.page.locator("#save-status")).not_to_have_text("Saved to project")
        self.assertEqual(self.page.evaluate("window.saves[0].command.request.url"), "http://127.0.0.1/first")

        save.click()
        command = self.page.evaluate("window.saves[1].command")
        self.assertEqual((command["id"], command["revision"]), ("r1", 1))
        self.assertEqual((command["title"], command["request"]["url"], command["checks"]), (
            "Second", "http://127.0.0.1/second", {"status": 201},
        ))
        self.page.evaluate("window.saves[1].finish()")
        self.expect(dirty).to_have_text("Saved")
        title.fill("Renamed")
        self.expect(dirty).to_have_text("Unsaved changes")
        self.expect(self.page.locator("#save-status")).to_be_empty()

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
        self.expect(checks).to_have_value('{"status":200}')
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

    def test_failed_open_preserves_unsaved_request_and_can_retry(self):
        url = self.page.get_by_label("Request URL")
        name = self.page.get_by_label("Request name")
        self.page.get_by_role("tab", name="Checks").click()
        checks = self.page.get_by_label("Response checks (JSON)")
        url.fill("http://fixture.invalid/saved")
        name.fill("Saved fixture")
        self.page.get_by_role("button", name="Save request").click()
        self.expect(self.page.locator("#save-status")).to_have_text("Saved to project")
        self.page.get_by_role("button", name="New request").click()
        url.fill("http://fixture.invalid/draft")
        name.fill("Unsaved fixture")
        checks.fill('{"status":201}')
        self.page.evaluate("""() => {
            const original = window.cefQuery;
            window.cefQuery = options => {
                if (JSON.parse(options.request).command !== "request_open") return original(options);
                window.rejectRead = () => options.onFailure(500, "Fixture disk read interrupted.");
                window.cefQuery = original;
            };
        }""")
        saved = self.page.get_by_role("button", name="Saved fixture")
        saved.click()
        self.page.evaluate("window.rejectRead()")
        self.expect(self.page.locator("#message")).to_have_text("Fixture disk read interrupted.")
        self.expect(url).to_have_value("http://fixture.invalid/draft", timeout=1500)
        self.expect(name).to_have_value("Unsaved fixture")
        self.expect(checks).to_have_value('{"status":201}')
        self.expect(self.page.locator("#dirty")).to_have_text("Unsaved changes")
        self.expect(self.page.locator("#save")).to_be_enabled()
        self.assertEqual(self.page.evaluate("window.transfers"), [])
        saved.click()
        self.expect(url).to_have_value("http://fixture.invalid/saved")
        self.expect(self.page.locator("#dirty")).to_have_text("Saved")
