function countOccurrences(input, token) {
  let count = 0;
  for (let i = input.indexOf(token); i !== -1; i = input.indexOf(token, i + token.length)) count++;
  return count;
}

function textStatistics(input, utf8) {
  const pairs = countOccurrences(input, "\r\n");
  const lines = input ? 1 + countOccurrences(input, "\r") + countOccurrences(input, "\n") - pairs : 0;

  // CRLF is the only multi-code-point grapheme in ASCII.
  let codePoints = input.length;
  let graphemes = input.length - pairs;
  let bytes = input.length;
  if (/[^\x00-\x7f]/.test(input)) {
    codePoints = 0;
    graphemes = 0;
    bytes = utf8.encode(input).length;
    for (const _ of input) codePoints++;
    for (const _ of new Intl.Segmenter(undefined, { granularity: "grapheme" }).segment(input)) graphemes++;
  }
  let wordCount = 0;
  for (const { isWordLike } of new Intl.Segmenter(undefined, { granularity: "word" }).segment(input)) {
    if (isWordLike) wordCount++;
  }
  return `Unicode code points: ${codePoints}\nGraphemes: ${graphemes}\nWords: ${wordCount}\nLines: ${lines}\nUTF-8 bytes: ${bytes}`;
}

(function foundation() {
  "use strict";
  const tools = new Map();
  const inputLimit = 256 * 1024;
  const outputLimit = 2 * 1024 * 1024;
  const utf8 = new TextEncoder();
  const utf8Text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });

  function assert(ok, message) {
    if (!ok) throw new Error(message);
  }

  function integer(text, min, max) {
    assert(/^-?\d+$/.test(String(text)) && String(text).length <= 20, "Enter a whole number.");
    const n = Number(text);
    assert(Number.isSafeInteger(n) && n >= min && n <= max, `Enter a whole number between ${min} and ${max}.`);
    return n;
  }

  function number(text) {
    assert(/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(text.trim()), "Enter a number.");
    const n = Number(text);
    assert(Number.isFinite(n), "Enter a finite number.");
    return n;
  }

  function json(text) {
    const value = JSON.parse(text);
    // Native parsing checks syntax. Inspect the original tokens for data it would discard.
    const tokens = /("(?:[^"\\]|\\.)*")([ \t\r\n]*:)?|(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)|[{}]/g;
    const objectKeys = [];
    for (const [token, string, colon, numeric] of text.matchAll(tokens)) {
      if (token === "{") objectKeys.push(new Set());
      else if (token === "}") objectKeys.pop();
      else if (colon) {
        const keys = objectKeys.at(-1);
        const key = JSON.parse(string);
        assert(!keys.has(key), "The document contains a duplicate JSON object key.");
        keys.add(key);
      } else if (numeric !== undefined && Number(numeric) === 0) {
        const significand = numeric.split(/[eE]/, 1)[0];
        assert(!/[1-9]/.test(significand), "The document contains a nonzero JSON number too small to represent.");
      }
    }
    validateTree(value);
    return value;
  }

  function validateTree(value, { dates = false } = {}) {
    const stack = [[value, 0]];
    let nodes = 0;
    while (stack.length) {
      const [item, depth] = stack.pop();
      assert(depth <= 60 && ++nodes <= 30000, "The document is too deeply nested or contains too many values.");
      if (item && typeof item === "object") {
        if (dates && item instanceof Date) continue;
        const prototype = Object.getPrototypeOf(item);
        assert(Array.isArray(item) || prototype === Object.prototype || prototype === null, "This document contains values that cannot be converted.");
        for (const child of Object.values(item)) stack.push([child, depth + 1]);
      } else {
        assert(item === null || ["string", "boolean", "number"].includes(typeof item), "This document contains values that cannot be converted.");
        assert(typeof item !== "number" || (Number.isFinite(item) && (!Number.isInteger(item) || Number.isSafeInteger(item))), "The document contains a number outside the safe JSON range.");
      }
    }
    return value;
  }

  function hex(bytes) {
    return Array.from(bytes, n => n.toString(16).padStart(2, "0")).join("");
  }

  function base64(bytes) {
    let binary = "";
    for (let i = 0; i < bytes.length; i += 16384) {
      binary += String.fromCharCode(...bytes.subarray(i, i + 16384));
    }
    return btoa(binary);
  }

  function unbase64(text, byteLimit = Infinity) {
    const clean = text.replace(/[\t\r\n ]/g, "");
    assert(!(/[+\/]/.test(clean) && /[-_]/.test(clean)), "Use one Base64 alphabet.");
    const standard = clean.replaceAll("-", "+").replaceAll("_", "/");
    assert(/^[\w+/]*={0,2}$/.test(standard) && standard.length % 4 !== 1 &&
      (!standard.includes("=") || standard.length % 4 === 0), "Enter valid Base64.");
    const unpadded = standard.replace(/=+$/, "");
    const byteLength = Math.floor(unpadded.length * 3 / 4);
    assert(byteLength <= byteLimit, `The decoded file exceeds the ${byteLimit / 1024} KiB size limit.`);
    const bytes = Uint8Array.from(atob(standard), c => c.charCodeAt(0));
    assert(base64(bytes).replace(/=+$/, "") === unpadded, "Base64 contains nonzero padding bits.");
    return bytes;
  }

  function randomInt(count) {
    assert(count >= 1 && count <= 2 ** 32, "Invalid random range.");
    const limit = Math.floor(2 ** 32 / count) * count;
    const sample = new Uint32Array(1);
    do { crypto.getRandomValues(sample); } while (sample[0] >= limit);
    return sample[0] % count;
  }

  function field(name, label, value = "", options = {}) {
    return { name, label, value, ...options };
  }

  function choice(name, label, items) {
    return field(name, label, Array.isArray(items[0]) ? items[0][0] : items[0], {
      type: "select",
      options: items.map(item => Array.isArray(item) ? item : [item, item]),
    });
  }

  function area(name, label, value = "", options = {}) {
    return field(name, label, value, { type: "textarea", ...options });
  }

  function add(id, fields, run, options = {}) {
    assert(!tools.has(id), `Duplicate utility ${id}.`);
    tools.set(id, { fields, run, ...options });
  }

  function usesField(definition, name, mode) {
    const modes = definition[name];
    return !Array.isArray(modes) || modes.includes(mode);
  }

  async function run(id, values, file) {
    const definition = tools.get(id);
    assert(definition, "Choose a utility.");
    for (const [name, value] of Object.entries(values)) {
      if (!usesField(definition, name, values.mode)) continue;
      const limit = definition.inputLimit?.(name, values.mode) ?? inputLimit;
      assert(typeof value === "string" && value.length <= limit,
        `An input exceeds the ${limit / 1024} Ki character limit.`);
    }
    const limit = definition.fileLimit ?? inputLimit;
    assert(!file || file.size <= limit, "The selected file exceeds this tool’s size limit.");
    const raw = await definition.run(values, file);
    const result = typeof raw === "string" ? { text: raw } : raw;
    assert(!result.text || result.text.length <= outputLimit, "The result exceeds the 2 Mi character limit.");
    return result;
  }

  globalThis.thorUtilityCore = {
    tools, run, add, field, area, choice, assert, integer, number, json, inputLimit, outputLimit, usesField,
    validateTree, textStatistics, utf8, utf8Text, hex, base64, unbase64, randomInt,
  };
})();
