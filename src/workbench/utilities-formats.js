(function formats() {
  "use strict";
  const { add, area, field, choice, assert, json, validateTree } = thorUtilityCore;
  const lib = thorUtilityFormats;

  function yamlDocument(text) {
    const document = lib.parseDocument(text, { version: "1.2", strict: true, uniqueKeys: true, stringKeys: true });
    assert(!document.errors.length, document.errors[0]?.message);
    assert(!document.warnings.length, document.warnings[0]?.message);
    const value = validateTree(document.toJS({ maxAliasCount: 0 }));
    return { document, value };
  }

  function sourceDocument(format, text) {
    switch (format) {
      case "JSON": return json(text);
      case "TOML": return validateTree(lib.tomlParse(text), { dates: true });
      default: throw new Error("Unknown source format.");
    }
  }

  function convertDocument(format, text, output) {
    const source = format === "YAML" ? yamlDocument(text) : { value: sourceDocument(format, text) };
    const { document, value } = source;
    if (output === "TOML") {
      assert(value && typeof value === "object" && !Array.isArray(value), "TOML requires a table at the document root.");
      const pending = [value];
      while (pending.length) {
        const entry = pending.pop();
        assert(entry !== null, "TOML has no null value. Remove nulls or choose another output.");
        if (typeof entry === "object") pending.push(...Object.values(entry));
      }
      return lib.tomlStringify(value);
    }
    if (output === "YAML") {
      if (document) return document.toString();
      // TOML dates become ISO strings so the YAML representation uses its core schema.
      return lib.yamlStringify(format === "TOML" ? JSON.parse(JSON.stringify(value)) : value);
    }
    return JSON.stringify(value, null, output === "Minified JSON" ? 0 : 2);
  }

  for (const [format, example, options] of [
    ["JSON", '{"service":"orders","ports":[8080,8443],"config":{"enabled":true}}', ["Formatted JSON", "Minified JSON", "YAML", "TOML"]],
    ["YAML", "service: orders\nports:\n  - 8080\n  - 8443\nconfig:\n  enabled: true", ["YAML", "Formatted JSON", "TOML"]],
    ["TOML", 'service = "orders"\nports = [8080, 8443]\n\n[config]\nenabled = true', ["Formatted JSON", "YAML"]],
  ]) {
    add(format.toLowerCase(), [choice("output", "Output format", options), area("input", `${format} source`, example)],
      ({ input, output }) => convertDocument(format, input, output));
  }

  function parseXml(text) {
    const parser = new lib.SaxesParser({ xmlns: false });
    const root = { children: [] };
    const stack = [root];
    let nodes = 0;
    function append(node) {
      assert(++nodes <= 20000 && stack.length <= 60, "XML exceeds the nesting or node limit.");
      stack.at(-1).children.push(node);
    }
    parser.on("doctype", () => { throw new Error("XML document types are unsupported."); });
    parser.on("opentag", ({ name, attributes }) => {
      const node = { name, attributes, children: [] };
      append(node);
      stack.push(node);
    });
    parser.on("closetag", () => stack.pop());
    parser.on("text", value => {
      if (stack.length !== 1 || value.trim()) append({ text: value });
    });
    parser.on("cdata", value => append({ cdata: value }));
    parser.on("comment", value => append({ comment: value }));
    parser.on("processinginstruction", ({ target, body }) => append({ instruction: [target, body] }));
    parser.on("xmldecl", declaration => { root.declaration = declaration; });
    parser.write(text).close();
    return root;
  }

  // XML 1.0 NameStartChar and NameChar (Fifth Edition), as used by the parser.
  const nameStart = ":A-Z_a-z\\u00C0-\\u00D6\\u00D8-\\u00F6\\u00F8-\\u02FF" +
    "\\u0370-\\u037D\\u037F-\\u1FFF\\u200C-\\u200D\\u2070-\\u218F\\u2C00-\\u2FEF" +
    "\\u3001-\\uD7FF\\uF900-\\uFDCF\\uFDF0-\\uFFFD\\u{10000}-\\u{EFFFF}";
  const namePattern = new RegExp("^[" + nameStart + "][" + nameStart + ".0-9\\u00B7\\u0300-\\u036F\\u203F-\\u2040-]*(?![\\s\\S])", "u");
  const escapeXml = string => string.replace(/[&<>"'\r]/g, ch => (
    { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&apos;", "\r": "&#13;" }[ch]
  ));
  function elementName(name) {
    assert(typeof name === "string" && namePattern.test(name), "Enter a valid XML name.");
    return name;
  }

  function writeXml({ children, declaration }, pretty) {
    assert(Array.isArray(children), "Use an XML document with a children array.");
    const join = pretty ? "\n" : "";
    let size = 0;
    function emit(node, depth, indent) {
      assert(node && typeof node === "object" && !Array.isArray(node), "Invalid XML node.");
      const prefix = indent ? "  ".repeat(depth) : "";
      let result;
      if (Object.hasOwn(node, "name")) {
        const name = elementName(node.name);
        const attrs = node.attributes ?? {};
        assert(attrs && typeof attrs === "object" && !Array.isArray(attrs), "XML attributes must be an object.");
        const attributes = Object.entries(attrs).map(([key, value]) => {
          assert(typeof value === "string", "XML attribute values must be strings.");
          const escaped = escapeXml(value).replaceAll("\n", "&#10;").replaceAll("\t", "&#9;");
          return ` ${elementName(key)}="${escaped}"`;
        }).join("");
        assert(Array.isArray(node.children), "Each XML element needs a children array.");
        if (!node.children.length) result = `${prefix}<${name}${attributes}/>`;
        else {
          const canIndent = indent && attrs["xml:space"] !== "preserve" &&
            node.children.every(child => child && !Object.hasOwn(child, "text") && !Object.hasOwn(child, "cdata"));
          const inner = node.children.map(child => emit(child, depth + 1, canIndent));
          return [`${prefix}<${name}${attributes}>`, ...inner, `${canIndent ? prefix : ""}</${name}>`].join(canIndent ? "\n" : "");
        }
      } else if (typeof node.text === "string") result = escapeXml(node.text);
      else if (typeof node.cdata === "string") {
        assert(!node.cdata.includes("]]>"), "CDATA cannot contain its closing delimiter.");
        result = `<![CDATA[${node.cdata}]]>`;
      } else if (typeof node.comment === "string") {
        assert(!node.comment.includes("--") && !node.comment.endsWith("-"), "Invalid XML comment.");
        result = `${prefix}<!--${node.comment}-->`;
      } else if (Array.isArray(node.instruction) && node.instruction.length === 2) {
        const [target, value] = node.instruction;
        assert(typeof value === "string" && !value.includes("?>") && !/^xml$/i.test(target), "Invalid XML processing instruction.");
        result = `${prefix}<?${elementName(target)}${value ? ` ${value}` : ""}?>`;
      } else throw new Error("Use an element, text, CDATA, comment or processing instruction.");
      size += result.length;
      assert(size <= 2 * 1024 * 1024, "XML output is too large.");
      return result;
    }
    let header = "";
    if (declaration) {
      assert(declaration.version === "1.0" || declaration.version === "1.1", "Invalid XML version.");
      assert(!declaration.standalone || ["yes", "no"].includes(declaration.standalone), "Invalid standalone declaration.");
      header = `<?xml version="${declaration.version}" encoding="UTF-8"${declaration.standalone ? ` standalone="${declaration.standalone}"` : ""}?>${join}`;
    }
    const result = header + children.map(node => emit(node, 0, pretty)).join(join);
    parseXml(result);
    return result;
  }

  function objectToXml(object) {
    function children(name, value) {
      if (Array.isArray(value)) return value.flatMap(item => children(name, item));
      const content = value === null ? [] : typeof value === "object" ?
        Object.entries(value).flatMap(([key, item]) => children(key, item)) : [{ text: String(value) }];
      return [{ name, children: content }];
    }
    assert(object && typeof object === "object" && !Array.isArray(object) && Object.keys(object).length === 1,
      "Use a JSON object with one property as the XML root.");
    const [name, value] = Object.entries(object)[0];
    assert(!Array.isArray(value), "Use an object or scalar as the XML root value.");
    return writeXml({ children: children(name, value) }, true);
  }

  add("xml", [
    choice("mode", "Operation", ["Format XML", "XML to JSON", "JSON tree to XML", "JSON object to XML"]),
    area("input", "XML source or JSON tree", '<catalog version="1"><item id="a">A &amp; B</item><!-- sample --><item id="b"><![CDATA[<literal>]]></item></catalog>'),
  ], ({ mode, input }) => {
    if (mode === "JSON tree to XML") return writeXml(json(input), false);
    if (mode === "JSON object to XML") return objectToXml(json(input));
    const document = parseXml(input);
    return mode === "XML to JSON" ? JSON.stringify(document, null, 2) : writeXml(document, true);
  });

  add("csv", [choice("delimiter", "Delimiter", [[",", "Comma"], [";", "Semicolon"], ["\t", "Tab"]]),
    area("input", "JSON record array", '[{"id":1,"name":"A, Inc.","active":true},{"id":2,"name":"Line \\"2\\"","active":false}]'),
  ], ({ input, delimiter }) => {
    const rows = json(input);
    assert(Array.isArray(rows) && rows.length && rows.every(row => row && typeof row === "object" && !Array.isArray(row)), "Enter a nonempty array of JSON objects.");
    const keys = [...new Set(rows.flatMap(Object.keys))];
    assert(keys.length && keys.length * rows.length <= 100000, "CSV requires columns and supports up to 100,000 cells.");
    const escape = value => {
      let string = value == null ? "" : typeof value === "object" ? JSON.stringify(value) : String(value);
      // Spreadsheet applications can evaluate formulas even inside quoted CSV cells.
      if (typeof value === "string" && /^[\s\uFEFF]*[=+\-@]/u.test(string)) string = "'" + string;
      return `"${string.replaceAll('"', '""')}"`;
    };
    return [keys.map(escape).join(delimiter), ...rows.map(row =>
      keys.map(key => escape(Object.hasOwn(row, key) ? row[key] : null)).join(delimiter),
    )].join("\r\n");
  });

  add("markdown", [area("input", "Markdown source", "# Build notes\n\n- Run **tests**\n- Read [the docs](https://example.org/docs)")],
    ({ input }) => {
      assert(input.length <= 40000, "Markdown conversion supports up to 40,000 characters.");
      return lib.marked.parse(input, { gfm: true, async: false });
    });

  add("sql", [choice("dialect", "SQL dialect", lib.supportedDialects),
    area("input", "SQL source", "select id, total from orders where status = 'open' order by id desc;"),
  ], ({ input, dialect }) => {
    assert(input.length <= 40000, "SQL formatting supports up to 40,000 characters.");
    return lib.sqlFormat(input, { language: dialect, keywordCase: "upper" });
  });

  add("lists", [
    choice("from", "Split on", [["\n", "Newline"], [",", "Comma"], [";", "Semicolon"], ["\t", "Tab"]]),
    choice("to", "Join with", [[", ", "Comma and space"], ["\n", "Newline"], [";", "Semicolon"], ["\t", "Tab"]]),
    choice("cleanup", "Items", ["Trim and drop empty", "Trim and deduplicate", "Keep verbatim", "Trim and sort"]),
    area("input", "Input list", "alpha\nbeta\ngamma"),
  ], ({ input, from, to, cleanup }) => {
    let items = input.split(from === "\n" ? /\r?\n/ : from);
    if (cleanup !== "Keep verbatim") items = items.map(value => value.trim()).filter(Boolean);
    if (cleanup === "Trim and deduplicate") items = [...new Set(items)];
    if (cleanup === "Trim and sort") items.sort((a, b) => a.localeCompare(b));
    return items.join(to);
  });

  const repeated = { "--publish": "ports", "--env": "environment", "--volume": "volumes",
    "--label": "labels", "--env-file": "env_file", "--expose": "expose", "--add-host": "extra_hosts",
  };
  const scalar = { "--hostname": "hostname", "--user": "user", "--workdir": "working_dir",
    "--restart": "restart", "--memory": "mem_limit", "--cpus": "cpus",
  };
  const aliases = { "-p": "--publish", "-e": "--env", "-v": "--volume", "-l": "--label",
    "-h": "--hostname", "-u": "--user", "-w": "--workdir", "-m": "--memory",
  };
  const containerName = /^[a-zA-Z0-9][a-zA-Z0-9_.-]*$/;
  add("compose", [area("input", "Docker run command",
    'docker run --name cache -d -p 127.0.0.1:6379:6379 -v cache-data:/data --restart unless-stopped redis:7 redis-server --save 60 1',
  )], ({ input }) => {
    assert(input.length <= 16000 && !/[$`]/.test(input), "Paste a literal Docker run command without shell substitutions.");
    const tokens = lib.shellParse(input.replace(/\\\r?\n/g, ""));
    assert(tokens.every(token => typeof token === "string") && tokens.shift() === "docker" && tokens.shift() === "run",
      "Use a single docker run command without shell operators, comments or globs.");
    const service = Object.create(null);
    const namedVolumes = Object.create(null);
    let name = "app";
    let detached = false;
    while (tokens[0]?.startsWith("-")) {
      const token = tokens.shift();
      if (token === "--") break;
      if (token === "--rm" || token === "--rm=true") {
        throw new Error("Compose YAML cannot remove the container on exit. Remove --rm to convert, or use docker compose run --rm for a one-off container.");
      }
      if (token === "--rm=false") continue;
      if (token === "-d" || token === "--detach") {
        detached = true;
        continue;
      }
      if (["-i", "-t", "-it", "-ti", "--interactive", "--tty"].includes(token)) {
        if (["-i", "-it", "-ti", "--interactive"].includes(token)) service.stdin_open = true;
        if (["-t", "-it", "-ti", "--tty"].includes(token)) service.tty = true;
        continue;
      }
      const equals = token.indexOf("=");
      const short = equals < 0 ? token : token.slice(0, equals);
      const flag = Object.hasOwn(aliases, short) ? aliases[short] : short;
      const value = equals < 0 ? tokens.shift() : token.slice(equals + 1);
      if (flag === "--entrypoint") {
        assert(value !== undefined && (equals >= 0 || !value.startsWith("-")), "Supply a value for --entrypoint.");
        service.entrypoint = value === "" ? [] : [value];
        continue;
      }
      assert(value && (equals >= 0 || !value.startsWith("-")), `Supply a value for ${flag}.`);
      if (flag === "--name") {
        assert(containerName.test(value), "Enter a valid container name.");
        name = value;
        service.container_name = name;
      } else if (Object.hasOwn(repeated, flag)) {
        const key = repeated[flag];
        (service[key] ??= []).push(value);
        if (key === "volumes" && value.includes(":")) {
          const source = value.split(":")[0];
          if (containerName.test(source)) namedVolumes[source] = { name: source, external: true };
        }
      } else if (Object.hasOwn(scalar, flag)) service[scalar[flag]] = value;
      else throw new Error(`Unsupported Docker run option ${flag}.`);
    }
    const image = tokens.shift();
    assert(image && /^[\w][\w./:@-]*$/.test(image), "Supply an image, optionally with its tag or digest.");
    service.image = image;
    if (tokens.length) service.command = tokens;
    const compose = { services: { [name]: service } };
    const notes = [];
    if (Object.keys(namedVolumes).length) {
      compose.volumes = namedVolumes;
      notes.push("Named volumes use their existing Docker names. Create any missing volumes before starting Compose.");
    }
    if (detached) notes.push("Use docker compose up -d to start in the background.");
    return { text: lib.yamlStringify(compose), detail: notes.join(" ") };
  });
})();
