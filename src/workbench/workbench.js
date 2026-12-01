"use strict";
const $ = id => document.getElementById(id);
const state = { document: null, auth: { type: "none" }, response: null, pending: null, revision: 0 };
let listRevision = 0;
let draftRevision = 0;
function query(command) {
  let id, rejectQuery;
  const promise = new Promise((resolve, reject) => {
    rejectQuery = reject;
    if (typeof window.cefQuery !== "function") { reject(new Error("Thor tool connection unavailable. Reopen this tool in Thor.")); return; }
    id = window.cefQuery({ request: JSON.stringify(command), onSuccess: text => {
      try { resolve(JSON.parse(text)); } catch { reject(new Error("Invalid tool response")); }
    }, onFailure: (_code, message) => reject(new Error(message)) });
  });
  return { promise, cancel: () => {
    rejectQuery(new Error("Request cancelled."));
    if (id !== undefined) window.cefQueryCancel?.(id);
  } };
}
async function call(command) { return query(command).promise; }
function message(text, error = false) { $("message").textContent = text; $("message").dataset.error = String(error); }
function pairs(text, separator) {
  return text.split(/\r?\n/).filter(line => line.trim()).map((line, index) => {
    const split = line.indexOf(separator);
    if (split < 1) throw new Error(`Line ${index + 1} needs a name${separator}value pair`);
    return { name: line.slice(0, split).trim(), value: line.slice(split + 1).trim() };
  });
}
async function authentication(revision) {
  if ($("auth-type").value === "none") return { type: "none" };
  const token = $("token").value;
  const persistent = $("persist-token").checked;
  if (token) {
    const result = await call({ command: "secret_store", value: token, persistent });
    if (state.revision !== revision) throw new Error("The selected request changed.");
    const auth = { type: "bearer", token: result.reference };
    if ($("auth-type").value === "bearer" && $("token").value === token &&
        $("persist-token").checked === persistent) {
      state.auth = auth;
      $("token").value = "";
      $("auth-status").textContent = persistent ? "Credential reference stored in Keychain." : "Temporary credential available for this session.";
    }
    return auth;
  }
  if (state.auth.type !== "bearer") throw new Error("Enter a bearer token before sending or saving");
  return state.auth;
}
async function requestSpec(revision) {
  const type = $("body-type").value, text = $("body").value;
  let body = { type: "empty" };
  if (type === "json") body = { type, value: JSON.parse(text) };
  if (type === "text") body = { type, text, content_type: "text/plain" };
  if (type === "form") body = { type, entries: pairs(text, "=") };
  if (type === "binary") body = { type, data: text, content_type: "application/octet-stream" };
  return { method: $("method").value, url: $("url").value, headers: pairs($("headers").value, ":"), query: pairs($("params").value, "="), body, auth: await authentication(revision) };
}
function variables() {
  const values = JSON.parse($("variables").value);
  if (!values || Array.isArray(values) || typeof values !== "object" || Object.values(values).some(value => typeof value !== "string")) throw new Error("Run variables must be a JSON object of string values");
  return { overrides: values };
}
function renderResponse(response) {
  state.response = response;
  $("response-summary").textContent = `${response.status} · ${response.total_ms.toFixed(1)} ms · ${response.body_bytes.toLocaleString()} bytes`;
  $("response-header-text").textContent = response.headers.map(header => `${header.name}: ${header.value}`).join("\n");
  $("response-headers").hidden = false;
  let body = response.body.data;
  if (response.body.encoding === "utf8") { try { body = JSON.stringify(JSON.parse(body), null, 2); } catch {} }
  $("response-body").textContent = body;
  $("copy-response").disabled = false;
  message(response.body.encoding === "base64" ? "Binary response shown as lossless base64." : "Request completed.");
}
function clearResponse() {
  state.response = null;
  $("response-summary").textContent = "No request sent";
  $("response-headers").hidden = true;
  $("response-headers").open = false;
  $("response-header-text").textContent = "";
  $("response-body").textContent = "";
  $("check-results").replaceChildren();
  $("copy-response").disabled = true;
  message("Enter a URL and send a request.");
}
function finishRun() {
  state.pending = null;
  $("send").disabled = false;
  $("cancel").disabled = true;
}
function cancelRun() {
  const run = state.pending;
  finishRun();
  run?.operation?.cancel();
}
async function send(event) {
  event.preventDefault();
  if (state.pending) return;
  let checks;
  try {
    checks = ThorCollections.parseResponseChecks($("response-checks").value);
  } catch (error) {
    message(`No request sent. Invalid response checks: ${error.message}`, true);
    return;
  }
  const run = { operation: null };
  state.pending = run;
  const revision = state.revision;
  clearResponse();
  $("send").disabled = true;
  $("response-summary").textContent = "Sending…";
  message("Sending request…");
  try {
    const runVariables = variables();
    const request = await requestSpec(revision);
    if (state.pending !== run) return;
    run.operation = query({ command: "api_send", request, variables: runVariables });
    $("cancel").disabled = false;
    const response = await run.operation.promise;
    if (state.pending !== run) return;
    renderResponse(response);
    renderChecks(response, checks);
  } catch (error) {
    if (state.pending !== run) return;
    message(error.message, true);
    $("response-summary").textContent = "Request failed";
  } finally {
    if (state.pending === run) finishRun();
  }
}
async function projects(selected) {
  const values = await call({ command: "project_list" });
  $("project").replaceChildren(new Option("Select a project", ""));
  for (const project of values) $("project").add(new Option(project.name, project.id));
  if (selected) $("project").value = selected;
  else if (values.length) $("project").value = values[0].id;
  await requests();
}
async function requests() {
  const revision = ++listRevision;
  $("requests").replaceChildren();
  if (!$("project").value) { $("requests").textContent = "Create a project to keep requests."; return; }
  const values = await call({ command: "request_list", project: $("project").value });
  if (revision !== listRevision) return;
  if (!values.length) $("requests").textContent = "Save your first request here.";
  for (const item of values) {
    const button = document.createElement("button");
    button.type = "button"; button.textContent = item.title; button.title = item.title;
    button.setAttribute("aria-current", String(state.document?.id === item.id));
    button.addEventListener("click", () => openRequest(item.id));
    $("requests").append(button);
  }
}
function setOpeningRequest(opening) {
  $("request-form").inert = opening;
  $("request-save-line").inert = opening;
}
async function openRequest(id) {
  resetRequest({ keepVariables: true });
  setOpeningRequest(true);
  message("Opening saved request…");
  const revision = state.revision;
  let item;
  try { item = await call({ command: "request_open", id }); }
  catch (error) {
    if (revision === state.revision) message(error.message, true);
    return;
  } finally {
    if (revision === state.revision) setOpeningRequest(false);
  }
  if (revision !== state.revision) return;
  state.document = item; state.auth = item.request.auth;
  $("method").value = item.request.method; $("url").value = item.request.url; $("request-title").value = item.title;
  $("response-checks").value = JSON.stringify(item.checks ?? {}, null, 2);
  $("headers").value = item.request.headers.map(header => `${header.name}: ${header.value}`).join("\n");
  $("params").value = item.request.query.map(entry => `${entry.name}=${entry.value}`).join("\n");
  const body = item.request.body;
  $("body-type").value = body.type; $("body").disabled = body.type === "empty";
  $("body").value = body.type === "json" ? JSON.stringify(body.value, null, 2) : body.type === "form" ? body.entries.map(entry => `${entry.name}=${entry.value}`).join("\n") : body.text || body.data || "";
  $("auth-type").value = state.auth.type === "bearer" ? "bearer" : "none"; $("token").value = ""; $("token").disabled = $("auth-type").value === "none";
  $("auth-status").textContent = state.auth.type === "bearer" ? "Saved credential reference selected. Enter a token to replace it." : "No saved authentication.";
  $("dirty").textContent = "Saved"; $("save-status").textContent = "";
  message("Saved request opened.");
  await requests().catch(error => { if (revision === state.revision) message(error.message, true); });
}
$("request-form").addEventListener("submit", send);
$("cancel").addEventListener("click", () => {
  cancelRun();
  $("response-summary").textContent = "Request cancelled";
  message("Request cancelled.");
});
$("project").addEventListener("change", () => { resetRequest({ keepVariables: true }); requests().catch(error => message(error.message, true)); });
$("project-form").addEventListener("submit", async event => {
  event.preventDefault();
  try { const project = await call({ command: "project_create", name: $("project-name").value }); $("project-name").value = ""; resetRequest({ keepVariables: true }); await projects(project.id); }
  catch (error) { message(error.message, true); }
});
$("save").addEventListener("click", async () => {
  $("save").disabled = true;
  const revision = state.revision;
  const submittedDraft = draftRevision;
  try {
    if (!$("project").value) throw new Error("Create or select a project first");
    if (!$("request-title").value.trim()) throw new Error("Name this request before saving");
    let checks;
    try { checks = JSON.parse($("response-checks").value); }
    catch { throw new Error("Enter valid JSON in Response checks before saving."); }
    if (!checks || typeof checks !== "object" || Array.isArray(checks)) throw new Error("Response checks must be a JSON object.");
    const command = { command: "request_save", project: $("project").value, title: $("request-title").value, checks, request: await requestSpec(revision) };
    if (revision !== state.revision) return;
    if (state.document) { command.id = state.document.id; command.revision = state.document.revision; }
    const result = await call(command);
    if (revision !== state.revision) return;
    state.document = result;
    const draftIsCurrent = submittedDraft === draftRevision;
    $("dirty").textContent = draftIsCurrent ? "Saved" : "Unsaved changes";
    $("save-status").textContent = draftIsCurrent ? "Saved to project" : "Earlier changes saved to project";
    await requests();
  } catch (error) { if (revision === state.revision) message(error.message, true); }
  finally { $("save").disabled = false; }
});
function resetRequest({ keepVariables = false } = {}) {
  state.revision += 1;
  setOpeningRequest(false);
  cancelRun();
  clearResponse();
  const runVariables = keepVariables ? $("variables").value : "{}";
  state.document = null; state.auth = { type: "none" }; $("request-form").reset(); $("method").value = "GET"; $("variables").value = runVariables;
  $("token").disabled = true; $("body").disabled = true; $("request-title").value = ""; $("dirty").textContent = "Unsaved"; $("save-status").textContent = "";
  $("auth-status").textContent = "Temporary tokens remain in memory for this session.";
  for (const button of $("requests").querySelectorAll("[aria-current]")) button.setAttribute("aria-current", "false");
}
$("new-request").addEventListener("click", () => {
  resetRequest();
  $("url").focus();
});
$("body-type").addEventListener("change", () => { $("body").disabled = $("body-type").value === "empty"; });
$("auth-type").addEventListener("change", () => { state.auth = { type: "none" }; $("token").disabled = $("auth-type").value === "none"; $("token").value = ""; });
function markDraftChanged() {
  draftRevision += 1;
  $("dirty").textContent = "Unsaved changes";
  $("save-status").textContent = "";
}
$("request-form").addEventListener("input", markDraftChanged);
$("request-title").addEventListener("input", markDraftChanged);
const editorTabs = Array.from(document.querySelectorAll("[data-panel]"));
function selectEditorTab(tab) {
  for (const item of editorTabs) {
    const active = item === tab;
    item.setAttribute("aria-selected", String(active));
    item.tabIndex = active ? 0 : -1;
    $("panel-" + item.dataset.panel).hidden = !active;
  }
}
for (const [index, tab] of editorTabs.entries()) {
  tab.addEventListener("click", () => selectEditorTab(tab));
  tab.addEventListener("keydown", event => {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const count = editorTabs.length;
    let next;
    switch (event.key) {
      case "ArrowLeft": next = (index + count - 1) % count; break;
      case "ArrowRight": next = (index + 1) % count; break;
      case "Home": next = 0; break;
      case "End": next = count - 1; break;
      default: return;
    }
    event.preventDefault();
    selectEditorTab(editorTabs[next]);
    editorTabs[next].focus();
  });
}
$("copy-response").addEventListener("click", async () => {
  const response = state.response;
  if (!response) return;
  try {
    await navigator.clipboard.writeText(response.body.data);
    if (state.response === response) message("Response body copied.");
  } catch {
    if (state.response === response) message("Copy unavailable. Select the response body and copy it.", true);
  }
});
document.addEventListener("keydown", event => {
  if ((event.metaKey || event.ctrlKey) && event.key === "Enter") {
    event.preventDefault();
    if (!$("request-form").inert) $("request-form").requestSubmit();
  }
});
const compactProjects = matchMedia("(max-width: 600px)");
function setProjectDisclosure() {
  const disclosure = $("api-projects");
  if (compactProjects.matches && disclosure.contains(document.activeElement)) return;
  disclosure.open = !compactProjects.matches;
}
compactProjects.addEventListener("change", setProjectDisclosure);
setProjectDisclosure();
projects().catch(error => message(error.message, true));


