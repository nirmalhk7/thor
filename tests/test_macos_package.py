"""Exercise installer orchestration offline with a staged app fixture."""

import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
LICENSES = Path("src/workbench/utilities-vendor-LICENSES.txt")
APP = Path("dist/cef/Thor.app")
NOTICES = APP / "Contents/Resources/THIRD-PARTY-NOTICES.txt"

# Record what each Apple tool actually sees without invoking a macOS build.
APPLE_TOOL = """#!/usr/bin/env bash
set -eu
case "${0##*/}" in
  codesign)
    [[ "${!#}" == "$THOR_FIXTURE_APP" ]] || exit 0
    printf '%s\\n' "codesign $1" >> apple-tools.log
    ;;
  ditto)
    if [[ "$1" == "-c" ]]; then
      printf '%s\\n' zip >> apple-tools.log
      [[ "$5" == "$THOR_FIXTURE_APP" ]]
      cp "$THOR_FIXTURE_NOTICES" "${!#}"
    else
      [[ "$1" == "$THOR_FIXTURE_APP" ]]
      cp -R "$1" "$2"
    fi
    ;;
  hdiutil)
    printf '%s\\n' dmg >> apple-tools.log
    [[ "$4" == "-srcfolder" ]]
    cp "$5/Thor.app/${THOR_FIXTURE_NOTICES#"$THOR_FIXTURE_APP/"}" "${!#}"
    ;;
esac
cmp -s "$THOR_FIXTURE_SOURCE" "$THOR_FIXTURE_NOTICES"
"""


class MacosPackageTests(unittest.TestCase):
    def setUp(self):
        workspace = tempfile.TemporaryDirectory()
        self.addCleanup(workspace.cleanup)
        self.root = Path(workspace.name)
        self.source = self.root / LICENSES
        self.source.parent.mkdir(parents=True)
        shutil.copyfile(ROOT / LICENSES, self.source)
        shutil.copyfile(ROOT / "Cargo.toml", self.root / "Cargo.toml")
        scripts = self.root / "scripts"
        scripts.mkdir()
        self.packager = scripts / "package_macos.sh"
        shutil.copyfile(ROOT / "scripts/package_macos.sh", self.packager)
        self.executable("target/release/thor-package", "#!/usr/bin/env bash\nexit 0\n")
        for name in ("cargo", "python3"):
            self.executable(f"bin/{name}", "#!/usr/bin/env bash\nexit 0\n")
        for name in ("codesign", "ditto", "hdiutil"):
            self.executable(f"bin/{name}", APPLE_TOOL)
        frameworks = APP / "Contents/Frameworks"
        (self.root / frameworks / "Chromium Embedded Framework.framework").mkdir(parents=True)
        self.executable(APP / "Contents/MacOS/Thor")
        for name in ("Helper", "Helper (GPU)", "Helper (Renderer)", "Helper (Plugin)", "Helper (Alerts)"):
            binary = f"Thor {name}"
            self.executable(frameworks / f"{binary}.app/Contents/MacOS" / binary)
        self.notices = self.root / NOTICES
        self.notices.parent.mkdir(parents=True)

    def executable(self, relative_path, content=""):
        path = self.root / relative_path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content)
        path.chmod(0o755)

    def package(self):
        env = os.environ | {
            "PATH": f"{self.root / 'bin'}{os.pathsep}{os.environ['PATH']}",
            "CARGO_TARGET_DIR": "target",
            "THOR_UPDATE_PUBLIC_KEY": "test-fixture",
            "SPARKLE_DIR": "test-fixture",
            "THOR_FIXTURE_APP": str(APP),
            "THOR_FIXTURE_NOTICES": str(NOTICES),
            "THOR_FIXTURE_SOURCE": str(LICENSES),
        }
        return subprocess.run(["bash", self.packager], env=env, text=True, capture_output=True, check=False)

    def test_notices_are_present_when_signing_and_building_both_installers(self):
        expected = self.source.read_bytes()
        self.notices.write_bytes(expected)
        result = self.package()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.root / "apple-tools.log").read_text().splitlines(),
                         ["codesign --force", "codesign --verify", "zip", "dmg"])
        for suffix in ("zip", "dmg"):
            artifact, = (self.root / "dist").glob(f"Thor-v*-macos.{suffix}")
            self.assertEqual(artifact.read_bytes(), expected)

    def test_missing_or_stale_notices_fail_before_signing(self):
        for content in (None, b"stale notice"):
            with self.subTest(content=content):
                if content is not None:
                    self.notices.write_bytes(content)
                result = self.package()
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("notices missing or stale", result.stderr)
                self.assertFalse((self.root / "apple-tools.log").exists())
