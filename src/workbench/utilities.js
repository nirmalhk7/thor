(function utilityPage() {
  "use strict";
  const { tools, run, inputLimit, usesField } = thorUtilityCore;
  const get = id => document.getElementById(id);
  const catalog = new Map(thorUtilities.map(item => [item.id, item]));
  const sessions = new Map();
  const list = get("utility-choices");
  const results = get("utility-list-status");
  const filter = get("utility-search");
  const form = get("utility-form");
  const fields = get("utility-fields");
  const fileInput = get("utility-file");
  const status = get("utility-status");
  const output = get("utility-result");
  const actions = get("utility-actions");
  const execute = get("utility-run");
  const copy = get("utility-copy");
  const download = get("utility-download");
  const keyboard = get("utility-keyboard");
  const editor = get("utility-rich-editor");
  const buttons = new Map();
  const base64PreviewLimit = 16 * 1024;
  let selected = null;

  function element(tag, text) {
    const node = document.createElement(tag);
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function stateFor(id) {
    if (!sessions.has(id)) {
      const values = Object.fromEntries(tools.get(id).fields.map(({ name, value }) => [name, value]));
      sessions.set(id, { values, revision: 0 });
    }
    return sessions.get(id);
  }

  function select(id) {
    const metadata = catalog.get(id);
    const definition = tools.get(id);
    selected = metadata && definition ? id : null;
    for (const [name, button] of buttons) button.setAttribute("aria-pressed", String(name === selected));
    get("utility-title").textContent = selected ? metadata.name : "Developer utilities";
    document.title = selected ? `${metadata.name} — Thor` : "Developer utilities — Thor";
    get("utility-description").textContent = selected ? metadata.description :
      id ? "This utility is unavailable. Choose a tool from the list." : "Choose a tool to work with local data.";
    form.hidden = !selected;
    actions.hidden = !selected;
    fields.replaceChildren();
    fileInput.value = "";
    if (!selected) return;
    const state = stateFor(id);
    for (const field of definition.fields) {
      const control = element(field.type === "textarea" ? "textarea" : field.type === "select" ? "select" : "input");
      control.id = `utility-input-${field.name}`;
      control.name = field.name;
      if (field.type === "select") {
        for (const [value, label] of field.options) {
          const option = element("option", label);
          option.value = value;
          control.append(option);
        }
      } else {
        if (field.type !== "textarea") control.type = field.type || "text";
        else if (field.wrap) control.wrap = field.wrap;
        // Tool-specific bounds are checked on Run so the browser never clips the supplied value.
        if (definition.inputLimit?.(field.name, state.values.mode) === undefined) control.maxLength = inputLimit;
        control.spellcheck = false;
        control.autocomplete = "off";
      }
      control.value = state.values[field.name];
      const label = element("label", field.label);
      label.htmlFor = control.id;
      const row = element("div");
      row.dataset.field = field.name;
      row.append(label, control);
      fields.append(row);
      control.addEventListener("input", () => {
        state.values[field.name] = control.value;
        invalidate(state);
        updateFields(definition, state);
      });
    }
    const interaction = definition.interaction;
    get("utility-keyboard-box").hidden = interaction !== "keyboard";
    execute.hidden = interaction === "keyboard";
    execute.textContent = definition.action || "Run";
    get("utility-rich").hidden = interaction !== "richtext";
    editor.replaceChildren();
    if (interaction === "richtext") showRichText();
    updateFields(definition, state);
    render(state);
  }

  function usesFile(definition, state) {
    return definition.file === true || definition.file?.includes(state.values.mode);
  }

  function updateFields(definition, state) {
    for (const row of fields.children) {
      row.hidden = !usesField(definition, row.dataset.field, state.values.mode);
    }
    const fileEnabled = usesFile(definition, state);
    get("utility-file-box").hidden = !fileEnabled;
    get("utility-file-help").textContent = state.file ? `Selected: ${state.file.name}` :
      `Choose a local file up to ${definition.fileLimit ? `${definition.fileLimit / 1024 / 1024} MiB` : "256 KiB"}.`;
    fileInput.accept = definition.accept ?? "";
  }

  function render(state) {
    const result = state.result;
    const text = result?.text ?? "";
    output.textContent = selected === "base64" ? text.slice(0, base64PreviewLimit) : text;
    copy.disabled = !result || typeof result.text !== "string" || Boolean(result.image || result.download);
    download.hidden = !result?.download;
    const image = get("utility-image");
    image.hidden = !result?.image;
    if (result?.image) image.src = result.image;
    else image.removeAttribute("src");
    const detail = get("utility-detail");
    detail.textContent = output.textContent.length < text.length ?
      "Showing the first 16 Ki characters. Copy result copies the full output." : result?.detail ?? "";
    detail.hidden = !detail.textContent;
    status.textContent = state.busy ? "Running…" : state.error ?? (result ? "Complete" : "Ready");
    status.dataset.error = String(Boolean(state.error));
    execute.disabled = Boolean(state.busy);
  }

  function invalidate(state) {
    state.revision++;
    state.result = null;
    state.error = null;
    render(state);
  }

  async function runSelected() {
    const id = selected;
    if (!id) return;
    const state = stateFor(id);
    if (state.busy) return;
    const revision = state.revision;
    state.busy = true;
    state.error = null;
    state.result = null;
    render(state);
    try {
      const file = usesFile(tools.get(id), state) ? state.file : undefined;
      const result = await run(id, { ...state.values }, file);
      if (revision === state.revision) state.result = result;
    } catch (error) {
      if (revision === state.revision) state.error = error.message || "The input could not be processed.";
    } finally {
      state.busy = false;
      if (selected === id) render(state);
    }
  }

  function showRichText() {
    if (selected !== "html-editor") return;
    const state = stateFor(selected);
    try {
      editor.replaceChildren(tools.get(selected).sanitize(state.values.input).content);
    } catch (error) {
      editor.replaceChildren();
      state.error = error.message;
      render(state);
    }
  }

  editor.addEventListener("input", () => {
    if (selected !== "html-editor") return;
    const state = stateFor(selected);
    state.values.input = editor.innerHTML;
    get("utility-input-input").value = state.values.input;
    invalidate(state);
  });
  editor.addEventListener("paste", event => {
    event.preventDefault();
    document.execCommand("insertText", false, event.clipboardData?.getData("text/plain").slice(0, 40000) ?? "");
  });
  editor.addEventListener("drop", event => event.preventDefault());
  get("utility-render-html").addEventListener("click", () => {
    showRichText();
    if (!stateFor(selected).error) editor.focus();
  });
  for (const button of get("utility-rich-controls").querySelectorAll("[data-format]")) {
    button.addEventListener("pointerdown", event => event.preventDefault());
    button.addEventListener("click", () => {
      editor.focus();
      document.execCommand(button.dataset.format);
    });
  }

  keyboard.addEventListener("keydown", event => {
    if (selected !== "keyboard") return;
    const state = stateFor(selected);
    const { key, code, location, altKey, ctrlKey, shiftKey, metaKey, repeat, isComposing, keyCode } = event;
    state.values.event = JSON.stringify({ key, code, location, altKey, ctrlKey, shiftKey, metaKey, repeat, isComposing, keyCode }, null, 2);
    // Keep Tab, Escape and browser shortcuts available.
    if (!metaKey && !ctrlKey && !altKey && (key === " " || key.startsWith("Arrow"))) event.preventDefault();
    invalidate(state);
    void runSelected();
  });

  form.addEventListener("submit", event => {
    event.preventDefault();
    void runSelected();
  });

  fileInput.addEventListener("change", () => {
    if (!selected) return;
    const state = stateFor(selected);
    state.file = fileInput.files[0];
    invalidate(state);
    updateFields(tools.get(selected), state);
  });

  copy.addEventListener("click", async () => {
    const id = selected;
    const text = stateFor(id).result?.text;
    if (typeof text !== "string") return;
    try {
      await navigator.clipboard.writeText(text);
      if (selected === id) status.textContent = "Copied";
    } catch {
      if (selected === id) {
        const range = document.createRange();
        range.selectNodeContents(output);
        const selection = getSelection();
        selection.removeAllRanges();
        selection.addRange(range);
        const preview = output.textContent.length < text.length;
        let copiedFullResult = false;
        const copyFullResult = event => {
          if (!event.clipboardData) return;
          event.clipboardData.setData("text/plain", text);
          event.preventDefault();
          copiedFullResult = true;
        };
        if (preview) document.addEventListener("copy", copyFullResult);
        const copied = document.execCommand("copy") && (!preview || copiedFullResult);
        if (preview) document.removeEventListener("copy", copyFullResult);
        if (copied || preview) selection.removeAllRanges();
        status.textContent = copied ? "Copied" :
          preview ? "Unable to copy the full result. Try Copy result again." :
            "Result selected. Use your copy shortcut.";
      }
    }
  });

  download.addEventListener("click", () => {
    const file = stateFor(selected).result?.download;
    if (!file) return;
    const url = URL.createObjectURL(new Blob([file.bytes], { type: file.type || "application/octet-stream" }));
    const link = element("a");
    link.href = url;
    link.download = file.name;
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 30000);
  });

  function applyFilter() {
    const terms = filter.value.trim().toLowerCase().split(/\s+/);
    let shown = 0;
    for (const group of list.children) {
      let count = 0;
      for (const button of group.querySelectorAll("button")) {
        const { name, category, keywords } = catalog.get(button.value);
        const searchable = `${name} ${category} ${keywords}`.toLowerCase();
        button.hidden = !terms.every(term => searchable.includes(term));
        if (!button.hidden) count++;
      }
      group.hidden = count === 0;
      shown += count;
    }
    results.textContent = shown ? `${shown} ${shown === 1 ? "utility" : "utilities"}` : "No utilities match.";
  }

  const groups = new Map();
  for (const item of catalog.values()) {
    if (!groups.has(item.category)) {
      const group = element("section");
      const title = element("h2", item.category);
      title.id = `utility-category-${groups.size + 1}`;
      group.setAttribute("aria-labelledby", title.id);
      group.append(title);
      groups.set(item.category, group);
      list.append(group);
    }
    const btn = element("button", item.name);
    btn.type = "button";
    btn.value = item.id;
    btn.className = "feature-choice";
    btn.addEventListener("click", () => {
      if (window.location.hash !== `#${item.id}`) window.location.hash = item.id;
    });
    groups.get(item.category).append(btn);
    buttons.set(item.id, btn);
  }
  filter.addEventListener("input", applyFilter);
  filter.addEventListener("keydown", event => {
    const first = list.querySelector("button:not([hidden])");
    if (!first || !["ArrowDown", "Enter"].includes(event.key)) return;
    event.preventDefault();
    if (event.key === "Enter") {
      first.click();
      get("utility-title").focus();
    } else first.focus();
  });
  window.addEventListener("hashchange", () => select(window.location.hash.slice(1)));
  applyFilter();
  select(window.location.hash.slice(1));
})();
