"use strict";

function bindJsonInspector({
  form, input, limit, sizeError, jsonError, connectionError, command, complete, copy,
  formatResult = response => JSON.stringify(response, null, 2),
}) {
  const inspect = document.getElementById("inspect");
  const result = document.getElementById("result");
  const feedback = document.getElementById("status");
  let busy = false;
  let revision = 0;

  function status(message, error = false) {
    feedback.textContent = message;
    feedback.dataset.error = String(error);
  }

  function clearResult() {
    result.textContent = "";
    if (copy) copy.hidden = true;
  }

  input.addEventListener("input", () => {
    revision += 1;
    clearResult();
    status(busy ? "Request changed. Inspect again when the current check finishes." : "Ready");
  });

  form.addEventListener("submit", async event => {
    event.preventDefault();
    if (busy) return;
    const raw = input.value.trim();
    const submitted = revision;
    clearResult();
    if (new Blob([raw]).size > limit) {
      status(sizeError, true);
      return;
    }
    let payload;
    try { payload = JSON.parse(raw); }
    catch { status(jsonError, true); return; }

    busy = true;
    inspect.disabled = true;
    status("Inspecting…");
    try {
      const response = await new Promise((resolve, reject) => {
        if (typeof window.cefQuery !== "function") {
          reject(new Error(connectionError));
          return;
        }
        window.cefQuery({
          request: JSON.stringify(command(payload)),
          onSuccess: value => {
            try { resolve(JSON.parse(value)); }
            catch { reject(new Error("Could not read the inspection result. Try again.")); }
          },
          onFailure: (_code, error) => reject(new Error(error)),
        });
      });
      if (submitted !== revision) return;
      result.textContent = formatResult(response);
      if (copy) copy.hidden = false;
      status(complete(response));
    } catch (error) {
      if (submitted === revision) status(error.message, true);
    } finally {
      busy = false;
      inspect.disabled = false;
      if (submitted !== revision) status("Ready");
    }
  });

  copy?.addEventListener("click", async () => {
    const summary = result.textContent;
    if (!summary) return;
    const started = revision;
    try {
      await navigator.clipboard.writeText(summary);
      if (started === revision) status("Summary copied");
    } catch {
      if (started === revision) {
        result.focus();
        status("Clipboard unavailable. Select the summary and copy it.", true);
      }
    }
  });
}
