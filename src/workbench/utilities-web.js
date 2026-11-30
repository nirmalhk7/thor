(function webTools() {
  "use strict";
  const { add, area, choice, field, assert, integer, base64, unbase64 } = thorUtilityCore;
  const { Bowser, qr, Color } = thorUtilityWeb;
  const { mime } = thorUtilityMime;

  function httpUrl(input) {
    const url = new URL(input.trim());
    assert(["http:", "https:"].includes(url.protocol) && !url.username && !url.password, "Enter an HTTP or HTTPS URL without credentials.");
    return url;
  }
  add("url", [area("input", "Absolute URL", "https://example.org:8443/path?q=one&q=two#summary")], ({ input }) => {
    const url = new URL(input.trim());
    return JSON.stringify({
      scheme: url.protocol.slice(0, -1), origin: url.origin, hostname: url.hostname,
      port: url.port, pathname: url.pathname, fragment: url.hash.slice(1),
      credentialsPresent: Boolean(url.username || url.password), query: [...url.searchParams],
    }, null, 2);
  });
  add("safe-links", [area("input", "Microsoft Safe Links URL",
    "https://nam01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fexample.org%2Fdocs&data=sample",
  )], ({ input }) => {
    const wrapped = httpUrl(input);
    assert(wrapped.protocol === "https:" && (wrapped.hostname === "safelinks.protection.outlook.com" ||
      wrapped.hostname.endsWith(".safelinks.protection.outlook.com")), "Enter an HTTPS link from Microsoft Safe Links.");
    const destinations = wrapped.searchParams.getAll("url");
    assert(destinations.length === 1, "The Safe Links URL must contain exactly one destination.");
    return httpUrl(destinations[0]).href;
  });

  const escape = text => text.replace(/[&<>"']/g, ch =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[ch]);

  add("meta", [
    field("title", "Title", "Order API & docs"), area("description", "Description", "Track and update an order."),
    field("url", "Canonical URL", "https://example.org/orders"), field("image", "Image URL (optional)"),
    choice("type", "Page type", ["website", "article"]),
  ], ({ title, description, url, image, type }) => {
    assert(title.trim(), "Enter a page title.");
    const canonical = httpUrl(url).href;
    const tag = (attr, name, content) => `<meta ${attr}="${name}" content="${escape(content)}">`;
    const tags = [`<title>${escape(title)}</title>`, `<link rel="canonical" href="${escape(canonical)}">`,
      tag("name", "description", description), tag("property", "og:type", type),
      tag("property", "og:title", title), tag("property", "og:description", description),
      tag("property", "og:url", canonical), tag("name", "twitter:card", image ? "summary_large_image" : "summary"),
    ];
    if (image.trim()) tags.push(tag("property", "og:image", httpUrl(image).href));
    return tags.join("\n");
  });

  add("mime", [field("query", "Media type, extension or filename", ".json")], ({ query }) => {
    const term = query.trim().toLowerCase();
    if (!term) throw new Error("Enter a media type or extension.");
    const resource = term.split(";")[0].trim();
    const extension = term.split(".").at(-1);
    const matches = (resource.includes("/") && Object.hasOwn(mime, resource)) ? [[resource, mime[resource]]] :
      Object.entries(mime).filter(([, info]) => info.extensions?.includes(extension));
    return matches.map(([type, info]) => `${type}${info.extensions ? `\n  Extensions: ${info.extensions.join(", ")}` : ""}${info.charset ? `\n  Charset: ${info.charset}` : ""}`).join("\n") ||
      "No matching media type.";
  });

  const codes = {
    100:"Continue",101:"Switching Protocols",102:"Processing",103:"Early Hints",
    200:"OK",201:"Created",202:"Accepted",203:"Non-Authoritative Information",204:"No Content",205:"Reset Content",206:"Partial Content",207:"Multi-Status",208:"Already Reported",226:"IM Used",
    300:"Multiple Choices",301:"Moved Permanently",302:"Found",303:"See Other",304:"Not Modified",305:"Use Proxy",307:"Temporary Redirect",308:"Permanent Redirect",
    400:"Bad Request",401:"Unauthorized",402:"Payment Required",403:"Forbidden",404:"Not Found",405:"Method Not Allowed",406:"Not Acceptable",407:"Proxy Authentication Required",408:"Request Timeout",409:"Conflict",410:"Gone",411:"Length Required",412:"Precondition Failed",413:"Content Too Large",414:"URI Too Long",415:"Unsupported Media Type",416:"Range Not Satisfiable",417:"Expectation Failed",418:"I'm a Teapot (historical)",421:"Misdirected Request",422:"Unprocessable Content",423:"Locked",424:"Failed Dependency",425:"Too Early",426:"Upgrade Required",428:"Precondition Required",429:"Too Many Requests",431:"Request Header Fields Too Large",451:"Unavailable For Legal Reasons",
    500:"Internal Server Error",501:"Not Implemented",502:"Bad Gateway",503:"Service Unavailable",504:"Gateway Timeout",505:"HTTP Version Not Supported",506:"Variant Also Negotiates",507:"Insufficient Storage",508:"Loop Detected",510:"Not Extended (obsolete)",511:"Network Authentication Required",
  };
  add("http", [field("query", "Code or reason phrase", "429")], ({ query }) => {
    const classes = ["", "Informational", "Success", "Redirection", "Client error", "Server error"];
    const term = query.trim().toLowerCase();
    return Object.entries(codes).filter(([code, label]) => `${code} ${label}`.toLowerCase().includes(term))
      .map(([code, label]) => `${code} ${label} · ${classes[Number(code[0])]}`).join("\n") || "No matching status.";
  });

  add("user-agent", [area("input", "User-Agent header",
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36",
  )], ({ input }) => {
    assert(input.trim() && input.length <= 4096, "Enter a User-Agent of up to 4,096 characters.");
    return JSON.stringify(Bowser.parse(input), null, 2);
  });

  add("device", [], () => JSON.stringify({
    userAgent: navigator.userAgent,
    languages: navigator.languages, timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
    logicalProcessors: navigator.hardwareConcurrency, memoryGiB: navigator.deviceMemory,
    touchPoints: navigator.maxTouchPoints, colorDepth: screen.colorDepth,
    screen: { width: screen.width, height: screen.height },
    viewport: { width: innerWidth, height: innerHeight, pixelRatio: devicePixelRatio },
  }, null, 2), { action: "Read device information" });

  add("keyboard", [], ({ event }) => {
    assert(event, "Focus the capture area and press a key.");
    return event;
  }, { interaction: "keyboard" });

  const allowedHtml = new Set(["p", "div", "span", "br", "b", "strong", "em", "i", "u", "s", "strike", "code", "pre",
    "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "li", "blockquote", "hr", "sub", "sup"]);
  const discardHtml = new Set(["script", "style", "iframe", "object", "embed", "template", "svg", "math"]);

  function sanitizeHtml(html) {
    assert(html.length <= 40000, "The rich text editor supports up to 40,000 characters.");
    // A detached template keeps resource-loading and executable elements inert during parsing.
    const input = document.createElement("template");
    const output = document.createElement("template");
    input.innerHTML = html;
    function visit(parent, target, depth = 0) {
      assert(depth <= 60, "The HTML fragment is too deeply nested.");
      for (const node of parent.childNodes) {
        if (node.nodeType === Node.TEXT_NODE) {
          target.append(document.createTextNode(node.data));
        } else if (node.nodeType === Node.ELEMENT_NODE && !discardHtml.has(node.localName) &&
          node.namespaceURI === "http://www.w3.org/1999/xhtml") {
          const container = allowedHtml.has(node.localName) ? document.createElement(node.localName) : target;
          visit(node, container, depth + 1);
          if (container !== target) target.append(container);
        }
      }
    }
    visit(input.content, output.content);
    return output;
  }
  add("html-editor", [area("input", "HTML source", "<p>Developer <strong>notes</strong></p>")],
    ({ input }) => sanitizeHtml(input).innerHTML,
    { interaction: "richtext", sanitize: sanitizeHtml, action: "Show clean HTML" });

  add("color", [field("input", "CSS color", "oklch(67% 0.15 250)")], ({ input }) => {
    assert(input.trim() && input.length <= 120, "Enter a CSS color up to 120 characters.");
    const color = new Color(input);
    const rgb = color.to("srgb");
    const gamut = rgb.inGamut();
    const hex = rgb.clone().toGamut().toString({ format: "hex", collapse: false });
    return [
      `HEX: ${hex}${gamut ? "" : " (mapped to sRGB)"}`,
      `RGB: ${rgb.toString({ inGamut: false, precision: 5 })}`,
      `HSL: ${color.to("hsl").toString({ inGamut: false, precision: 5 })}`,
      `OKLCH: ${color.to("oklch").toString({ inGamut: false, precision: 5 })}`,
    ].join("\n");
  });

  add("svg", [field("width", "Width in pixels", "640"), field("height", "Height in pixels", "360"),
    field("background", "Background hex color", "#202831"), field("foreground", "Text hex color", "#edf1f5"),
    field("label", "Label (blank for dimensions)"),
  ], ({ width, height, background, foreground, label }) => {
    const w = integer(width, 1, 8192), h = integer(height, 1, 8192);
    assert([background, foreground].every(color => /^#(?:[a-f0-9]{3}|[a-f0-9]{6})$/i.test(color)), "Use three- or six-digit hex colors.");
    assert(label.length <= 100 && !/[\x00-\x1f\x7f]/.test(label), "Use up to 100 printable characters.");
    const fontSize = Math.max(1, Math.min(32, Math.floor(w / 10), Math.floor(h / 4)));
    return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">\n` +
      `  <rect width="${w}" height="${h}" fill="${background}"/>\n` +
      `  <text x="50%" y="50%" text-anchor="middle" dominant-baseline="middle" font-family="sans-serif" font-size="${fontSize}" fill="${foreground}">${escape(label || `${w} × ${h}`)}</text>\n</svg>`;
  });

  const wifiEscape = value => value.replace(/[\\;,:"]/g, "\\$&");
  add("qr", [choice("mode", "Contents", ["Text or URL", "Wi-Fi"]), area("input", "Text or URL", "https://example.org/docs"),
    field("ssid", "Network name (SSID)"), field("password", "Wi-Fi password", "", { type: "password" }),
    choice("security", "Wi-Fi security", [["WPA", "WPA / WPA2"], ["WEP", "WEP"], ["nopass", "Open network"]]),
    choice("hidden", "Hidden network", [["false", "No"], ["true", "Yes"]]),
    choice("correction", "Error correction", [["M", "Medium"], ["L", "Low"], ["Q", "Quartile"], ["H", "High"]]),
  ], async ({ mode, input, ssid, password, security, hidden, correction }) => {
    if (mode === "Wi-Fi") {
      assert(ssid && ssid.length <= 128 && (security === "nopass" || password), "Supply a network name and a password for protected networks.");
      input = `WIFI:T:${security};S:${wifiEscape(ssid)};${security === "nopass" ? "" : `P:${wifiEscape(password)};`}H:${hidden};;`;
    }
    assert(input.length && input.length <= 1500, "Enter 1 to 1,500 characters for the QR code.");
    const png = await qr.toDataURL(input, { errorCorrectionLevel: correction, margin: 4, width: 320 });
    const bytes = unbase64(png.slice(png.indexOf(",") + 1));
    return {
      text: "QR code generated.",
      image: `data:image/png;base64,${base64(bytes)}`,
      download: { name: "qr-code.png", bytes, type: "image/png" },
    };
  }, {
    input: ["Text or URL"], ssid: ["Wi-Fi"], password: ["Wi-Fi"], security: ["Wi-Fi"], hidden: ["Wi-Fi"],
  });

  add("email", [field("input", "Email address", "Test.User+tag@GMAIL.COM"),
    choice("provider", "Normalization", ["Domain casing only", "Gmail consumer aliases"]),
  ], ({ input, provider }) => {
    const value = input.trim();
    assert(value.length <= 254 && /^[^@<>"\s]+@(?:[A-Z0-9](?:[A-Z0-9-]{0,61}[A-Z0-9])?\.)+[A-Z0-9](?:[A-Z0-9-]{0,61}[A-Z0-9])?$/i.test(value),
      "Enter one unquoted address with a DNS domain.");
    let [local, domain] = value.split("@");
    assert(local.length <= 64 && !local.startsWith(".") && !local.endsWith(".") && !local.includes(".."), "Enter a valid email local part.");
    domain = domain.toLowerCase();
    if (provider === "Gmail consumer aliases" && ["gmail.com", "googlemail.com"].includes(domain)) {
      local = local.toLowerCase().split("+")[0].replaceAll(".", "");
      domain = "gmail.com";
    }
    assert(local, "The normalized address needs a local part.");
    return `${local}@${domain}`;
  });
})();
