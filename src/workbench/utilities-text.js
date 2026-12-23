(function textTools() {
  "use strict";
  const { add, area, choice, field, assert, integer, json, utf8, utf8Text,
    base64, unbase64, inputLimit, outputLimit } = thorUtilityCore;
  const { RE2JS, createTwoFilesPatch, he } = thorUtilityText;
  const { emoji } = thorUtilityEmoji;
  const input = (example, label = "Input text") => area("input", label, example);
  const encode = choice("mode", "Operation", ["Encode", "Decode"]);
  const base64DecodeModes = ["Decode to text", "Decode to file"];

  add("base64", [
    choice("mode", "Operation", ["Encode text", "Decode to text", "Encode file", "Decode to file"]),
    area("input", "Text or Base64", "Order ✓ — 東京", { wrap: "off" }),
    field("filename", "Decoded filename", "decoded.bin"),
  ], async ({ mode, input, filename }, file) => {
    if (mode === "Encode file") {
      assert(file, "Choose a file to encode.");
      return base64(new Uint8Array(await file.arrayBuffer()));
    }
    if (mode === "Decode to file") {
      const name = filename.trim();
      assert(name.length <= 120 && /^[\p{L}\p{N}_-][\p{L}\p{N}._ -]*$/u.test(name), "Enter a plain filename without path separators.");
      return { text: "File ready to download.", download: { name, bytes: unbase64(input, inputLimit) } };
    }
    return mode === "Encode text" ? base64(utf8.encode(input)) : utf8Text.decode(unbase64(input));
  }, {
    filename: ["Decode to file"],
    file: ["Encode file"],
    // Allow a complete encoded result plus whitespace such as MIME line wrapping.
    inputLimit: (name, mode) => name === "input" ?
      (base64DecodeModes.includes(mode) ? outputLimit : inputLimit) : undefined,
    input: ["Encode text", ...base64DecodeModes],
  });

  add("url-encoding", [encode, input("red & blue/東京", "Text or encoded URL component")],
    ({ input, mode }) => mode === "Encode" ? encodeURIComponent(input) : decodeURIComponent(input));
  add("entities", [encode, input('<a title="R&D">Café</a>', "Text or HTML entities")],
    ({ input, mode }) => mode === "Encode" ? he.encode(input, { useNamedReferences: true }) :
      he.decode(input, { strict: true }));
  add("binary", [encode, input("Hello ✓", "Text or binary bytes")], ({ input, mode }) => {
    if (mode === "Encode") return Array.from(utf8.encode(input), b => b.toString(2).padStart(8, "0")).join(" ");
    const bits = input.replace(/\s/g, "");
    assert(bits.length % 8 === 0 && /^[01]*$/.test(bits), "Binary input must contain complete 8-bit bytes.");
    return utf8Text.decode(Uint8Array.from(bits.match(/.{8}/g) ?? [], byte => parseInt(byte, 2)));
  }, {
    inputLimit: (name, mode) => name === "input" ? (mode === "Decode" ? outputLimit : inputLimit) : undefined,
  });
  add("unicode", [encode, input("Café ✓ 🚀", "Text or Unicode code points")], ({ input, mode }) => {
    if (mode === "Encode") {
      return Array.from(input, char => `U+${char.codePointAt(0).toString(16).toUpperCase().padStart(4, "0")}`).join(" ");
    }
    return input.trim().split(/\s+/).filter(Boolean).map(token => {
      assert(/^(?:U\+|\\u|0x)?[0-9A-F]{1,6}$/i.test(token), `Invalid code point ${token.slice(0, 32)}.`);
      const cp = parseInt(token.replace(/^(?:U\+|\\u|0x)/i, ""), 16);
      assert(cp <= 0x10ffff && (cp < 0xd800 || cp > 0xdfff), "A code point is outside the Unicode scalar range.");
      return String.fromCodePoint(cp);
    }).join("");
  });

  add("radix", [field("input", "Integer", "deadbeef"), field("from", "Input base", "16"), field("to", "Output base", "10")],
    ({ input, from, to }) => {
      const source = BigInt(integer(from, 2, 36));
      const output = integer(to, 2, 36);
      const text = input.trim().toLowerCase();
      assert(/^[+-]?[0-9a-z]{1,1024}$/.test(text), "Enter up to 1,024 alphanumeric digits.");
      let n = 0n;
      for (const digit of text.replace(/^[+-]/, "")) {
        const d = BigInt(parseInt(digit, 36));
        assert(d < source, `Digit ${digit} is invalid in base ${from}.`);
        n = n * source + d;
      }
      return (text.startsWith("-") ? -n : n).toString(output);
    });

  function words(text) {
    return text.normalize("NFKC")
      .replace(/([\p{Ll}\p{N}])(\p{Lu})/gu, "$1 $2")
      .replace(/(\p{Lu})(\p{Lu}\p{Ll})/gu, "$1 $2")
      .match(/[\p{L}\p{N}\p{M}]+/gu) ?? [];
  }
  const capitalize = value => value.charAt(0).toUpperCase() + value.slice(1);
  add("case", [choice("style", "Case style", ["camelCase", "PascalCase", "snake_case", "kebab-case", "SCREAMING_SNAKE_CASE", "Title Case", "lower case", "UPPER CASE", "dot.case"]),
    input("parseHTTPResponse status ID")], ({ input, style }) => {
    const bits = words(input).map(word => word.toLowerCase());
    switch (style) {
      case "camelCase": return (bits[0] ?? "") + bits.slice(1).map(capitalize).join("");
      case "PascalCase": return bits.map(capitalize).join("");
      case "snake_case": return bits.join("_");
      case "kebab-case": return bits.join("-");
      case "SCREAMING_SNAKE_CASE": return bits.join("_").toUpperCase();
      case "Title Case": return bits.map(capitalize).join(" ");
      case "UPPER CASE": return bits.join(" ").toUpperCase();
      case "dot.case": return bits.join(".");
      default: return bits.join(" ");
    }
  });
  add("slug", [input("Café, 東京 & API v2 — release notes", "Title")],
    ({ input }) => input.normalize("NFKD").toLowerCase().replace(/\p{M}/gu, "").match(/[\p{L}\p{N}]+/gu)?.join("-") ?? "");
  const nato = "Alfa Bravo Charlie Delta Echo Foxtrot Golf Hotel India Juliett Kilo Lima Mike November Oscar Papa Quebec Romeo Sierra Tango Uniform Victor Whiskey X-ray Yankee Zulu".split(" ");
  add("nato", [input("API v2")], ({ input }) => input.split(/\s+/).map(word => Array.from(word, ch => {
    const upper = ch.toUpperCase();
    return /^[A-Z]$/.test(upper) ? nato[upper.charCodeAt(0) - 65] : ch;
  }).join(" ")).join(" / "));

  add("statistics", [input("Two words.\nCafé ✓ 🚀")], ({ input }) => {
    let codePoints = 0;
    for (const _ of input) codePoints++;
    let graphemes = 0;
    for (const _ of new Intl.Segmenter(undefined, { granularity: "grapheme" }).segment(input)) graphemes++;
    let wordCount = 0;
    for (const { isWordLike } of new Intl.Segmenter(undefined, { granularity: "word" }).segment(input)) {
      if (isWordLike) wordCount++;
    }
    return `Unicode code points: ${codePoints}\nGraphemes: ${graphemes}\nWords: ${wordCount}\nLines: ${input ? input.split(/\r\n|\r|\n/).length : 0}\nUTF-8 bytes: ${utf8.encode(input).length}`;
  });

  add("mask", [input("example-account-id"), field("start", "Visible characters at start", "3"),
    field("end", "Visible characters at end", "2")], ({ input, start, end }) => {
    const chars = Array.from(input);
    const before = integer(start, 0, chars.length);
    const after = integer(end, 0, chars.length - before);
    return chars.slice(0, before).join("") + "*".repeat(chars.length - before - after) +
      chars.slice(chars.length - after).join("");
  });

  add("numeronym", [input("internationalization accessibility localization")], ({ input }) =>
    input.replace(/\p{L}[\p{L}\p{M}]{2,}/gu, word => {
      const chars = Array.from(new Intl.Segmenter().segment(word), part => part.segment);
      return chars.length >= 4 ? `${chars[0]}${chars.length - 2}${chars.at(-1)}` : word;
    }));

  const placeholder = [
    "Lorem ipsum dolor sit amet, consectetur adipiscing elit. Integer vitae sem ac arcu dictum molestie. Vestibulum ante ipsum primis in faucibus orci luctus et ultrices posuere cubilia curae.",
    "Proin eget mauris eu massa dignissim hendrerit. Etiam varius, leo sit amet sodales consequat, nibh ligula feugiat libero, non egestas urna nisi a justo.",
    "Aliquam erat volutpat. Donec malesuada lacus sed orci tempor, vitae feugiat neque suscipit. Sed fermentum neque vel nibh volutpat, eget tincidunt urna faucibus.",
  ];
  add("lorem", [field("count", "Paragraphs", "3")], ({ count }) => Array.from(
    { length: integer(count, 1, 30) }, (_, i) => placeholder[i % placeholder.length],
  ).join("\n\n"));

  add("emoji", [field("query", "Search by name or emoji", "rocket")], ({ query }) => {
    const search = query.trim().toLowerCase();
    const matches = [];
    for (const { label, unicode } of emoji) {
      if (label.toLowerCase().includes(search) || unicode === search) {
        matches.push(`${unicode}\t${label}`);
        if (matches.length === 100) break;
      }
    }
    return matches.join("\n") || "No matching emoji.";
  });

  // Five rows of five pixels, stored as five-bit masks.
  const glyphs = {
    A:[14,17,31,17,17], B:[30,17,30,17,30], C:[15,16,16,16,15], D:[30,17,17,17,30],
    E:[31,16,30,16,31], F:[31,16,30,16,16], G:[15,16,19,17,15], H:[17,17,31,17,17],
    I:[31,4,4,4,31], J:[7,2,2,18,12], K:[17,18,28,18,17], L:[16,16,16,16,31],
    M:[17,27,21,17,17], N:[17,25,21,19,17], O:[14,17,17,17,14], P:[30,17,30,16,16],
    Q:[14,17,21,18,13], R:[30,17,30,18,17], S:[15,16,14,1,30], T:[31,4,4,4,4],
    U:[17,17,17,17,14], V:[17,17,17,10,4], W:[17,17,21,27,17], X:[17,10,4,10,17],
    Y:[17,10,4,4,4], Z:[31,2,4,8,31],
    0:[14,19,21,25,14], 1:[4,12,4,4,14], 2:[14,17,2,4,31], 3:[30,1,14,1,30],
    4:[18,18,31,2,2], 5:[31,16,30,1,30], 6:[14,16,30,17,14], 7:[31,2,4,8,8],
    8:[14,17,14,17,14], 9:[14,17,15,1,14], " ":[0,0,0,0,0], "-":[0,0,14,0,0],
    ".":[0,0,0,0,4], "!":[4,4,4,0,4], "?":[14,17,6,0,4], "_":[0,0,0,0,31],
  };
  add("ascii", [field("input", "ASCII label", "Thor")], ({ input }) => {
    assert(/^[a-z0-9 .!?_-]{1,40}$/i.test(input), "Use 1 to 40 ASCII letters, numbers, spaces or . ! ? _ -.");
    const characters = [...input.toUpperCase()];
    return Array.from({ length: 5 }, (_, row) => characters.map(char =>
      glyphs[char][row].toString(2).padStart(5, "0").replaceAll("0", " ").replaceAll("1", "#"),
    ).join(" ").trimEnd()).join("\n");
  });

  function patch(a, b) {
    assert(a.length + b.length <= 80000, "Diffs support up to 80,000 characters across both inputs.");
    if (a === b) return "No differences.";
    const result = createTwoFilesPatch("Before", "After", a, b, undefined, undefined, { context: 3, timeout: 300, maxEditLength: 2500 });
    assert(result !== undefined, "The inputs differ too much for the diff limit. Compare smaller sections.");
    return result;
  }

  function canonicalJson(value) {
    if (Array.isArray(value)) return value.map(canonicalJson);
    if (value && typeof value === "object") return Object.fromEntries(Object.keys(value).sort().map(key => [key, canonicalJson(value[key])]));
    return value;
  }
  for (const [id, label, first, second, normalize] of [
    ["text-diff", "Text", "alpha\nbeta\ngamma\n", "alpha\nbeta updated\ngamma\n", value => value],
    ["json-diff", "JSON", '{"a":1,"b":[2,3]}', '{"b":[2,4],"a":1}', value => JSON.stringify(canonicalJson(json(value)), null, 2) + "\n"],
  ]) {
    add(id, [area("first", `Before (${label})`, first), area("second", `After (${label})`, second)],
      ({ first, second }) => patch(normalize(first), normalize(second)));
  }

  add("regex", [field("pattern", "RE2 pattern", "order-(\\d+)"), field("flags", "Flags (i, m, s)", "i"),
    input("Order-2048\norder-2049", "Sample text")], ({ pattern, flags, input }) => {
    assert(pattern.length <= 512 && input.length <= 20000, "Use a pattern up to 512 and sample text up to 20,000 characters.");
    assert(/^[ims]*$/.test(flags) && new Set(flags).size === flags.length, "Use each of i, m, s at most once.");
    let bits = 0;
    if (flags.includes("i")) bits |= RE2JS.CASE_INSENSITIVE;
    if (flags.includes("m")) bits |= RE2JS.MULTILINE;
    if (flags.includes("s")) bits |= RE2JS.DOTALL;
    const expression = RE2JS.compile(pattern, bits);
    assert(expression.groupCount() <= 30, "Use up to 30 capture groups.");
    const matcher = expression.matcher(input);
    const results = [];
    while (results.length < 100 && matcher.find()) {
      results.push({ start: matcher.start(), end: matcher.end(), match: matcher.group(),
        groups: Array.from({ length: expression.groupCount() }, (_, i) => matcher.group(i + 1)) });
    }
    return results.length ? JSON.stringify(results, null, 2) + (results.length === 100 ? "\nStopped after 100 matches." : "") : "No matches.";
  });

  add("regex-reference", [field("query", "Filter syntax", "")], ({ query }) => {
    const syntax = [
      [".", "Any character except newline by default"], ["^  $", "Start and end anchors"], ["[abc]  [^abc]", "Allowed and excluded characters"],
      ["\\d  \\w  \\s", "ASCII digit, word character and whitespace"], ["\\p{L}", "Unicode letter"],
      ["a?  a*  a+", "Zero or one, zero or more, and one or more"], ["a{2,4}", "Between two and four repetitions"], ["a+?", "Prefer the shortest match"],
      ["(abc)  (?:abc)", "Capturing and non-capturing groups"], ["a|b", "Alternation"], ["\\b", "Word boundary"],
      ["i  m  s", "Case-insensitive, multiline anchors and dot matches newline"],
      ["RE2 limitations", "Backreferences and lookaround are unsupported."],
    ];
    return syntax.filter(row => row.join(" ").toLowerCase().includes(query.trim().toLowerCase()))
      .map(([token, text]) => `${token.padEnd(20)} ${text}`).join("\n") || "No matching syntax.";
  });
})();
