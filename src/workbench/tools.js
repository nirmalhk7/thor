"use strict";
const $ = id => document.getElementById(id);
const choices = new Map();
const drafts = new Map();
let visibleChoices = [], catalogTabStop = null;
const noMatches = document.createElement("p");
noMatches.textContent = "No features match. Try another name or domain.";
let selected = null, selectionRevision = 0, busy = false;
const waiting = "Another feature is running. Wait to run this one.";

function query(command) {
  return new Promise((resolve, reject) => {
    if (typeof window.cefQuery !== "function") { reject(new Error("Open Developer Control Center in Thor to connect to its engine.")); return; }
    window.cefQuery({request: JSON.stringify(command), onSuccess: value => { try { resolve(JSON.parse(value)); } catch { reject(new Error("Invalid engine response.")); } }, onFailure: (_code, error) => reject(new Error(error))});
  });
}

function syncSelection() {
  for (const [slug, { button }] of choices) {
    button.setAttribute("aria-pressed", String(selected?.slug === slug));
  }
  const run = $("feature-run");
  // Native disabled drops focus. The submit handler guards activation while busy.
  run.disabled = !selected?.enabled;
  if (busy && !run.disabled) run.setAttribute("aria-disabled", "true");
  else run.removeAttribute("aria-disabled");
}

function status(message, error = false) {
  $("feature-status").textContent = message;
  $("feature-status").dataset.error = String(error);
}

function readyStatus() {
  if (!selected) return "Choose a feature";
  if (!selected.enabled) return "Feature disabled";
  return busy ? waiting : "Ready";
}

function populateList(features) {
  const fragment = document.createDocumentFragment();
  for (const feature of features) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "feature-choice";
    button.tabIndex = -1;
    const title = document.createElement("span");
    title.textContent = feature.name;
    const detail = document.createElement("small");
    detail.textContent = `${feature.category} · ${feature.enabled ? feature.status : "Disabled"}`;
    button.append(title, detail);
    button.addEventListener("focus", () => setCatalogTabStop(button));
    button.addEventListener("click", () => {
      setCatalogTabStop(button);
      selectFeature(feature);
      const fragment = `#${feature.slug}`;
      if (window.location.hash !== fragment) window.location.replace(fragment);
    });
    const searchText = `${feature.name} ${feature.slug} ${feature.category}`.toLowerCase();
    choices.set(feature.slug, { feature, button, searchText });
    fragment.append(button);
  }
  fragment.append(noMatches);
  $("features").replaceChildren(fragment);
  renderList();
  syncSelection();
}

function setCatalogTabStop(button = null) {
  if (catalogTabStop === button) return;
  if (catalogTabStop) catalogTabStop.tabIndex = -1;
  if (button) button.tabIndex = 0;
  catalogTabStop = button;
}

function renderList() {
  const search = $("feature-search");
  const terms = search.value.toLowerCase().trim().split(/\s+/);
  const focused = document.activeElement;
  const hadCatalogFocus = visibleChoices.includes(focused);
  visibleChoices = [];
  for (const { button, searchText } of choices.values()) {
    const visible = terms.every(term => searchText.includes(term));
    if (button.hidden === visible) button.hidden = !visible;
    if (visible) visibleChoices.push(button);
  }
  const activeChoice = choices.get(selected?.slug)?.button;
  if (visibleChoices.includes(focused)) setCatalogTabStop(focused);
  else {
    setCatalogTabStop(visibleChoices.includes(activeChoice) ? activeChoice : visibleChoices[0]);
    if (hadCatalogFocus) search.focus();
  }
  const matches = visibleChoices.length;
  noMatches.hidden = matches !== 0;
  const count = $("feature-count");
  const label = `${matches} of ${choices.size} registered features`;
  if (count.textContent !== label) count.textContent = label;
}

$("features").addEventListener("keydown", event => {
  if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  const index = visibleChoices.indexOf(event.target);
  if (index === -1) return;
  const last = visibleChoices.length - 1;
  let next;
  switch (event.key) {
    case "ArrowUp": next = Math.max(index - 1, 0); break;
    case "ArrowDown": next = Math.min(index + 1, last); break;
    case "Home": next = 0; break;
    case "End": next = last; break;
    default: return;
  }
  event.preventDefault();
  visibleChoices[next].focus();
});

