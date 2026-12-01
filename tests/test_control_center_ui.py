"""Embedded UI smoke tests. Run with Python Playwright and THOR_TEST_CHROMIUM set."""

import functools
import json
import os
import threading
import unittest
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


class QuietHandler(SimpleHTTPRequestHandler):
    def log_message(self, *_args):
        pass


@unittest.skipUnless(os.environ.get("THOR_TEST_CHROMIUM"), "No test Chromium supplied")
class ControlCenterUiTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        from playwright.sync_api import expect, sync_playwright

        cls.expect = staticmethod(expect)
        root = Path(__file__).resolve().parents[1] / "src" / "workbench"
        inputs = json.loads((root / "feature_inputs.json").read_text(encoding="utf-8"))
        cls.inputs = {
            slug: inputs[slug]
            for slug in ("css-cascade", "performance-sla", "perf-budgets", "contract-testing")
        }
        server = ThreadingHTTPServer(
            ("127.0.0.1", 0), functools.partial(QuietHandler, directory=root)
        )
        cls.addClassCleanup(server.server_close)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        cls.addClassCleanup(server.shutdown)
        cls.url = f"http://127.0.0.1:{server.server_port}/tools.html"
        playwright = sync_playwright().start()
        cls.addClassCleanup(playwright.stop)
        cls.browser = playwright.chromium.launch(
            executable_path=os.environ["THOR_TEST_CHROMIUM"]
        )
        cls.addClassCleanup(cls.browser.close)

    def setUp(self):
        self.page = self.browser.new_page()
        self.addCleanup(self.page.close)
        self.page.add_init_script(
            """
            window.inputContracts = %s;
            window.invocations = [];
            window.cefQuery = ({request, onSuccess, onFailure}) => {
                const command = JSON.parse(request);
                if (command.command === "feature_list") {
                    onSuccess(JSON.stringify([
                        {name:"First tool", slug:"first", category:"QA", enabled:true, status:"Ready",
                         input:window.inputContracts["css-cascade"]},
                        {name:"Second tool", slug:"second", category:"QA", enabled:true, status:"Ready",
                         input:window.inputContracts["performance-sla"]},
                        {name:"Perf Budgets", slug:"perf-budgets", category:"Performance", enabled:true, status:"Ready",
                         input:window.inputContracts["perf-budgets"]},
                        {name:"Contract Testing", slug:"contract-testing", category:"QA", enabled:true, status:"Ready",
                         input:window.inputContracts["contract-testing"]},
                        {name:"Trace Diff", slug:"trace-diff", category:"Performance", enabled:true, status:"Ready"},
                        ...Array.from({length:139}, (_, index) => ({
                            name:"Fixture " + (index + 6), slug:"fixture-" + (index + 6),
                            category:"Frontend", enabled:index !== 138, status:"Ready"
                        }))
                    ]));
                    return;
                }
                window.invocations.push(command);
                window.finish = (success = true) => success
                    ? onSuccess(JSON.stringify({origin: command.slug, payload: command.payload}))
                    : onFailure(-1, "First tool failed");
            };
            """ % json.dumps(self.inputs)
        )
        self.page.goto(self.url)

    def pick(self, name):
        return self.page.get_by_role("button", name=f"{name} QA · Ready")

    def test_keyboard_selection_keeps_focus_and_reselection_keeps_input(self):
        first = self.pick("First tool")
        second = self.pick("Second tool")
        search = self.page.get_by_label("Find a feature")
        search.focus()
        self.page.keyboard.press("Tab")
        self.expect(first).to_be_focused()
        self.page.keyboard.press("Enter")
        self.expect(first).to_be_focused()
        self.expect(first).to_have_attribute("aria-pressed", "true")
        self.page.get_by_label("Input JSON").fill('{"draft":true}')
        first.focus()
        self.page.keyboard.press("Space")
        self.expect(self.page.get_by_label("Input JSON")).to_have_value('{"draft":true}')
        contract = self.page.locator("#feature-input-contract summary").first
        self.page.keyboard.press("Tab")
        self.expect(contract).to_be_focused()
        self.page.keyboard.press("Shift+Tab")
        self.expect(first).to_be_focused()
        self.page.keyboard.press("Shift+Tab")
        self.expect(search).to_be_focused()
        self.page.keyboard.press("Tab")
        self.page.keyboard.press("ArrowDown")
        self.expect(second).to_be_focused()
        self.expect(first).to_have_attribute("aria-pressed", "true")
        self.page.keyboard.press("Space")
        self.expect(second).to_be_focused()
        self.expect(second).to_have_attribute("aria-pressed", "true")
        self.expect(first).to_have_attribute("aria-pressed", "false")

    def test_catalog_arrows_reach_all_entries_with_one_tab_stop(self):
        group = self.page.get_by_role("group", name="Registered features")
        self.expect(group).to_have_accessible_description(
            "Use Up and Down to browse, and Enter or Space to select."
        )
        self.expect(self.page.locator("#feature-count")).to_have_text(
            "144 of 144 registered features"
        )
        self.expect(group.get_by_role("button")).to_have_count(144)
        first = self.pick("First tool")
        last = group.get_by_role("button", name="Fixture 144 Frontend · Disabled")
        self.page.get_by_label("Find a feature").focus()
        self.page.keyboard.press("Tab")
        self.expect(first).to_be_focused()
        self.page.keyboard.press("ArrowUp")
        self.expect(first).to_be_focused()
        self.page.keyboard.press("End")
        self.expect(last).to_be_focused()
        self.page.keyboard.press("ArrowDown")
        self.expect(last).to_be_focused()
        self.expect(group.locator('button[tabindex="0"]')).to_have_count(1)
        self.page.keyboard.press("ArrowUp")
        self.expect(group.get_by_role("button", name="Fixture 143 Frontend · Ready")).to_be_focused()
        self.page.keyboard.press("Home")
        self.expect(first).to_be_focused()
        self.page.keyboard.press("End")
        self.page.keyboard.press("Enter")
        self.expect(last).to_have_attribute("aria-pressed", "true")
        self.expect(self.page.get_by_role("button", name="Run feature")).to_be_disabled()
        self.assertEqual(self.page.evaluate("window.invocations"), [])

    def test_filter_keeps_selection_and_restores_original_order(self):
        first = self.pick("First tool")
        original_button = first.element_handle()
        self.pick("Second tool").click()
        search = self.page.get_by_label("Find a feature")
        search.fill("qa first")
        self.expect(first).to_be_visible()
        self.expect(self.pick("Second tool")).to_be_hidden()
        self.expect(self.page.get_by_role("heading", name="Second tool")).to_be_visible()
        self.expect(search).to_be_focused()
        self.page.keyboard.press("Tab")
        self.expect(first).to_be_focused()
        self.page.keyboard.press("ArrowDown")
        self.expect(first).to_be_focused()
        self.expect(first).to_have_attribute("aria-pressed", "false")
        self.page.keyboard.press("Shift+Tab")

        search.fill("no match")
        empty = self.page.get_by_text("No features match. Try another name or domain.", exact=True)
        self.expect(empty).to_be_visible()
        self.expect(self.page.locator("#feature-count")).to_have_text("0 of 144 registered features")
        self.expect(self.page.locator('#features button[tabindex="0"]')).to_have_count(0)
        self.page.keyboard.press("Tab")
        self.expect(self.page.locator("#feature-input-contract summary").first).to_be_focused()
        self.page.keyboard.press("Shift+Tab")
        self.expect(search).to_be_focused()

        search.clear()
        self.page.keyboard.press("Tab")
        self.expect(self.pick("Second tool")).to_be_focused()
        buttons = self.page.locator("#features").get_by_role("button")
        self.expect(buttons.nth(0)).to_have_accessible_name("First tool QA · Ready")
        self.expect(buttons.nth(1)).to_have_accessible_name("Second tool QA · Ready")
        self.expect(buttons.nth(1)).to_have_attribute("aria-pressed", "true")
        self.assertTrue(first.evaluate("(button, original) => button === original", original_button))

    def test_inflight_result_stays_with_its_original_selection(self):
        result = self.page.locator("#feature-result")
        status = self.page.locator("#feature-status")
        run = self.page.get_by_role("button", name="Run feature")
        self.pick("First tool").click()
        run.click()
        self.page.evaluate("location.hash = 'second'")
        self.expect(self.page.get_by_role("heading", name="Second tool")).to_be_visible()
        self.expect(run).to_have_attribute("aria-disabled", "true")
        self.assertFalse(run.evaluate("(button) => button.disabled"))
        payload = self.page.get_by_label("Input JSON")
        payload.fill('{"current":true}')
        self.page.evaluate("window.finish()")
        self.expect(status).to_have_text("Ready")
        self.expect(result).to_be_empty()
        self.expect(payload).to_have_value('{"current":true}')
        self.expect(run).to_be_enabled()
        run.click()
        self.page.evaluate("window.finish()")
        self.expect(result).to_contain_text('"origin": "second"')
        self.expect(result).to_contain_text('"current": true')

    def test_switching_away_and_back_still_discards_the_old_failure(self):
        status = self.page.locator("#feature-status")
        run = self.page.get_by_role("button", name="Run feature")
        self.pick("First tool").click()
        run.click()
        self.pick("Second tool").click()
        self.pick("First tool").click()
        self.page.evaluate("window.finish(false)")
        self.expect(status).to_have_text("Ready")
        self.expect(status).to_have_attribute("data-error", "false")
        self.expect(run).to_be_enabled()

    def test_invalid_json_explains_how_to_fix_it_without_calling_rust(self):
        self.pick("First tool").click()
        self.page.get_by_label("Input JSON").fill("{draft: true}")
        self.page.get_by_role("button", name="Run feature").click()
        self.expect(self.page.locator("#feature-status")).to_contain_text(
            "Property names and text values must use double quotes."
        )
        self.assertEqual(self.page.evaluate("window.invocations"), [])

    def test_drafts_and_results_follow_the_feature_until_edited(self):
        first = self.pick("First tool")
        second = self.pick("Second tool")
        payload = self.page.get_by_label("Input JSON")
        result = self.page.locator("#feature-result")
        run = self.page.get_by_role("button", name="Run feature")
        first.click()
        payload.fill('{"first":true}')
        run.click()
        self.page.evaluate("window.finish()")
        self.expect(result).to_contain_text('"first": true')
        second.click()
        self.expect(result).to_be_empty()
        payload.fill('{"second":true}')
        self.page.evaluate("location.hash = 'first'")
        self.expect(payload).to_have_value('{"first":true}')
        self.expect(result).to_contain_text('"first": true')
        payload.fill('{"edited":true}')
        self.expect(result).to_be_empty()
        run.click()
        payload.fill('{"editedAgain":true}')
        self.page.evaluate("window.finish()")
        self.expect(run).to_be_enabled()
        self.expect(result).to_be_empty()
        second.click()
        self.expect(payload).to_have_value('{"second":true}')
        first.click()
        self.expect(payload).to_have_value('{"editedAgain":true}')
        self.expect(result).to_be_empty()

    def test_sidebar_selection_updates_fragment_for_copy_and_reload(self):
        self.page.goto(f"{self.url}#contract-testing")
        heading = self.page.get_by_role("heading", level=1)
        self.expect(heading).to_have_text("Contract Testing")
        payload = self.page.get_by_label("Input JSON")
        payload.fill('{"contractDraft":true}')

        search = self.page.get_by_label("Find a feature")
        search.fill("Trace Diff")
        trace_diff = self.page.get_by_role("button", name="Trace Diff Performance · Ready")
        trace_diff.click()
        self.expect(heading).to_have_text("Trace Diff")
        self.expect(self.page).to_have_url(f"{self.url}#trace-diff")
        payload.fill('{"traceDraft":true}')

        # A fragment change is how Toolbox selects a tool in the open page.
        self.page.evaluate("location.hash = 'contract-testing'")
        self.expect(heading).to_have_text("Contract Testing")
        self.expect(payload).to_have_value('{"contractDraft":true}')
        trace_diff.click()
        self.expect(payload).to_have_value('{"traceDraft":true}')
        copied_url = self.page.url
        self.assertEqual(copied_url, f"{self.url}#trace-diff")

        self.page.reload()
        self.expect(heading).to_have_text("Trace Diff")
        self.expect(payload).to_have_value("{}")
        self.page.goto("about:blank")
        self.page.goto(copied_url)
        self.expect(heading).to_have_text("Trace Diff")
        self.page.evaluate("location.hash = ''")
        self.expect(heading).to_have_text("Developer Control Center")

    def test_feature_contract_loads_example_only_on_request(self):
        payload = self.page.get_by_label("Input JSON")
        contract = self.page.locator("#feature-input-contract")
        self.expect(contract).to_be_hidden()
        self.pick("First tool").click()
        self.expect(contract.locator("dt")).to_have_text("declarations · array of objects · Required")
        self.expect(contract.locator("dd")).to_contain_text("Optional important")
        self.expect(payload).to_have_value("{}")
        payload.fill('{"draft":true}')
        contract.get_by_text("Local example", exact=True).click()
        load = contract.get_by_role("button", name="Replace input with local example")
        self.expect(load).to_be_visible()
        self.expect(payload).to_have_value('{"draft":true}')
        load.click()
        self.expect(payload).to_be_focused()
        example = self.inputs["css-cascade"]["example"]
        self.assertEqual(json.loads(payload.input_value()), example)
        self.assertEqual(self.page.evaluate("window.invocations"), [])
        self.page.get_by_role("button", name="Run feature").click()
        self.assertEqual(self.page.evaluate("window.invocations"), [
            {"command": "feature_invoke", "slug": "first", "payload": example},
        ])

        self.page.evaluate("location.hash = 'second'")
        self.expect(contract).to_contain_text("takes no pasted evidence")
        self.expect(contract.locator("dt")).to_have_count(0)
        self.expect(contract.get_by_text("Local example", exact=True)).to_be_hidden()

    def test_budget_and_response_contract_help_matches_the_local_examples(self):
        contract = self.page.locator("#feature-input-contract")
        payload = self.page.get_by_label("Input JSON")
        for slug, name, details in [
            ("perf-budgets", "Perf Budgets Performance · Ready", ("status_codes", "max_p95_latency_ms")),
            ("contract-testing", "Contract Testing QA · Ready", ("response_schema", "explicit JSON null")),
        ]:
            with self.subTest(slug=slug):
                self.page.get_by_role("button", name=name).click()
                for detail in details:
                    self.expect(contract).to_contain_text(detail)
                contract.get_by_text("Local example", exact=True).click()
                contract.get_by_role("button", name="Load local example").click()
                example = self.inputs[slug]["example"]
                self.assertEqual(json.loads(payload.input_value()), example)
                self.page.get_by_role("button", name="Run feature").click()
                self.assertEqual(self.page.evaluate("window.invocations.at(-1)"), {
                    "command": "feature_invoke", "slug": slug, "payload": example,
                })
                self.page.evaluate("window.finish()")
