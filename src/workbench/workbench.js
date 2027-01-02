"use strict";
const $ = id => document.getElementById(id);
const state = {
  document: null, auth: { type: "none" }, response: null, pending: null, revision: 0,
  // Textareas normalize line endings and cannot represent every imported pair.
  loadedQuery: null, loadedBody: null,
};
let listRevision = 0;
let draftRevision = 0;
let messageRevision = 0;
let latestOpen = null;
const projectNotices = new Map();
function query(command) {
  let id, rejectQuery;
  const promise = new Promise((resolve, reject) => {
    rejectQuery = reject;
    if (typeof window.cefQuery !== "function") { reject(new Error("Thor tool connection unavailable. Reopen this tool in Thor.")); return; }
    id = window.cefQuery({ request: JSON.stringify(command), onSuccess: text => {
      const parse = command.command === "request_open" ? ThorCollections.parseRequestJson : JSON.parse;
      try { resolve(parse(text)); }
      catch (error) { reject(error instanceof SyntaxError ? new Error("Invalid tool response") : error); }
    }, onFailure: (_code, message) => reject(new Error(message)) });
  });
  return { promise, cancel: () => {
    rejectQuery(new Error("Request cancelled."));
    if (id !== undefined) window.cefQueryCancel?.(id);
  } };
}
async function call(command) { return query(command).promise; }
function message(text, error = false) { messageRevision++; $("message").textContent = text; $("message").dataset.error = String(error); }
function projectName(id) {
  return Array.from($("project").options).find(option => option.value === id)?.textContent ?? "selected project";
}
function renderProjectNotice() {
  const notice = projectNotices.get($("project").value);
  $("project-notice").hidden = !notice;
  $("project-notice").textContent = notice?.text ?? "";
  $("project-notice").dataset.error = String(notice?.error ?? false);
}
function projectNotice(project, text, error = false) {
  if (!project) return;
  projectNotices.set(project, { text, error });
  renderProjectNotice();
}
function clearProjectNotice(project) {
  projectNotices.delete(project);
  renderProjectNotice();
}
function pairs(text, separator) {
  return text.split(/\r?\n/).filter(line => line.trim()).map((line, index) => {
    const split = line.indexOf(separator);
    if (split < 1) throw new Error(`Line ${index + 1} needs a name${separator}value pair`);
    return { name: line.slice(0, split).trim(), value: line.slice(split + 1).trim() };
  });
}
async function authentication(revision) {
  if ($("auth-type").value === "none") return { type: "none" };
  if ($("token").value) {
    const result = await call({ command: "secret_store", value: $("token").value, persistent: $("persist-token").checked });
    if (state.revision !== revision) throw new Error("The selected request changed.");
    state.auth = { type: "bearer", token: result.reference };
    $("token").value = "";
    $("auth-status").textContent = $("persist-token").checked ? "Credential reference stored in Keychain." : "Temporary credential available for this session.";
  }
  if (state.auth.type !== "bearer") throw new Error("Enter a bearer token before sending or saving");
  return state.auth;
}
const bodyFromText = new Map([
  ["json", text => ({ type: "json", value: ThorCollections.parseRequestJson(text) })],
  ["text", text => ({ type: "text", text, content_type: "text/plain" })],
  ["form", text => ({ type: "form", entries: pairs(text, "=") })],
  ["binary", text => ({ type: "binary", data: text, content_type: "application/octet-stream" })],
]);
function requestBody() {
  const type = $("body-type").value;
  if (state.loadedBody?.type === type) return state.loadedBody;
  return bodyFromText.get(type)?.($("body").value) ?? { type: "empty" };
}
async function requestSpec(revision) {
  return {
    method: $("method").value,
    url: $("url").value,
    headers: pairs($("headers").value, ":"),
    query: state.loadedQuery ?? pairs($("params").value, "="),
    body: requestBody(),
    auth: await authentication(revision),
  };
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
  clearResponse();
  let checks;
  try { checks = ThorCollections.parseResponseChecks($("response-checks").value); }
  catch (error) { message(`${error.message} No request was sent.`, true); return; }
  const run = { operation: null };
  state.pending = run;
  const revision = state.revision;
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
  $("requests").replaceChildren();
  $("project").replaceChildren(new Option("Select a project", ""));
  for (const project of values) $("project").add(new Option(project.name, project.id));
  if (selected) $("project").value = selected;
  else if (values.length) $("project").value = values[0].id;
  renderProjectNotice();
  await requests();
}
async function requests() {
  const revision = ++listRevision;
  const project = $("project").value;
  if (!project) { $("requests").textContent = "Create a project to keep requests."; return; }
  const values = await call({ command: "request_list", project }).catch(error => {
    if (revision === listRevision) throw error;
  });
  if (revision !== listRevision) return;
  const buttons = document.createDocumentFragment();
  values.forEach(item => {
    const button = document.createElement("button");
    button.type = "button"; button.textContent = item.title; button.title = item.title;
    button.dataset.requestId = item.id;
    button.setAttribute("aria-current", String(state.document?.id === item.id));
    button.addEventListener("click", () => openRequest(item.id));
    buttons.append(button);
  });
  $("requests").replaceChildren(values.length ? buttons : "Save your first request here.");
}
function updateCurrentRequest() {
  for (const button of $("requests").querySelectorAll("[data-request-id]")) {
    button.setAttribute("aria-current", String(button.dataset.requestId === state.document?.id));
  }
}
function setOpeningRequest(opening) {
  $("request-form").inert = opening;
  $("request-save-line").inert = opening;
}
async function openRequest(id) {
  const project = $("project").value;
  const projectLabel = projectName(project);
  clearProjectNotice(project);
  const opening = Symbol();
  latestOpen = opening;
  setOpeningRequest(true);
  message("Opening saved request…");
  let item;
  try { item = await call({ command: "request_open", id }); }
  catch (error) {
    if (latestOpen === opening) {
      latestOpen = null;
      setOpeningRequest(false);
      message(error.message, true);
    }
    return;
  }
  if (latestOpen !== opening) return;
  resetRequest({ keepVariables: true });
  latestOpen = opening;
  state.document = item; state.auth = item.request.auth;
  updateCurrentRequest();
  $("method").value = item.request.method; $("url").value = item.request.url; $("request-title").value = item.title;
  $("response-checks").value = JSON.stringify(item.checks ?? {}, null, 2);
  $("headers").value = item.request.headers.map(header => `${header.name}: ${header.value}`).join("\n");
  state.loadedQuery = item.request.query;
  $("params").value = state.loadedQuery.map(entry => `${entry.name}=${entry.value}`).join("\n");
  const body = item.request.body;
  state.loadedBody = body;
  $("body-type").value = body.type; $("body").disabled = body.type === "empty";
  $("body").value = body.type === "json" ? JSON.stringify(body.value, null, 2) : body.type === "form" ? body.entries.map(entry => `${entry.name}=${entry.value}`).join("\n") : body.text || body.data || "";
  $("auth-type").value = state.auth.type === "bearer" ? "bearer" : "none"; $("token").value = ""; $("token").disabled = $("auth-type").value === "none";
  $("auth-status").textContent = state.auth.type === "bearer" ? "Saved credential reference selected. Enter a token to replace it." : "No saved authentication.";
  $("dirty").textContent = "Saved"; $("save-status").textContent = "";
  message("Saved request opened.");
  projectNotice(project, `Opened “${item.title}” from project “${projectLabel}”.`);
  await requests().catch(error => {
    projectNotice(project, `Opened “${item.title}” from project “${projectLabel}”, but the saved requests list could not be refreshed. ${error.message}`, true);
  });
}
$("request-form").addEventListener("submit", send);
$("cancel").addEventListener("click", () => {
  cancelRun();
  $("response-summary").textContent = "Request cancelled";
  message("Request cancelled.");
});
$("project").addEventListener("change", () => {
  $("requests").replaceChildren();
  renderProjectNotice();
  resetRequest({ keepVariables: true });
  const project = $("project").value;
  requests().catch(error => {
    projectNotice(project, `Could not load saved requests for project “${projectName(project)}”. ${error.message}`, true);
  });
});
$("project-form").addEventListener("submit", async event => {
  event.preventDefault();
  try { const project = await call({ command: "project_create", name: $("project-name").value }); $("project-name").value = ""; resetRequest({ keepVariables: true }); await projects(project.id); }
  catch (error) { message(error.message, true); }
});
function acknowledgeSave(result, submittedDraft) {
  state.document = result;
  updateCurrentRequest();
  if (submittedDraft === draftRevision) {
    $("dirty").textContent = "Saved";
    $("save-status").textContent = "Saved to project";
  } else {
    $("save-status").textContent = "Earlier edits saved. Save again to keep your current changes.";
  }
}
$("save").addEventListener("click", async () => {
  $("save").disabled = true;
  const revision = state.revision;
  const submittedDraft = draftRevision;
  const submittedFeedback = `${revision}:${messageRevision}`;
  const project = $("project").value;
  const projectLabel = projectName(project);
  const title = $("request-title").value;
  try {
    if (!project) throw new Error("Create or select a project first");
    if (!title.trim()) throw new Error("Name this request before saving");
    const checks = ThorCollections.parseResponseChecks($("response-checks").value);
    const command = { command: "request_save", project, title, checks, request: await requestSpec(revision) };
    if (revision !== state.revision) {
      projectNotice(project, `Request “${title}” was not saved to project “${projectLabel}” because its draft changed before saving.`, true);
      return;
    }
    if (state.document) { command.id = state.document.id; command.revision = state.document.revision; }
    projectNotices.delete(project);
    renderProjectNotice();
    const result = await call(command);
    if (revision === state.revision) acknowledgeSave(result, submittedDraft);
    projectNotice(project, `Saved “${title}” to project “${projectLabel}”.`);
    if (command.project === $("project").value) await requests().catch(error => {
      projectNotice(project, `Saved “${title}” to project “${projectLabel}”, but the saved requests list could not be refreshed. ${error.message}`, true);
    });
  } catch (error) {
    if (submittedFeedback === `${state.revision}:${messageRevision}`) message(error.message, true);
    else projectNotice(project, `Could not save “${title}” to project “${projectLabel}”. ${error.message}`, true);
  }
  finally { $("save").disabled = false; }
});
function resetRequest({ keepVariables = false } = {}) {
  latestOpen = null;
  state.revision += 1;
  state.loadedQuery = null;
  state.loadedBody = null;
  setOpeningRequest(false);
  cancelRun();
  clearResponse();
  const runVariables = keepVariables ? $("variables").value : "{}";
  state.document = null; state.auth = { type: "none" }; $("request-form").reset(); $("method").value = "GET"; $("variables").value = runVariables;
  $("token").disabled = true; $("body").disabled = true; $("request-title").value = ""; $("dirty").textContent = "Unsaved"; $("save-status").textContent = "";
  $("auth-status").textContent = "Temporary tokens remain in memory for this session.";
  updateCurrentRequest();
}
$("new-request").addEventListener("click", () => {
  resetRequest();
  $("url").focus();
});
$("body-type").addEventListener("change", () => { $("body").disabled = $("body-type").value === "empty"; });
$("auth-type").addEventListener("change", () => { state.auth = { type: "none" }; $("token").disabled = $("auth-type").value === "none"; $("token").value = ""; });
function markDraftEdited() {
  draftRevision += 1;
  $("dirty").textContent = "Unsaved changes";
  $("save-status").textContent = "";
}
$("request-form").addEventListener("input", event => {
  if (event.target === $("params")) state.loadedQuery = null;
  if (event.target === $("body")) state.loadedBody = null;
  if (event.target !== $("variables")) markDraftEdited();
});
$("request-title").addEventListener("input", markDraftEdited);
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


