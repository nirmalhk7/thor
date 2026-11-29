"use strict";

bindJsonInspector({
  form: document.getElementById("request-form"),
  input: document.getElementById("request-body"),
  copy: document.getElementById("copy"),
  limit: 256 * 1024,
  sizeError: "Use request JSON no larger than 256 KiB.",
  jsonError: "Enter valid JSON. Put property names and text values in double quotes.",
  connectionError: "Open this inspector in Thor to analyze the request.",
  command: body => ({ command: "ai_inspect_request", body }),
  complete: () => "Summary ready",
});
