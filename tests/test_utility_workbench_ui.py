"""Browser coverage for the Toolbox utility workbench under its production CSP."""

import base64
import functools
import json
import os
import re
import threading
import unittest
from http.server import ThreadingHTTPServer
from pathlib import Path

from test_control_center_ui import QuietHandler


ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "src" / "workbench"
CSP = re.search(r'pub const CSP: &str = "([^"]+)";', (ASSETS / "mod.rs").read_text())[1]
CATALOG = json.loads((ASSETS / "utilities.json").read_text(encoding="utf-8"))


class Handler(QuietHandler):
    def end_headers(self):
        self.send_header("Content-Security-Policy", CSP)
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def do_GET(self):
        if self.path == "/utilities-catalog.js":
            self.send_response(200)
            self.send_header("Content-Type", "text/javascript")
            self.end_headers()
            self.wfile.write(b"globalThis.thorUtilities = " + (ASSETS / "utilities.json").read_bytes() + b";")
            return
        if self.path == "/utilities":
            self.path = "/utilities.html"
        if self.path == "/tools":
            self.path = "/tools.html"
        super().do_GET()


@unittest.skipUnless(os.environ.get("THOR_TEST_CHROMIUM"), "No test Chromium supplied")
class UtilityWorkbenchUiTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        from playwright.sync_api import expect, sync_playwright

        cls.expect = staticmethod(expect)
        server = ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Handler, directory=ASSETS))
        cls.addClassCleanup(server.server_close)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        cls.addClassCleanup(server.shutdown)
        cls.origin = f"http://127.0.0.1:{server.server_port}"
        cls.url = cls.origin + "/utilities"
        playwright = sync_playwright().start()
        cls.addClassCleanup(playwright.stop)
        cls.browser = playwright.chromium.launch(executable_path=os.environ["THOR_TEST_CHROMIUM"])
        cls.addClassCleanup(cls.browser.close)

    def setUp(self):
        self.page = self.browser.new_page(viewport={"width": 950, "height": 750})
        self.addCleanup(self.page.close)
        self.errors = []
        self.requests = []
        self.page.on("pageerror", lambda error: self.errors.append(str(error)))
        self.page.on("request", lambda request: self.requests.append(request.url))
        self.page.goto(self.url)
        self.expect(self.page.get_by_role("heading", name="Developer utilities")).to_be_visible()

    def tearDown(self):
        self.assertEqual(self.errors, [])
        self.assertEqual([url for url in self.requests if not url.startswith(self.origin + "/")], [])

    def select(self, tool):
        name = next(item["name"] for item in CATALOG if item["id"] == tool)
        self.page.evaluate("(id) => location.hash = id", tool)
        self.expect(self.page.get_by_role("heading", name=name, exact=True)).to_be_visible()

    def paste(self, field, value):
        self.page.evaluate("(value) => navigator.clipboard.writeText(value)", value)
        field.clear()
        field.press("ControlOrMeta+V")

    def run_tool(self, tool, file=None, **parameters):
        return self.page.evaluate("""async ({tool, parameters, file}) => {
            const {run, tools} = thorUtilityCore;
            const values = Object.fromEntries(tools.get(tool).fields.map(({name, value}) => [name, value]));
            try {
              const inputFile = file === null ? undefined : new File([Uint8Array.from(atob(file), c => c.charCodeAt(0))], "fixture");
              return await run(tool, {...values, ...parameters}, inputFile);
            } catch (error) { return {error: error.message}; }
        }""", {"tool": tool, "parameters": parameters, "file": base64.b64encode(file).decode() if file else None})

    def test_toolbox_routing_keyboard_draft_and_reset(self):
        self.page.goto(self.origin + "/tools")
        self.page.get_by_role("link", name="Open developer utilities").click()
        self.expect(self.page.get_by_role("heading", name="Developer utilities")).to_be_visible()
        search = self.page.get_by_role("searchbox", name="Find a utility")
        search.fill("base64 file")
        self.expect(self.page.locator("#utility-list-status")).to_have_text("1 utility")
        self.page.keyboard.press("ArrowDown")
        button = self.page.get_by_role("button", name="Base64 text and files")
        self.expect(button).to_be_focused()
        self.page.keyboard.press("Enter")
        self.expect(button).to_have_attribute("aria-pressed", "true")
        self.assertTrue(self.page.url.endswith("/utilities#base64"))
        self.page.get_by_label("Text or Base64").fill("café 🚀")
        self.page.get_by_role("button", name="Run", exact=True).click()
        self.expect(self.page.locator("#utility-result")).to_have_text("Y2Fmw6kg8J+agA==")
        self.select("json")
        self.select("base64")
        self.expect(self.page.get_by_label("Text or Base64")).to_have_value("café 🚀")
        self.expect(self.page.locator("#utility-result")).to_have_text("Y2Fmw6kg8J+agA==")
        self.assertEqual(self.page.evaluate("[localStorage.length, sessionStorage.length]"), [0, 0])
        self.page.reload()
        self.expect(self.page.get_by_label("Text or Base64")).to_have_value("Order ✓ — 東京")
        self.expect(self.page.locator("#utility-result")).to_be_empty()

    def test_statistics_counts_ascii_line_endings_and_unicode_clusters(self):
        for value, expected in [
            ("", (0, 0, 0, 0, 0)),
            ("a\r\nb\rc\n", (7, 6, 3, 4, 7)),
            ("\r\r\n\n", (4, 3, 0, 4, 4)),
            ("a" * 262144, (262144, 262144, 1, 1, 262144)),
            ("e\u0301 👩‍💻\r\n", (8, 4, 1, 2, 17)),
        ]:
            result = self.run_tool("statistics", input=value)["text"]
            points, clusters, words, lines, size = expected
            self.assertEqual(result, (
                f"Unicode code points: {points}\nGraphemes: {clusters}\nWords: {words}\n"
                f"Lines: {lines}\nUTF-8 bytes: {size}"
            ))

    def test_statistics_run_displays_ascii_and_unicode_counts(self):
        self.select("statistics")
        field = self.page.get_by_label("Input text")
        run = self.page.get_by_role("button", name="Run", exact=True)
        for value, expected in [
            ("Red blue\nGold", "Unicode code points: 13\nGraphemes: 13\nWords: 3\nLines: 2\nUTF-8 bytes: 13"),
            ("e\u0301 👩‍💻\n", "Unicode code points: 7\nGraphemes: 4\nWords: 1\nLines: 2\nUTF-8 bytes: 16"),
        ]:
            with self.subTest(value=value):
                field.fill(value)
                run.click()
                self.expect(self.page.locator("#utility-status")).to_have_text("Complete")
                self.assertEqual(self.page.locator("#utility-result").text_content(), expected)

    def test_emoji_results_preserve_order_and_limit(self):
        self.select("emoji")
        search = self.page.get_by_label("Search by name or emoji")
        for query in ["", " ROCKET ", "🚀", "no match in this catalog"]:
            search.fill(query)
            self.page.get_by_role("button", name="Run", exact=True).click()
            expected = self.page.evaluate(r"""query => {
              const key = query.trim().toLowerCase();
              return thorUtilityEmoji.emoji.filter(e => e.label.toLowerCase().includes(key) || e.unicode === key)
                .slice(0, 100).map(e => e.unicode + "\t" + e.label).join("\n") || "No matching emoji.";
            }""", query)
            self.assertEqual(self.page.locator("#utility-result").text_content(), expected)

    def test_every_entry_has_a_working_example_or_actionable_input_prompt(self):
        report = self.page.evaluate("""async () => {
          const {tools, run} = thorUtilityCore;
          const results = [];
          for (const [id, definition] of tools) {
            try {
              const values = Object.fromEntries(definition.fields.map(({name, value}) => [name, value]));
              const result = await run(id, values);
              results.push([id, typeof result.text === "string" ? "" : "Missing text result"]);
            } catch (error) { results.push([id, error.message]); }
          }
          return results;
        }""")
        expected = {
            "hmac": "secret", "bcrypt": "password", "password": "128 characters",
            "encryption": "passphrase", "otp": "Base32", "mac-lookup": "IEEE",
            "pdf": "local PDF", "keyboard": "press a key",
        }
        self.assertEqual(set(dict(report)), {tool["id"] for tool in CATALOG})
        for tool, error in report:
            with self.subTest(tool=tool):
                if tool in expected:
                    self.assertIn(expected[tool], error)
                else:
                    self.assertEqual(error, "")

    def test_structured_round_trips_and_invalid_documents(self):
        original = {"service": "orders", "ports": [8080, 8443], "nested": {"enabled": True, "note": "a: b"}}
        yaml = self.run_tool("json", input=json.dumps(original), output="YAML")["text"]
        toml = self.run_tool("yaml", input=yaml, output="TOML")["text"]
        self.assertEqual(json.loads(self.run_tool("toml", input=toml)["text"]), original)
        self.assertEqual(json.loads(self.run_tool("yaml", input=self.run_tool("toml", input=toml, output="YAML")["text"], output="Formatted JSON")["text"]), original)
        for tool, parameters in (
            ("json", {"input": '{"ports":[8080,]}' }),
            ("json", {"input": '{"big":9007199254740993}'}),
            ("json", {"input": '{"reason":null}', "output": "TOML"}),
            ("yaml", {"input": "same: 1\nsame: 2"}),
            ("yaml", {"input": "a: &loop [*loop]"}),
            ("yaml", {"input": "a: !custom example"}),
            ("toml", {"input": '[service\nport = 8080'}),
            ("xml", {"input": "<catalog><item></catalog>"}),
            ("xml", {"input": '<!DOCTYPE item [<!ENTITY sample "no">]><item>&sample;</item>'}),
            ("csv", {"input": '[{"id":1},null]'}),
            ("compose", {"input": "docker run alpine | cat"}),
            ("compose", {"input": "docker run --unknown=yes redis"}),
        ):
            with self.subTest(tool=tool, parameters=parameters):
                self.assertIn("error", self.run_tool(tool, **parameters))
        xml = '<a id="a &amp; b">before <x/><![CDATA[>]]><!--note--> after</a>'
        tree = self.run_tool("xml", mode="XML to JSON", input=xml)["text"]
        rebuilt = self.run_tool("xml", mode="JSON tree to XML", input=tree)["text"]
        self.assertEqual(json.loads(self.run_tool("xml", mode="XML to JSON", input=rebuilt)["text"]), json.loads(tree))
        simple = self.run_tool("xml", mode="JSON object to XML", input='{"root":{"item":["a","b"]}}')["text"]
        self.assertIn("<item>a</item>\n  <item>b</item>", simple)
        self.assertIn("# retained", self.run_tool("yaml", input="# retained\nservice: cache")["text"])
        self.assertIn('"A, Inc."', self.run_tool("csv")["text"])
        compose = self.run_tool("compose")["text"]
        self.assertIn("container_name: cache", compose)
        self.assertIn("name: cache-data", compose)
        self.assertIn("No differences", self.run_tool("json-diff", first='{"a":1,"b":2}', second='{"b":2,"a":1}')["text"])
        self.assertIn("-beta", self.run_tool("text-diff")["text"])

    def test_json_format_and_diff_report_lossy_inputs(self):
        run = self.page.get_by_role("button", name="Run", exact=True)
        status = self.page.locator("#utility-status")
        result = self.page.locator("#utility-result")
        duplicate = r'{"items":[{"a":1,"\u0061":2}]}'
        underflow = '{"items":[-0.01E-500]}'
        valid = r'{"items":[{"a":1},{"a":2},5e-324,0.0e-500,"} \"a\":1e-500 {"]}'

        self.select("json")
        source = self.page.get_by_label("JSON source")
        source.fill(valid)
        run.click()
        self.expect(status).to_have_text("Complete")
        self.assertEqual(json.loads(result.text_content()), json.loads(valid))
        for text, error in (
            (duplicate, "duplicate JSON object key"),
            (underflow, "nonzero JSON number too small"),
            ('{"items":[9007199254740993]}', "outside the safe JSON range"),
        ):
            with self.subTest(text=text):
                source.fill(text)
                run.click()
                self.expect(status).to_have_attribute("data-error", "true", timeout=1000)
                self.expect(status).to_contain_text(error)
                self.expect(result).to_be_empty()
                self.expect(self.page.get_by_role("button", name="Copy result")).to_be_disabled()

        self.select("json-diff")
        before = self.page.get_by_label("Before (JSON)")
        after = self.page.get_by_label("After (JSON)")
        for first, second, error in (
            (duplicate, '{"items":[{"a":2}]}', "duplicate JSON object key"),
            ('{"a":0}', '{"a":1e-500}', "nonzero JSON number too small"),
        ):
            with self.subTest(first=first, second=second):
                before.fill(first)
                after.fill(second)
                run.click()
                self.expect(status).to_contain_text(error, timeout=1000)
                self.expect(result).to_be_empty()
        after.fill('{"a":0e-500}')
        run.click()
        self.expect(status).to_have_text("Complete")
        self.expect(result).to_have_text("No differences.")

    def test_other_json_conversions_reject_lossy_inputs(self):
        for tool, options, duplicate, underflow in (
            ("csv", {}, '[{"id":1,"id":2}]', '[{"id":1e-500}]'),
            ("xml", {"mode": "JSON object to XML"}, '{"root":1,"root":2}', '{"root":1e-500}'),
            ("xml", {"mode": "JSON tree to XML"}, '{"children":[],"children":[]}',
             '{"children":[{"name":"root","children":[]}],"extra":1e-500}'),
            ("encryption", {"mode": "Decrypt"}, '{"version":0,"version":1}', '{"version":1e-500}'),
        ):
            with self.subTest(tool=tool, options=options):
                self.assertIn("duplicate JSON object key", self.run_tool(tool, input=duplicate, **options).get("error", ""))
                self.assertIn("nonzero JSON number too small", self.run_tool(tool, input=underflow, **options).get("error", ""))

    def test_compose_warns_about_lifecycle_and_preserves_named_volumes(self):
        self.select("compose")
        command = self.page.get_by_label("Docker run command")
        run = self.page.get_by_role("button", name="Run", exact=True)
        output = self.page.locator("#utility-result")
        status = self.page.locator("#utility-status")
        detail = self.page.locator("#utility-detail")
        command.fill("docker run -d -v cache-data:/data:ro -v /tmp/sample:/bind --volume /anonymous redis:7")
        run.click()
        self.expect(status).to_have_text("Complete")
        compose = output.evaluate("(node) => thorUtilityFormats.parseDocument(node.textContent).toJS()")
        self.assertEqual(compose["volumes"], {"cache-data": {"name": "cache-data", "external": True}})
        self.assertEqual(compose["services"]["app"]["volumes"], [
            "cache-data:/data:ro", "/tmp/sample:/bind", "/anonymous",
        ])
        self.expect(detail).to_contain_text("Create any missing volumes")
        self.expect(detail).to_contain_text("docker compose up -d")
        for option in ("--rm", "--rm=true"):
            with self.subTest(option=option):
                command.fill(f"docker run {option} redis:7")
                run.click()
                self.expect(status).to_have_attribute("data-error", "true")
                self.expect(status).to_contain_text("docker compose run --rm")
                self.expect(output).to_be_empty()
                self.expect(detail).to_be_hidden()
                self.expect(self.page.get_by_role("button", name="Copy result")).to_be_disabled()
        command.fill("docker run --rm=false redis:7")
        run.click()
        self.expect(status).to_have_text("Complete")

    def test_compose_preserves_the_entrypoint_as_one_executable(self):
        self.select("compose")
        self.page.get_by_label("Docker run command").fill(
            'docker run --entrypoint "/opt/my app/run" alpine --verbose'
        )
        self.page.get_by_role("button", name="Run", exact=True).click()
        self.expect(self.page.locator("#utility-status")).to_have_text("Complete")
        service = self.page.locator("#utility-result").evaluate(
            "(node) => thorUtilityFormats.parseDocument(node.textContent).toJS().services.app"
        )
        self.assertEqual(service["entrypoint"], ["/opt/my app/run"])
        self.assertEqual(service["command"], ["--verbose"])

    def test_compose_preserves_an_explicitly_cleared_entrypoint(self):
        self.select("compose")
        command = self.page.get_by_label("Docker run command")
        run = self.page.get_by_role("button", name="Run", exact=True)
        status = self.page.locator("#utility-status")
        output = self.page.locator("#utility-result")
        for option in ('--entrypoint=""', '--entrypoint ""'):
            with self.subTest(option=option):
                command.fill(f"docker run {option} alpine echo hello")
                run.click()
                self.expect(status).to_have_text("Complete", timeout=1000)
                service = output.evaluate("(node) => thorUtilityFormats.parseDocument(node.textContent).toJS().services.app")
                self.assertEqual(service["entrypoint"], [])
                self.assertEqual(service["command"], ["echo", "hello"])

    def test_xml_formatter_and_tree_conversion_agree_on_valid_names(self):
        self.select("xml")
        source = self.page.get_by_label("XML source or JSON tree")
        mode = self.page.get_by_label("Operation")
        run = self.page.get_by_role("button", name="Run", exact=True)
        result = self.page.locator("#utility-result")
        xml = '<、root ℘="yes"><🚀/></、root>'
        source.fill(xml)
        run.click()
        self.expect(result).to_have_text('<、root ℘="yes">\n  <🚀/>\n</、root>', timeout=1000)

        mode.select_option("XML to JSON")
        run.click()
        self.expect(self.page.locator("#utility-status")).to_have_text("Complete")
        tree = result.text_content()
        mode.select_option("JSON tree to XML")
        source.fill(tree)
        run.click()
        self.expect(result).to_have_text(xml, timeout=1000)

    def test_binary_decodes_a_large_result_from_its_own_encoder(self):
        self.select("binary")
        field = self.page.get_by_label("Text or binary bytes")
        mode = self.page.get_by_label("Operation")
        run = self.page.get_by_role("button", name="Run", exact=True)
        result = self.page.locator("#utility-result")
        status = self.page.locator("#utility-status")
        sample = "café" * 7000
        field.fill(sample)
        run.click()
        self.expect(status).to_have_text("Complete")
        encoded = result.text_content()
        self.assertGreater(len(encoded), 256 * 1024)
        self.page.context.grant_permissions(["clipboard-read", "clipboard-write"])
        mode.select_option("Decode")
        self.paste(field, encoded)
        self.assertEqual(len(field.input_value()), len(encoded))
        run.click()
        self.expect(status).to_have_text("Complete", timeout=1000)
        self.assertEqual(result.text_content(), sample)

    def test_unicode_rejects_an_oversized_clipboard_result_without_truncation(self):
        self.select("unicode")
        self.page.context.grant_permissions(["clipboard-read", "clipboard-write"], origin=self.origin)
        field = self.page.get_by_label("Text or Unicode code points")
        run = self.page.get_by_role("button", name="Run", exact=True)
        copy = self.page.get_by_role("button", name="Copy result")
        status = self.page.locator("#utility-status")
        output = self.page.locator("#utility-result")
        field.fill("🚀" * 40000)
        run.click()
        self.expect(status).to_have_text("Complete")
        self.assertTrue(output.text_content() == ("U+1F680 " * 40000).rstrip())
        copy.click()
        self.expect(status).to_have_text("Copied")
        self.page.get_by_label("Operation").select_option("Decode")
        field.clear()
        field.press("ControlOrMeta+V")
        run.click()
        self.expect(status).to_contain_text("exceeds the 256 Ki character limit", timeout=1500)
        self.assertEqual(len(field.input_value()), 319999)
        self.expect(output).to_be_empty()
        self.expect(copy).to_be_disabled()

        self.paste(field, ("U+1F680 " * 32768).rstrip())
        run.click()
        self.expect(status).to_have_text("Complete")
        self.assertTrue(output.text_content() == "🚀" * 32768)

    def test_encoding_network_and_crypto_vectors(self):
        sample = "Order ✓ — 東京 🚀"
        for tool in ("base64", "binary", "unicode", "entities", "url-encoding"):
            enc, dec = ("Encode text", "Decode to text") if tool == "base64" else ("Encode", "Decode")
            result = self.run_tool(tool, mode=enc, input=sample)["text"]
            self.assertEqual(self.run_tool(tool, mode=dec, input=result)["text"], sample)
        for tool, parameters in (
            ("base64", {"mode": "Decode to text", "input": "YWJ!"}),
            ("base64", {"mode": "Decode to text", "input": "YR=="}),
            ("binary", {"mode": "Decode", "input": "111011"}),
            ("unicode", {"mode": "Decode", "input": "U+D800"}),
            ("url-encoding", {"mode": "Decode", "input": "%E4%A"}),
            ("ip4", {"input": "192.0.2.256"}),
            ("ip-range", {"input": "192.0.2.0/8"}),
            ("radix", {"input": "99", "from": "8"}),
            ("date", {"input": "2025-02-29"}),
            ("regex", {"pattern": "(unclosed"}),
            ("math", {"input": "function(3)"}),
            ("cron", {"minute": "60"}),
        ):
            with self.subTest(tool=tool, parameters=parameters):
                self.assertIn("error", self.run_tool(tool, **parameters))
        self.assertEqual(self.run_tool("radix", input="ffffffffffffffff", **{"from": "16", "to": "10"})["text"], "18446744073709551615")
        self.assertIn("192.0.2.48 – 192.0.2.49", self.run_tool("subnet", input="192.0.2.49/31")["text"])
        self.assertEqual(self.run_tool("hash", input="abc")["text"], "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        self.assertEqual(self.run_tool("otp", password="GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ", digits="8", time="59")["text"], "94287082")
        bcrypt = self.run_tool("bcrypt", password="fixture only", cost="4")["text"]
        self.assertEqual(self.run_tool("bcrypt", mode="Verify", password="fixture only", hash=bcrypt)["text"], "Password matches.")
        self.assertIn("0 / 4", self.run_tool("password", password="password")["text"])
        cipher = self.run_tool("encryption", password="fixture passphrase", input=sample)["text"]
        self.assertEqual(self.run_tool("encryption", mode="Decrypt", password="fixture passphrase", input=cipher)["text"], sample)
        self.assertIn("authenticated", self.run_tool("encryption", mode="Decrypt", password="wrong passphrase", input=cipher)["error"])

    def test_base64_round_trips_large_and_maximum_files_via_clipboard(self):
        self.select("base64")
        self.page.context.grant_permissions(["clipboard-read", "clipboard-write"], origin=self.origin)
        operation = self.page.get_by_label("Operation")
        local_file = self.page.get_by_label("Local file")
        text = self.page.get_by_label("Text or Base64")
        run = self.page.get_by_role("button", name="Run", exact=True)
        output = self.page.locator("#utility-result")
        status = self.page.locator("#utility-status")
        download = self.page.get_by_role("button", name="Download", exact=True)
        limit = 256 * 1024
        fixture = bytes(range(256)) * (limit // 256)

        for size in (200 * 1024, limit):
            with self.subTest(size=size):
                payload = fixture[:size]
                expected = base64.b64encode(payload).decode()
                operation.select_option("Encode file")
                local_file.set_input_files({"name": "fixture.bin", "mimeType": "application/octet-stream", "buffer": payload})
                run.click()
                self.expect(status).to_have_text("Complete")
                self.assertTrue(output.text_content() == expected[:16 * 1024], "Preview differs from expected Base64")
                self.expect(self.page.locator("#utility-detail")).to_contain_text("copies the full output")
                if size == limit:
                    # Exercise the fallback used when the Clipboard API cannot write.
                    self.page.evaluate("""() => {
                        navigator.clipboard.writeText = () => Promise.reject(new Error("fixture"));
                    }""")
                self.page.get_by_role("button", name="Copy result").click()
                self.expect(status).to_have_text("Copied")
                operation.select_option("Decode to file")
                text.clear()
                text.press("ControlOrMeta+V")
                self.assertTrue(text.input_value() == expected, "Pasted Base64 differs from the complete result")
                run.click()
                with self.page.expect_download() as result:
                    download.click()
                self.assertTrue(Path(result.value.path()).read_bytes() == payload, "Decoded bytes differ from the original file")

        oversized = fixture + b"\xff"
        operation.select_option("Encode file")
        local_file.set_input_files({"name": "oversized.bin", "mimeType": "application/octet-stream", "buffer": oversized})
        run.click()
        self.expect(status).to_have_text("The selected file exceeds this tool’s size limit.")
        self.expect(output).to_be_empty()
        self.expect(self.page.get_by_role("button", name="Copy result")).to_be_disabled()

        operation.select_option("Decode to file")
        encoded = base64.b64encode(oversized).decode()
        self.assertEqual(len(encoded), len(base64.b64encode(fixture)))
        text.fill(encoded)
        run.click()
        self.expect(status).to_have_text("The decoded file exceeds the 256 KiB size limit.")
        self.expect(output).to_be_empty()
        self.expect(download).to_be_hidden()

    def test_base64_text_accepts_full_utf8_output_and_rejects_oversized_input(self):
        self.select("base64")
        self.page.context.grant_permissions(["clipboard-read", "clipboard-write"], origin=self.origin)
        text = self.page.get_by_label("Text or Base64")
        operation = self.page.get_by_label("Operation")
        run = self.page.get_by_role("button", name="Run", exact=True)
        status = self.page.locator("#utility-status")
        output = self.page.locator("#utility-result")
        sample = ("€" * 255 + "\n") * 1024
        self.paste(text, sample + "a")
        run.click()
        self.expect(status).to_have_text("An input exceeds the 256 Ki character limit.")
        self.expect(output).to_be_empty()
        self.paste(text, sample)
        run.click()
        self.expect(status).to_have_text("Complete")
        copy = self.page.get_by_role("button", name="Copy result")
        copy.click()
        self.expect(status).to_have_text("Copied")
        encoded = self.page.evaluate("navigator.clipboard.readText()")
        self.assertTrue(encoded == base64.b64encode(sample.encode()).decode(), "Encoded UTF-8 differs from expected Base64")
        operation.select_option("Decode to text")
        wrapped = "\n".join(encoded[i:i + 76] for i in range(0, len(encoded), 76))
        self.paste(text, wrapped)
        self.assertTrue(text.input_value() == wrapped, "Wrapped Base64 paste was altered")
        run.click()
        self.expect(status).to_have_text("Complete")
        copy.click()
        self.expect(status).to_have_text("Copied")
        decoded = self.page.evaluate("navigator.clipboard.readText()")
        self.assertTrue(decoded == sample, "Decoded UTF-8 differs from the original text")

    def test_binary_download_qr_and_local_assignment(self):
        payload = b"\0\x01\xfftest\r\n"
        self.select("base64")
        self.page.get_by_label("Operation").select_option("Encode file")
        self.page.get_by_label("Local file").set_input_files({"name": "fixture.bin", "mimeType": "application/octet-stream", "buffer": payload})
        self.page.get_by_role("button", name="Run", exact=True).click()
        encoded = base64.b64encode(payload).decode()
        self.expect(self.page.locator("#utility-result")).to_have_text(encoded)
        self.page.get_by_label("Operation").select_option("Decode to file")
        self.page.get_by_label("Text or Base64").fill(encoded)
        self.page.get_by_role("button", name="Run", exact=True).click()
        with self.page.expect_download() as download:
            self.page.get_by_role("button", name="Download", exact=True).click()
        self.assertEqual(Path(download.value.path()).read_bytes(), payload)
        self.select("qr")
        self.page.get_by_role("button", name="Run", exact=True).click()
        image = self.page.get_by_role("img", name="Generated QR code")
        self.expect(image).to_be_visible()
        self.assertEqual(base64.b64decode(image.get_attribute("src").split(",")[1])[:8], b"\x89PNG\r\n\x1a\n")
        registry = b'Registry,Assignment,Organization Name,Organization Address\r\nMA-L,00005E,"Example, Inc.","Line 1\r\nLine 2"\r\nMA-S,00005E001,More Specific,Example'
        self.assertIn("More Specific", self.run_tool("mac-lookup", file=registry, input="00:00:5E:00:10:00")["text"])
        self.assertIn("error", self.run_tool("mac-lookup", file=b"wrong,columns\n1,2"))

    def test_pdf_integrity_and_tamper_detection(self):
        signed = base64.b64decode((ROOT / "tests/fixtures/utilities_signed_pdf.base64").read_bytes())
        intact = json.loads(self.run_tool("pdf", file=signed)["text"])[0]
        self.assertEqual(intact["bytesAfterCoveredRevision"], 0)
        self.assertTrue(intact["signers"][0]["signatureMatchesCoveredBytes"])
        self.assertIn("Thor test fixture", intact["signers"][0]["subject"])
        tampered = signed.replace(b"Thor signed fixture", b"Thor altered sample")
        changed = json.loads(self.run_tool("pdf", file=tampered)["text"])[0]
        self.assertFalse(changed["signers"][0]["signatureMatchesCoveredBytes"])
        self.assertIn("error", self.run_tool("pdf", file=b"not a PDF"))

    def test_inert_markup_keyboard_and_responsive_layout(self):
        self.select("html-editor")
        self.page.get_by_label("HTML source").fill('<p onclick="sample()">Keep <strong>this</strong></p><img src="https://example.invalid/resource" /><script>sample()</script>')
        self.page.get_by_role("button", name="Load source into editor").click()
        self.expect(self.page.get_by_role("textbox", name="Rich text editor")).to_have_text("Keep this")
        self.page.get_by_role("button", name="Show clean HTML").click()
        self.expect(self.page.locator("#utility-result")).to_have_text("<p>Keep <strong>this</strong></p>")
        self.select("keyboard")
        self.page.get_by_role("button", name="Capture key").focus()
        self.page.keyboard.press("Shift+A")
        self.expect(self.page.locator("#utility-result")).to_contain_text('"code": "KeyA"')
        self.page.keyboard.press("Tab")
        self.assertNotEqual(self.page.evaluate("document.activeElement.id"), "utility-keyboard")
        self.page.set_viewport_size({"width": 281, "height": 560})
        self.assertEqual(self.page.evaluate("document.documentElement.scrollWidth"), 281)

    def test_capture_screenshot_when_requested(self):
        directory = os.environ.get("THOR_UTILITY_SCREENSHOT_DIR")
        if not directory:
            self.skipTest("No screenshot destination supplied")
        self.select("json")
        self.page.get_by_role("button", name="Run", exact=True).click()
        self.expect(self.page.locator("#utility-status")).to_have_text("Complete")
        output = Path(directory)
        output.mkdir(parents=True, exist_ok=True)
        self.page.screenshot(path=output / "thor-utilities-json.png", full_page=True)
