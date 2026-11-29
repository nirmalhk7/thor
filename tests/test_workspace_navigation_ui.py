"""Test Thor's hosted start page with synthetic browser navigations."""

import os
import unittest
from pathlib import Path


@unittest.skipUnless(os.environ.get("THOR_TEST_CHROMIUM"), "No test Chromium supplied")
class WorkspaceNavigationUiTests(unittest.TestCase):
    def test_schemeless_loopback_hosts_with_queries_or_fragments_use_http(self):
        from playwright.sync_api import sync_playwright

        root = Path(__file__).resolve().parents[1] / "src" / "workbench"
        with sync_playwright() as runtime, runtime.chromium.launch(
            executable_path=os.environ["THOR_TEST_CHROMIUM"]
        ) as browser:
            page = browser.new_page()

            def serve(route):
                name = route.request.url.rsplit("/", 1)[-1]
                route.fulfill(path=root / (name or "home.html"))

            page.route("http://workspace.test/**", serve)
            page.route("http://localhost/**", lambda route: route.fulfill(body="Local fixture"))
            page.route("https://localhost/**", lambda route: route.fulfill(body="TLS fixture"))
            for destination, target in [
                ("localhost?mode=fixture", "http://localhost/?mode=fixture"),
                ("localhost#fixture", "http://localhost/#fixture"),
                ("https://localhost#fixture", "https://localhost/#fixture"),
            ]:
                with self.subTest(destination=destination):
                    page.goto("http://workspace.test/")
                    address = page.get_by_label("Website address")
                    address.fill(destination)
                    with page.expect_navigation(wait_until="commit"):
                        address.press("Enter")
                    self.assertEqual(page.url, target)
