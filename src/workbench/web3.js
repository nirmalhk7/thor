"use strict";

bindJsonInspector({
  form: document.getElementById("call-form"),
  input: document.getElementById("call-request"),
  limit: 64 * 1024,
  sizeError: "Use an RPC request no larger than 64 KiB.",
  jsonError: "Enter valid JSON for a single eth_call request.",
  connectionError: "Open this inspector in Thor to decode the call.",
  command: request => ({ command: "web3_inspect_call", request }),
  complete: result => result.state === "decoded" ? "Call decoded" : "Selector only",
  formatResult: ({ block_reference: blockReference, ...details }) => {
    const block = blockReference == null ? "Omitted" : JSON.stringify(blockReference);
    return `Requested block: ${block}\n\n${JSON.stringify(details, null, 2)}`;
  },
});
