"use strict";

const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const path = require("node:path");
const { setImmediate } = require("node:timers/promises");
const { test } = require("node:test");
const { runInNewContext } = require("node:vm");

const workbench = path.join(__dirname, "../src/workbench");
const html = readFileSync(path.join(workbench, "tools.html"), "utf8");
const script = html.match(/<script defer src="\/([^"]+)"/)[1];
const source = readFileSync(path.join(workbench, script), "utf8");

async function openControlCenter() {
  const document = {
    createElement: () => new Element(),
    createDocumentFragment: () => new Element(),
    getElementById: id => elements.get(id),
  };
  class Element extends EventTarget {
    attributes = new Map();
    children = [];
    dataset = {};
    textContent = "";
    value = "";
    #disabled = false;

    get disabled() { return this.#disabled; }
    set disabled(value) {
      this.#disabled = value;
      // Model the native focus loss that motivated the regression.
      if (value && document.activeElement === this) document.activeElement = document.body;
    }

    append(...children) { this.children.push(...children); }
    replaceChildren(...children) { this.children = children; }
    setAttribute(name, value) { this.attributes.set(name, value); }
    removeAttribute(name) { this.attributes.delete(name); }

    focus() {
      if (!this.disabled) document.activeElement = this;
    }

    activate() {
      if (this.disabled) return;
      if (this.dispatchEvent(new Event("click", { cancelable: true })) && this === run) {
        submit();
      }
    }
  }

  const elements = new Map();
  for (const tag of html.matchAll(/<[^>]*\bid="([^"]+)"[^>]*>/g)) {
    const element = new Element();
    element.disabled = /\sdisabled(?=\s|>)/.test(tag[0]);
    elements.set(tag[1], element);
  }
  document.body = document.activeElement = new Element();
  const get = document.getElementById;
  const run = get("feature-run");
  const payload = get("feature-payload");
  const submit = () => get("feature-form").dispatchEvent(new Event("submit", { cancelable: true }));

  const fixtures = [
    { name: "Third-Party Attribution", slug: "third-party-attribution" },
    { name: "Local / Cloud Parity", slug: "local-cloud-parity" },
    { name: "Unavailable fixture", slug: "unavailable" },
  ].map(feature => ({
    ...feature,
    category: "Fixture",
    enabled: feature.slug !== "unavailable",
    status: "Ready",
    input: { fields: [], example: { synthetic: feature.slug } },
  }));
  const calls = [];
  const window = Object.assign(new EventTarget(), {
    location: { hash: "", replace(fragment) { this.hash = fragment; } },
    cefQuery({ request, onSuccess, onFailure }) {
      const command = JSON.parse(request);
      if (command.command === "feature_list") {
        onSuccess(JSON.stringify(fixtures));
        return;
      }
      calls.push({ command, onSuccess, onFailure });
    },
  });

  runInNewContext(source, { document, window }, { filename: script });
  await setImmediate();

  return {
    document, run, payload, submit, calls,
    status: get("feature-status"), result: get("feature-result"),
    select(index) { get("features").children[0].children[index].activate(); },
    loadExample() { get("feature-load-example").activate(); },
  };
}

for (const [index, slug, succeeds] of [
  [0, "third-party-attribution", true],
  [1, "local-cloud-parity", false],
]) {
  test("Run retains focus while pending and after " + (succeeds ? "success" : "failure"), async () => {
    const { document, run, payload, submit, status, result, select, loadExample, calls } =
      await openControlCenter();

    assert.equal(run.disabled, true);
    select(2);
    assert.equal(run.disabled, true);
    run.activate();
    assert.equal(calls.length, 0);

    select(index);
    loadExample();
    assert.equal(document.activeElement, payload);
    run.focus();
    run.activate();
    assert.equal(status.textContent, "Running…");
    assert.equal(document.activeElement, run);
    assert.equal(run.disabled, false);
    assert.equal(run.attributes.get("aria-disabled"), "true");
    assert.equal(run.dispatchEvent(new Event("click", { cancelable: true })), false);
    assert.equal(submit(), false);
    assert.deepEqual(calls.map(call => call.command), [
      { command: "feature_invoke", slug, payload: { synthetic: slug } },
    ]);

    if (succeeds) calls[0].onSuccess('{"synthetic":true}');
    else calls[0].onFailure(-1, "Fixture failed");
    await setImmediate();

    assert.equal(status.textContent, succeeds ? "Complete" : "Fixture failed");
    assert.equal(status.dataset.error, String(!succeeds));
    assert.equal(result.textContent, succeeds ? '{\n  "synthetic": true\n}' : "");
    assert.equal(document.activeElement, run);
    assert.equal(run.disabled, false);
    assert.equal(run.attributes.has("aria-disabled"), false);
    run.activate();
    assert.equal(calls.length, 2);
  });
}

test("A pending run leaves the user's new focus alone", async () => {
  const { document, run, payload, status, select, calls } = await openControlCenter();
  select(0);
  run.focus();
  run.activate();
  payload.focus();
  calls[0].onSuccess("{}");
  await setImmediate();

  assert.equal(status.textContent, "Complete");
  assert.equal(document.activeElement, payload);
  assert.equal(run.attributes.has("aria-disabled"), false);
});