$("collection-file").addEventListener("change", async event => {
  const input = event.target;
  const file = input.files?.[0];
  input.value = "";
  if (!file) return;
  input.disabled = true;
  try {
    const project = $("project").value;
    if (!project) throw new Error("Select or create a project before importing.");
    const projectName = $("project").selectedOptions[0].textContent;
    if (file.size > 2 * 1024 * 1024) throw new Error("Collection files must be at most 2 MiB.");
    const imported = ThorCollections.parseRequestCollection(JSON.parse(await file.text()));
    if (!imported.requests.length) throw new Error("This collection contains no supported HTTP requests.");
    const result = await call({ command: "request_import", project, requests: imported.requests });
    const destination = $("project").value === project ? "" : ` into ${projectName}`;
    const status = `Imported ${result.imported} requests from ${imported.name}${destination}. No requests were sent.`;
    if ($("project").value === project) {
      try { await requests(); }
      catch { message(`${status} Could not refresh the saved requests list.`, true); return; }
    }
    message(status);
  } catch(error){ message(`No requests imported. ${error.message}`, true); }
  finally { input.disabled = false; }
});
$("export-collection").addEventListener("click", () => exportRequests("collection"));
$("export-thor-collection").addEventListener("click", () => exportRequests("thor_collection"));

async function exportRequests(kind) {
  const buttons = [$("export-collection"), $("export-thor-collection")];
  for (const button of buttons) button.disabled = true;
  try {
    const project = $("project").value;
    if (!project) throw new Error("Select a project to export.");
    const name = $("project").selectedOptions[0]?.textContent;
    const docs = await call({ command: "request_list", project });
    const requests = [];
    for (const doc of docs) {
      requests.push(await call({ command: "request_open", id: doc.id }));
    }
    const collection = kind === "thor_collection"
      ? ThorCollections.exportThorCollection(name, requests)
      : ThorCollections.exportCollection(name, requests);
    if (kind === "thor_collection" &&
        new TextEncoder().encode(JSON.stringify(collection, null, 2) + "\n").length > 2 * 1024 * 1024) {
      throw new Error("Thor collections must be at most 2 MiB to re-import.");
    }
    await saveExport(kind, collection);
  } catch (error) { message(error.message, true); }
  finally { for (const button of buttons) button.disabled = false; }
}

