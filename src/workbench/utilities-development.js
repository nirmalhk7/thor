(function developerTools() {
  "use strict";
  const { add, area, field, choice, assert, integer, number, hex } = thorUtilityCore;
  const { CronExpressionParser } = thorUtilityWeb;

  const git = [
    ["git status --short", "Show changed and untracked files."],
    ["git diff", "Compare the working tree with the index."],
    ["git diff --staged", "Compare the index with HEAD."],
    ["git add -p", "Select changes to stage by hunk."],
    ["git commit -m \"Describe the change\"", "Commit the staged changes."],
    ["git log --oneline --graph --all", "Show commit and branch history."],
    ["git show <commit>", "Inspect a commit and its diff."],
    ["git switch -c <branch>", "Create and switch to a new branch."],
    ["git switch <branch>", "Switch to a branch."],
    ["git fetch --prune", "Update remote-tracking refs and remove stale ones."],
    ["git pull --ff-only", "Update the current branch only by fast-forward."],
    ["git push -u origin <branch>", "Publish a branch and set its upstream."],
    ["git merge <branch>", "Merge another branch into the current branch."],
    ["git rebase <base>", "Replay commits on top of a different base."],
    ["git restore --staged <file>", "Unstage a path while keeping its edits."],
    ["git revert <commit>", "Create a commit that reverses another commit."],
    ["git stash push -u", "Temporarily shelve changes and untracked files."],
    ["git stash pop", "Apply and remove the latest stash when it applies cleanly."],
    ["git blame <file>", "See the commit responsible for each line."],
    ["git bisect start", "Find a regression by marking tested commits good or bad."],
    ["git worktree add <path> <branch>", "Check out a branch in a separate directory."],
  ];
  add("git", [field("query", "Filter commands", "")], ({ query }) =>
    git.filter(row => row.join(" ").toLowerCase().includes(query.trim().toLowerCase()))
      .map(([command, description]) => `${command}\n  ${description}`).join("\n") || "No matching command.");

  add("port", [field("from", "Lowest port", "49152"), field("to", "Highest port", "65535")], ({ from, to }) => {
    const min = integer(from, 1, 65535), max = integer(to, min, 65535);
    return { text: String(min + thorUtilityCore.randomInt(max - min + 1)), detail: "Availability depends on local services." };
  });

  add("cron", [
    field("minute", "Minute (0–59)", "*/15"), field("hour", "Hour (0–23)", "9-17"),
    field("day", "Day of month (1–31)", "*"), field("month", "Month (1–12)", "*"),
    field("weekday", "Day of week (0–7, Sunday is 0 or 7)", "1-5"),
    field("zone", "IANA timezone for preview", "UTC"),
  ], ({ minute, hour, day, month, weekday, zone }) => {
    const fields = [minute, hour, day, month, weekday].map(value => value.trim());
    assert(fields.every(value => /^[a-z0-9*,/-]{1,40}$/i.test(value)), "Use numbers, names, wildcards, ranges, lists or stepping in each field.");
    const expression = fields.join(" ");
    const preview = CronExpressionParser.parse(expression, { tz: zone.trim() });
    return {
      text: expression,
      detail: `Next runs (${zone.trim()}):\n${preview.take(5).map(date => date.toISOString()).join("\n")}\nDay-of-month and weekday restrictions are combined with OR in traditional cron.`,
    };
  });

  function symbolicPermissions(mode) {
    const n = parseInt(mode, 8);
    const bits = [..."rwxrwxrwx"].map((char, index) => n & (1 << (8 - index)) ? char : "-");
    for (const [mask, index, present, absent] of [[0o4000, 2, "s", "S"], [0o2000, 5, "s", "S"], [0o1000, 8, "t", "T"]]) {
      if (n & mask) bits[index] = bits[index] === "x" ? present : absent;
    }
    return bits.join("");
  }

  function octalPermissions(input) {
    if (/^[0-7]{3,4}$/.test(input)) return input.padStart(4, "0");
    assert(/^[r-][w-][xsS-][r-][w-][xsS-][r-][w-][xtT-]$/.test(input), "Enter octal permissions or nine symbolic bits, such as rwxr-x---.");
    let bits = 0;
    for (let i = 0; i < 9; i++) {
      if (/[rwxst]/.test(input[i])) bits |= 1 << (8 - i);
    }
    if (/[sS]/.test(input[2])) bits |= 0o4000;
    if (/[sS]/.test(input[5])) bits |= 0o2000;
    if (/[tT]/.test(input[8])) bits |= 0o1000;
    return bits.toString(8).padStart(4, "0");
  }
  add("chmod", [field("input", "Octal or symbolic permissions", "0750")], ({ input }) => {
    const mode = octalPermissions(input.trim());
    return `Octal: ${mode}\nSymbolic: ${symbolicPermissions(mode)}`;
  });

  function ipv4(text) {
    const parts = text.trim().split(".");
    assert(parts.length === 4 && parts.every(part => /^(?:0|[1-9]\d{0,2})$/.test(part) && Number(part) <= 255),
      "Enter a dotted-decimal IPv4 address with four octets.");
    return parts.reduce((acc, value) => acc * 256 + Number(value), 0);
  }
  const ipv4Text = n => [24, 16, 8, 0].map(shift => (n >>> shift) & 255).join(".");
  const maxIp = 2 ** 32 - 1;
  function cidr(text) {
    const parts = text.trim().split("/");
    assert(parts.length === 2, "Enter an IPv4 address and prefix length, such as 192.0.2.48/28.");
    const address = ipv4(parts[0]);
    const prefix = integer(parts[1], 0, 32);
    const addresses = 2 ** (32 - prefix);
    const start = Math.floor(address / addresses) * addresses;
    const end = start + addresses - 1;
    return { start, end, prefix, addresses };
  }

  add("ip4", [
    choice("format", "Input format", ["Dotted decimal", "Integer", "Hexadecimal", "Binary"]),
    field("input", "IPv4 address", "192.0.2.48"),
  ], ({ input, format }) => {
    const text = input.trim();
    let n;
    if (format === "Dotted decimal") n = ipv4(text);
    else if (format === "Integer") n = integer(text, 0, maxIp);
    else if (format === "Hexadecimal") {
      assert(/^(?:0x)?[0-9a-f]{1,8}$/i.test(text), "Enter up to 8 hexadecimal digits.");
      n = parseInt(text, 16);
    } else {
      const bits = text.replace(/[ .]/g, "");
      assert(/^[01]{1,32}$/.test(bits), "Enter up to 32 binary digits.");
      n = parseInt(bits, 2);
    }
    return `Dotted decimal: ${ipv4Text(n)}\nInteger: ${n}\nHexadecimal: 0x${n.toString(16).padStart(8, "0")}\nBinary: ${n.toString(2).padStart(32, "0").match(/.{8}/g).join(".")}`;
  });

  add("subnet", [field("input", "Address and prefix (CIDR)", "192.0.2.48/28")], ({ input }) => {
    const { start, end, prefix, addresses } = cidr(input);
    const pointToPoint = prefix >= 31;
    const first = pointToPoint ? start : start + 1, last = pointToPoint ? end : end - 1;
    return `Network: ${ipv4Text(start)}/${prefix}\nMask: ${ipv4Text(maxIp - addresses + 1)}\nBroadcast: ${pointToPoint ? "—" : ipv4Text(end)}\nHost range: ${ipv4Text(first)} – ${ipv4Text(last)}\nUsable hosts: ${last - first + 1}\nTotal addresses: ${addresses}`;
  });
  add("ip-range", [
    choice("mode", "Range format", ["CIDR", "Start and end"]),
    field("input", "CIDR or first address", "192.0.2.48/30"), field("end", "Last address", "192.0.2.50"),
  ], ({ mode, input, end }) => {
    const range = mode === "CIDR" ? cidr(input) : { start: ipv4(input), end: ipv4(end) };
    const length = range.end - range.start + 1;
    assert(length >= 1 && length <= 1024, "Enter an ascending range of 1 to 1,024 addresses.");
    return Array.from({ length }, (_, i) => ipv4Text(range.start + i)).join("\n");
  }, { end: ["Start and end"] });

  add("mac", [field("prefix", "Hex prefix of up to five bytes (optional)"), field("count", "Quantity", "1")],
    ({ prefix, count }) => {
      const clean = prefix.trim().replace(/[:.-]/g, "");
      assert(/^(?:[a-f0-9]{2}){0,5}$/i.test(clean), "Enter up to five full hexadecimal bytes.");
      const bytes = clean.match(/.{2}/g)?.map(byte => parseInt(byte, 16)) ?? [];
      return Array.from({ length: integer(count, 1, 100) }, () => {
        const address = crypto.getRandomValues(new Uint8Array(6));
        if (bytes.length) address.set(bytes);
        else address[0] = (address[0] | 2) & 254;
        return hex(address).match(/.{2}/g).join(":");
      }).join("\n");
    });

  add("ula", [field("subnet", "Subnet identifier (hex)", "0")], ({ subnet }) => {
    assert(/^[a-f0-9]{1,4}$/i.test(subnet.trim()), "Enter one to four hexadecimal digits.");
    const global = hex(crypto.getRandomValues(new Uint8Array(5)));
    const prefix = `fd${global.slice(0, 2)}:${global.slice(2, 6)}:${global.slice(6)}`;
    return `Site prefix: ${prefix}::/48\nSubnet prefix: ${prefix}:${parseInt(subnet, 16).toString(16)}::/64`;
  });

  function isoDate(text) {
    const parts = /^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,3}))?(Z|[+-]\d{2}:\d{2}))?$/.exec(text);
    assert(parts, "Use YYYY-MM-DD or an ISO 8601 date and time with an explicit offset.");
    const [, year, month, day, hour, minute, second] = parts;
    const midnight = new Date(`${year}-${month}-${day}T00:00:00Z`);
    assert(midnight.getUTCMonth() + 1 === Number(month) && midnight.getUTCDate() === Number(day),
      "Enter a real calendar date.");
    assert(!hour || (Number(hour) <= 23 && Number(minute) <= 59 && Number(second) <= 59), "Enter a valid clock time.");
    return new Date(text);
  }

  add("date", [choice("format", "Input format", ["ISO 8601", "Unix seconds", "Unix milliseconds"]),
    field("input", "Date or timestamp", "2024-03-28T07:30:00-04:00"),
    field("zone", "IANA display timezone", "UTC"),
  ], ({ input, format, zone }) => {
    const text = input.trim();
    const date = format === "ISO 8601" ? isoDate(text) :
      format === "Unix seconds" ? new Date(number(text) * 1000) : new Date(integer(text, -8640000000000000, 8640000000000000));
    assert(Number.isFinite(date.getTime()), "Enter a timestamp within the supported range.");
    const local = new Intl.DateTimeFormat("en-GB", { dateStyle: "full", timeStyle: "long", timeZone: zone.trim() }).format(date);
    return `UTC: ${date.toISOString()}\nUnix seconds: ${date.getTime() / 1000}\nUnix milliseconds: ${date.getTime()}\n${zone.trim()}: ${local}`;
  });

  function durations(text) {
    const entries = text.trim().split(/[,\s]+/);
    assert(entries.length >= 2 && entries.length <= 10000, "Enter 2 to 10,000 durations, separated by spaces, commas or newlines.");
    const values = entries.map(number).sort((a, b) => a - b);
    assert(values[0] >= 0 && values.at(-1) <= 1e12, "Durations must be non-negative and no greater than 10¹².");
    return values;
  }
  const round = n => new Intl.NumberFormat("en", { maximumSignificantDigits: 8, useGrouping: false }).format(n);
  add("benchmark", [
    area("before", "Baseline durations (ms)", "18, 19, 22, 20, 24"),
    area("after", "Candidate durations (ms)", "14, 17, 17, 18, 19"),
  ], ({ before, after }) => {
    function summary(label, data) {
      const values = durations(data);
      const mid = Math.floor(values.length / 2);
      const median = values.length % 2 ? values[mid] : (values[mid - 1] + values[mid]) / 2;
      const mean = values.reduce((a, b) => a + b, 0) / values.length;
      const p95 = values[Math.ceil(values.length * .95) - 1];
      return { label, median, mean, p95, n: values.length };
    }
    const a = summary("Baseline", before), b = summary("Candidate", after);
    const details = [a, b].map(({ label, n, median, mean, p95 }) =>
      `${label} (${n} samples): median ${round(median)} ms, mean ${round(mean)} ms, p95 ${round(p95)} ms`);
    const change = a.median ? `${round((b.median / a.median - 1) * 100)}%` : "undefined for zero baseline";
    return `${details.join("\n")}\nMedian change: ${change}`;
  });

  add("eta", [field("complete", "Completed units", "40"), field("total", "Total units", "100"),
    field("elapsed", "Elapsed seconds", "60")], ({ complete, total, elapsed }) => {
    const a = number(complete), b = number(total), t = number(elapsed);
    assert(a > 0 && b >= a && t > 0, "Use positive progress and time, with completed units at most the total.");
    const remaining = ((b - a) / a) * t;
    assert(Number.isFinite(remaining), "The time estimate exceeds the number range.");
    return `Rate: ${round(a / t)} units/sec\nRemaining: ${round(remaining)} sec\nTotal estimate: ${round(t + remaining)} sec`;
  });

  add("percentage", [
    choice("mode", "Calculation", ["Percent of a value", "Part of a whole", "Percent change"]),
    field("a", "Percentage, part, or starting value", "15"),
    field("b", "Whole or ending value", "240"),
  ], ({ mode, a, b }) => {
    const left = number(a), right = number(b);
    const result = mode === "Percent of a value" ? left / 100 * right :
      mode === "Part of a whole" ? left / right * 100 : (right - left) / Math.abs(left) * 100;
    assert(Number.isFinite(result), "The calculation requires a nonzero denominator and a finite result.");
    return round(result) + (mode === "Percent of a value" ? "" : "%");
  });

  const infix = { "+": [1, (a, b) => a + b], "-": [1, (a, b) => a - b],
    "*": [2, (a, b) => a * b], "/": [2, (a, b) => a / b], "%": [2, (a, b) => a % b],
    "^": [4, (a, b) => a ** b],
  };
  const unary = { sqrt: Math.sqrt, abs: Math.abs, log: Math.log, log10: Math.log10,
    sin: Math.sin, cos: Math.cos, tan: Math.tan, floor: Math.floor, ceil: Math.ceil, round: Math.round,
  };
  add("math", [field("input", "Expression", "sqrt(144) + 3 * 2^3")], ({ input }) => {
    assert(input.trim() && input.length <= 1024, "Enter an arithmetic expression up to 1,024 characters.");
    const tokens = input.match(/\d+(?:\.\d*)?(?:e[+-]?\d+)?|\.\d+(?:e[+-]?\d+)?|[a-z]\w*|[^\s]/gi);
    let cursor = 0;
    const tokenNumber = /^(?:\d|\.\d)/;
    function expression(minimum, depth) {
      assert(depth <= 60, "Expression is too deeply nested.");
      const token = tokens[cursor++];
      let value;
      if (token === "-" || token === "+") value = (token === "-" ? -1 : 1) * expression(3, depth + 1);
      else if (tokenNumber.test(token ?? "")) value = number(token);
      else if (token === "pi" || token === "e") value = token === "pi" ? Math.PI : Math.E;
      else if (token === "(" || Object.hasOwn(unary, token)) {
        if (token !== "(") assert(tokens[cursor++] === "(", "A function takes a parenthesized argument.");
        value = expression(1, depth + 1);
        assert(tokens[cursor++] === ")", "Expected a closing parenthesis.");
        if (token !== "(") value = unary[token](value);
      } else throw new Error("Expected a number, parenthesis or supported function.");
      while (Object.hasOwn(infix, tokens[cursor]) && infix[tokens[cursor]][0] >= minimum) {
        const op = tokens[cursor++];
        const [precedence, operation] = infix[op];
        value = operation(value, expression(precedence + (op === "^" ? 0 : 1), depth + 1));
        assert(Number.isFinite(value), "The expression produced a nonfinite value.");
      }
      return value;
    }
    const result = expression(1, 0);
    assert(cursor === tokens.length && Number.isFinite(result), "Enter a complete expression with a finite result.");
    return String(result);
  });

  const symbols = [[1000,"M"],[900,"CM"],[500,"D"],[400,"CD"],[100,"C"],[90,"XC"],[50,"L"],
    [40,"XL"],[10,"X"],[9,"IX"],[5,"V"],[4,"IV"],[1,"I"]];
  function roman(n) {
    return symbols.map(([value, char]) => {
      const copies = Math.floor(n / value);
      n %= value;
      return char.repeat(copies);
    }).join("");
  }
  add("roman", [choice("mode", "Operation", ["Integer to Roman", "Roman to integer"]),
    field("input", "Integer or Roman numeral", "2026")], ({ mode, input }) => {
    if (mode === "Integer to Roman") return roman(integer(input.trim(), 1, 3999));
    const text = input.trim().toUpperCase();
    assert(/^[MDCLXVI]{1,15}$/.test(text), "Enter a Roman numeral between I and MMMCMXCIX.");
    let remaining = text, total = 0;
    for (const [value, char] of symbols) {
      while (remaining.startsWith(char)) {
        remaining = remaining.slice(char.length);
        total += value;
      }
    }
    assert(!remaining && total <= 3999 && roman(total) === text, "Enter a canonical Roman numeral.");
    return String(total);
  });
})();
(function extra() {
  "use strict";
  const { add, field, choice, assert, utf8Text } = thorUtilityCore;

  function csvRecords(text, visit) {
    let cells = [], buffer = "", quoted = false, closed = false;
    function finishField() {
      if (cells.length < 3) cells.push(buffer);
      buffer = "";
      closed = false;
    }
    function finishRow() {
      finishField();
      if (cells.some(Boolean)) visit(cells);
      cells = [];
    }
    for (let i = 0; i < text.length; i++) {
      const ch = text[i];
      if (quoted) {
        if (ch !== '"') {
          if (cells.length < 3) buffer += ch;
        } else if (text[i + 1] === '"') {
          if (cells.length < 3) buffer += '"';
          i++;
        } else {
          quoted = false;
          closed = true;
        }
      } else if (ch === ",") finishField();
      else if (ch === "\r" || ch === "\n") {
        if (ch === "\r" && text[i + 1] === "\n") i++;
        finishRow();
      } else if (ch === '"' && !buffer && !closed) quoted = true;
      else {
        assert(!closed && ch !== '"', "The assignment CSV contains a malformed quoted field.");
        if (cells.length < 3) buffer += ch;
      }
    }
    assert(!quoted, "The assignment CSV contains an unclosed quoted field.");
    if (cells.length || buffer || closed) finishRow();
  }

  add("mac-lookup", [field("input", "Address or prefix", "00:00:5E:00:01:00")], async ({ input }, file) => {
    assert(file, "Choose a local IEEE MA-L, MA-M, or MA-S assignment CSV.");
    const address = input.trim().replace(/[:.-]/g, "").toUpperCase();
    assert(/^[0-9A-F]{6,12}$/.test(address), "Enter a six-byte MAC address or a hexadecimal prefix of at least six digits.");
    const registry = utf8Text.decode(await file.arrayBuffer()).replace(/^\uFEFF/, "");
    let match;
    let rows = 0;
    csvRecords(registry, ([type, assignment, organization]) => {
      if (++rows === 1) {
        assert(type === "Registry" && assignment === "Assignment" && organization === "Organization Name",
          "Choose an IEEE assignment CSV with Registry, Assignment and Organization Name columns.");
        return;
      }
      const prefix = assignment?.toUpperCase();
      if (/^[0-9A-F]{6,9}$/.test(prefix) && address.startsWith(prefix) && (!match || prefix.length > match.prefix.length)) {
        match = { type, prefix, organization };
      }
    });
    assert(rows > 1, "The assignment CSV contains no records.");
    return match ? `${match.organization}\nPrefix: ${match.prefix}\nRegistry: ${match.type}` : "No matching prefix in this file.";
  }, { file: true, fileLimit: 12 * 1024 * 1024, accept: ".csv,text/csv" });

  let started = null;
  let elapsed = 0;
  const laps = [];
  add("stopwatch", [choice("mode", "Action", ["Start or pause", "Mark lap", "Read time", "Reset"])], ({ mode }) => {
    const now = performance.now();
    const total = elapsed + (started === null ? 0 : now - started);
    if (mode === "Start or pause") {
      if (started === null) started = now;
      else {
        elapsed = total;
        started = null;
      }
    } else if (mode === "Mark lap") {
      assert(started !== null && laps.length < 100, "Start the stopwatch. Reset after 100 laps.");
      laps.push(total);
    } else if (mode === "Reset") {
      started = null;
      elapsed = 0;
      laps.length = 0;
    }
    const time = n => `${(n / 1000).toFixed(3)} s`;
    const splits = laps.map((lap, i) => `Lap ${i + 1}: ${time(lap - (laps[i - 1] ?? 0))} · total ${time(lap)}`);
    return [`${started === null ? "Paused" : "Running"} · ${time(mode === "Reset" ? 0 : total)}`, ...splits].join("\n");
  });
})();