async function refreshImportedRequests(project) {
  if ($("project").value !== project) return "";
  try {
    await requests();
    return "";
  } catch (error) {
    return ` The saved requests list could not be refreshed. ${error.message}`;
  }
}

$("collection-file").addEventListener("change", async event => {
  const input = event.target;
  const file = input.files?.[0];
  input.value = "";
  if (!file) return;
  input.disabled = true;
  let project = $("project").value;
  let projectLabel = projectName(project);
  try {
    if (!project) throw new Error("Select or create a project before importing.");
    projectLabel = projectName(project);
    if (file.size > 2 * 1024 * 1024) throw new Error("Collection files must be at most 2 MiB.");
    const imported = ThorCollections.parseCollection(JSON.parse(await file.text()));
    if (!imported.requests.length) throw new Error("This collection contains no supported HTTP requests.");
    for (const [index, item] of imported.requests.entries()) {
      try { await call({ command: "request_save", project, title: item.title, request: item.request }); }
      catch (error) {
        const refreshMessage = index ? await refreshImportedRequests(project) : "";
        const saved = index ? `Saved the first ${index}` : "Saved 0";
        const failed = `Request ${index + 1} (“${item.title}”) could not be saved. ${error.message}`;
        const retry = index ? ` To retry, import requests starting at ${index + 1}.` : "";
        projectNotice(project, `${saved} of ${imported.requests.length} requests in project “${projectLabel}”. ${failed}${retry}${refreshMessage}`, true);
        return;
      }
    }
    const refreshMessage = await refreshImportedRequests(project);
    const count = imported.requests.length;
    const summary = `Imported ${count} ${count === 1 ? "request" : "requests"} from ${imported.name} into project “${projectLabel}”.`;
    projectNotice(project, `${summary} No requests were sent.${refreshMessage}`, Boolean(refreshMessage));
  } catch (error) {
    if (project) projectNotice(project, `Import into project “${projectLabel}” failed. ${error.message}`, true);
    else message(error.message, true);
  }
  finally { input.disabled = false; }
});
$("export-collection").addEventListener("click", async () => {
  const button = $("export-collection");
  button.disabled = true;
  try {
    const project = $("project").value;
    if(!project) throw new Error("Select a project to export.");
    const name = $("project").selectedOptions[0]?.textContent;
    const docs=await call({command:"request_list",project});
    const requests=[];
    for(const doc of docs){const opened=await call({command:"request_open",id:doc.id}); requests.push({title:opened.title,request:opened.request});}
    const collection=ThorCollections.exportCollection(name,requests);
    await saveExport("collection", collection);
  } catch(error){message(error.message,true);}
  finally { button.disabled = false; }
});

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