function updateExampleButton() {
  const input = $("feature-payload").value.trim();
  $("feature-load-example").textContent = !input || input === "{}"
    ? "Load local example" : "Replace input with local example";
}

function renderInputContract(contract) {
  $("feature-input-contract").hidden = !contract;
  const fields = $("feature-input-fields");
  fields.replaceChildren();
  if (!contract) return;
  const note = $("feature-input-note");
  note.hidden = !contract.note;
  note.textContent = contract.note ?? "";
  for (const field of contract.fields) {
    const term = document.createElement("dt");
    const name = document.createElement("code");
    name.textContent = field.name;
    term.append(name, ` · ${field.type} · ${field.requirement}`);
    const description = document.createElement("dd");
    description.textContent = field.description;
    fields.append(term, description);
  }
  const example = $("feature-input-example");
  example.hidden = !contract.example;
  example.open = false;
  $("feature-example-json").textContent = contract.example ? JSON.stringify(contract.example, null, 2) : "";
  updateExampleButton();
}

function selectFeature(feature) {
  if (selected?.slug === feature?.slug) return;
  if (selected) drafts.set(selected.slug, {
    payload: $("feature-payload").value,
    result: $("feature-result").textContent,
  });
  selected = feature;
  selectionRevision += 1;
  $("feature-title").textContent = feature?.name ?? "Developer Control Center";
  $("feature-description").textContent = feature ? `${feature.category} · ${feature.slug}` : "Choose a registered feature to inspect captured evidence with Thor’s Rust engine.";
  const draft = drafts.get(feature?.slug);
  $("feature-payload").value = draft?.payload ?? "{}";
  $("feature-result").textContent = draft?.result ?? "";
  renderInputContract(feature?.input);
  status(draft?.result && !busy ? "Complete" : readyStatus());
  // Keep the focused choice in the DOM instead of rebuilding the sidebar.
  syncSelection();
}

$("feature-search").addEventListener("input", renderList);
function inputChanged() {
  selectionRevision += 1;
  $("feature-result").textContent = "";
  status(readyStatus());
  updateExampleButton();
}
$("feature-payload").addEventListener("input", inputChanged);
$("feature-load-example").addEventListener("click", () => {
  const example = selected?.input?.example;
  if (!example) return;
  $("feature-payload").value = JSON.stringify(example, null, 2);
  inputChanged();
  $("feature-payload").focus();
});
$("feature-run").addEventListener("click", event => {
  if (busy) event.preventDefault();
});
$("feature-form").addEventListener("submit", async event => {
  event.preventDefault();
  if (!selected?.enabled || busy) return;
  const { slug } = selected;
  const revision = selectionRevision;
  busy = true; syncSelection(); status("Running…");
  try {
    let payload;
    try { payload = JSON.parse($("feature-payload").value); }
    catch { throw new Error("Enter valid JSON. Property names and text values must use double quotes."); }
    if (!payload || typeof payload !== "object" || Array.isArray(payload)) throw new Error("Input must be a JSON object.");
    const response = await query({command:"feature_invoke", slug, payload});
    if (revision !== selectionRevision) return;
    $("feature-result").textContent = JSON.stringify(response, null, 2);
    status("Complete");
  } catch (error) {
    if (revision !== selectionRevision) return;
    status(error.message, true); $("feature-result").textContent = "";
  } finally {
    busy = false;
    syncSelection();
    if (revision !== selectionRevision && $("feature-status").textContent === waiting) {
      status($("feature-result").textContent ? "Complete" : readyStatus());
    }
  }
});

function selectMenuFeature() {
  const slug = window.location.hash.slice(1);
  if (!slug) {
    selectFeature(null);
    return;
  }
  const choice = choices.get(slug);
  if (choice) {
    selectFeature(choice.feature);
    if (visibleChoices.includes(choice.button)) {
      if (!visibleChoices.includes(document.activeElement)) setCatalogTabStop(choice.button);
      choice.button.scrollIntoView({block:"nearest"});
    }
  } else {
    selectFeature(null);
    status("Feature unavailable. Choose a registered feature.", true);
  }
}

window.addEventListener("hashchange", selectMenuFeature);
query({command:"feature_list"}).then(result => { if (!Array.isArray(result)) throw new Error("Invalid feature registry."); populateList(result); selectMenuFeature(); }).catch(error => { $("feature-count").textContent = error.message; $("feature-count").dataset.error = "true"; });
