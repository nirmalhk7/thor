"""Stage the pinned native API fixture and extend the existing smoke driver in RUNNER_TEMP."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

WORKFLOW = ".github/workflows/packaged-browser-smoke.yml"
ORIGINAL_WORKFLOW_BLOB = "525b3826a74cfb46da4d711a15a4e40985ade6c9"
EVIDENCE = (".github/thor-api-evidence/prepare.py", ".github/thor-api-evidence/large-api.swift")
CANDIDATE_TREE = "a74302757ae761d3e3c8a8f926ea728d2ff0887e"

def git(*args, env=None):
    return subprocess.check_output(["git", *args], env=env, text=True).strip()

def verify_tree():
    if git("status", "--porcelain", "--untracked-files=no"):
        raise RuntimeError("Expected a clean checkout of the candidate and evidence overlay")
    with TemporaryDirectory() as directory:
        env = dict(os.environ, GIT_INDEX_FILE=str(Path(directory) / "index"))
        git("read-tree", "HEAD", env=env)
        git("update-index", "--force-remove", "--", *EVIDENCE, env=env)
        git("update-index", "--info-only", "--cacheinfo",
            f"100644,{ORIGINAL_WORKFLOW_BLOB},{WORKFLOW}", env=env)
        tree = git("write-tree", "--missing-ok", env=env)
    if tree != CANDIDATE_TREE:
        raise RuntimeError(f"Expected candidate tree {CANDIDATE_TREE}, got {tree}")

def fixture():
    payload = {"ok": True, "items": [
        {"id": idx, "sku": f"INV-{idx:05}", "name": f"Fixture product {idx:05}",
         "warehouse": ["east", "west", "central"][idx % 3], "in_stock": idx % 5 != 0,
         "price_cents": 999 + idx * 7, "tags": ["fixture", "retail", "inventory"],
         "details": {"size": "medium", "state": "listed"}}
        for idx in range(3000)
    ]}
    return json.dumps(payload, separators=(",", ":")).encode(), json.dumps(payload, indent=2).encode()

def main():
    verify_tree()
    temp = Path(os.environ["RUNNER_TEMP"])
    compact, pretty = fixture()
    pairs = {
        "raw": (compact, 604224, "d7d4f4227b1d7265ef96a4578fc35e49c5fa2a25c99388d5b8a7c95f215f3289"),
        "formatted": (pretty, 1009236, "5233efa0ebc92e7bd1de4bd65e833f5f6a216ff9b96610d11a0324af8b1ad2b8"),
    }
    for kind, (data, size, sha) in pairs.items():
        if (len(data), hashlib.sha256(data).hexdigest()) != (size, sha):
            raise RuntimeError(f"{kind} fixture differs from the pinned portable run")
    fixtures = temp / "thor-smoke-fixtures"
    fixtures.mkdir(parents=True, exist_ok=True)
    (fixtures / "inventory.json").write_bytes(compact)
    (temp / "inventory-formatted.json").write_bytes(pretty)
    report = temp / "thor-smoke-report"
    report.mkdir(parents=True, exist_ok=True)
    (report / "large-api-fixture.json").write_text(json.dumps({
        "checkout_commit": git("rev-parse", "HEAD"),
        "product_tree": CANDIDATE_TREE,
        "fixtures": {k: {"bytes": n, "sha256": h} for k, (_, n, h) in pairs.items()},
    }, indent=2) + "\n")
    driver = Path(".github/thor-smoke/drive.swift").read_text()
    # Scope the native AX lookup to the exact Toolbox result and keep Return activation.
    old_open = '    try toolbox("developer control center", "Developer Control Center")'
    if driver.count(old_open) != 1:
        raise RuntimeError("Control Center smoke entry changed")
    open_by_accessibility = """    try key(53)
    try key(40, [.maskCommand, .maskShift])
    let toolboxSearch = try waitForControl("Search toolbox")
    try paste("developer control center")
    let query: String? = attribute(toolboxSearch, "AXValue")
    guard query == "developer control center" else {
        throw SmokeError("Toolbox search did not accept the Control Center query")
    }
    _ = try waitForControl("Developer Control Center — 144 engineer features", role: "AXButton")
    try key(36)"""
    driver = driver.replace(old_open, open_by_accessibility, 1)
    before_quit = "\ntry? key(12, .maskCommand)\nexit(failures == 0 ? 0 : 1)\n"
    if driver.count(before_quit) != 1 or not driver.endswith(before_quit):
        raise RuntimeError("Packaged smoke driver quit sequence changed")
    extra = Path(__file__).with_name("large-api.swift").read_text()
    (temp / "thor-api-evidence.swift").write_text(
        "import CryptoKit\n" + driver.removesuffix(before_quit) + "\n" + extra + before_quit
    )

if __name__ == "__main__":
    main()