$("environment-file").addEventListener("change",async event=>{
 const file=event.target.files?.[0];event.target.value="";if(!file)return;
 try{if(file.size>1024*1024)throw new Error("Environment files must be at most 1 MiB.");const environment=ThorCollections.parseEnvironment(JSON.parse(await file.text()));$("variables").value=JSON.stringify(environment.values,null,2);message(`Loaded ${Object.keys(environment.values).length} local variables from ${environment.name}. Values stay in this workbench session.`);}
 catch(error){message(error.message,true);}
});
$("export-environment").addEventListener("click", async () => {
  const button = $("export-environment");
  button.disabled = true;
  try {
    await saveExport("environment", ThorCollections.exportEnvironment("Thor local environment", variables().overrides));
  } catch (error) { message(error.message, true); }
  finally { button.disabled = false; }
});

async function saveExport(kind, document) {
  message("Choose a location for the API export.");
  const result = await call({command: "api_export", kind, document});
  message(result.saved ? `Saved to ${result.path}` : "Export cancelled.");
}

function renderChecks(response, source){
 const list=$("check-results");list.replaceChildren();
 try{const checks=ThorCollections.evaluateResponseChecks(response,source);for(const check of checks){const item=document.createElement("li");item.textContent=`${check.passed?"PASS":"FAIL"} · ${check.name}`;list.append(item);}if(checks.length)message(`${checks.filter(x=>x.passed).length}/${checks.length} response checks passed.`);else { const item=document.createElement("li");item.textContent="No response checks evaluated.";list.append(item); }}
 catch(error){message(error.message,true);}
}
