# IT Tools coverage in Thor

The inventory compares the [live IT Tools site](https://it-tools.tech/) with its [official registry at d505845f918e946ec300af7b36efc107e2f66e9e](https://github.com/CorentinTh/it-tools/blob/d505845f918e946ec300af7b36efc107e2f66e9e/src/tools/index.ts). On 2026-11-30 the live page advertised `index-61effc08.js`. The route cross-check uses the tool metadata contained in that deployment asset. Application routes are outside the inventory. Rows use the official tool directory; live aliases are noted when they differ.

Open **Toolbox** with **⌘⇧K** and search for a task, or choose **Developer utilities**. All inputs and outputs live in the current workbench document and disappear when it reloads or closes. Copy and Download are explicit actions. Tests serve the same embedded assets with Thor’s production Content Security Policy. Each local catalog entry has a sample or input requirement test. Representative conversions also have invalid-input and round-trip tests in [the Chromium suite](../tests/test_utility_workbench_ui.py). Native routing and result continuity are covered by [the packaged smoke driver](../.github/thor-smoke/drive.swift).

The implementations are original to Thor. The bundled dependencies and data are pinned in [the build manifest](../scripts/utility-deps/package-lock.json) and attributed in [the third-party notices](../src/workbench/utilities-vendor-LICENSES.txt). To rebuild, run `npm ci --ignore-scripts` and `node build.mjs` from `scripts/utility-deps`.

| Upstream utility | Status | Thor workflow or scope |
| --- | --- | --- |
| `ascii-text-drawer` | Implemented with tests | `/utilities#ascii`. Banners use Thor’s original five-row ASCII font. |
| `base64-file-converter` | Implemented with tests | `/utilities#base64`. Both directions, including a local binary download. |
| `base64-string-converter` | Implemented with tests | `/utilities#base64`. UTF-8 and standard or URL-safe Base64 decoding. |
| `basic-auth-generator` | Implemented with tests | `/utilities#basic-auth`. UTF-8 credentials and header output. |
| `bcrypt` | Implemented with tests | `/utilities#bcrypt`. Hash and verify, work factors 4–12. |
| `benchmark-builder` | Implemented with tests | `/utilities#benchmark`. Compare supplied measurements with median, mean, p95 and percent change. |
| `bip39-generator` | Implemented with tests | `/utilities#bip39`. Generate or validate English BIP39 phrases. |
| `camera-recorder` | Non-SWE / excluded | Excluded. General camera recording lies outside the developer Toolbox. |
| `case-converter` | Implemented with tests | `/utilities#case`. Common identifier and prose case styles. |
| `chmod-calculator` | Implemented with tests | `/utilities#chmod`. Octal modes, symbolic bits and special permission bits. |
| `chronometer` | Implemented with tests | `/utilities#stopwatch`. Monotonic elapsed time, pause, reset and laps. |
| `color-converter` | Implemented with tests | `/utilities#color`. CSS input, HEX, RGB, HSL and OKLCH output. |
| `crontab-generator` | Implemented with tests | `/utilities#cron`. Five crontab fields and next-run preview. |
| `date-time-converter` | Implemented with tests | `/utilities#date`. Live route date-converter. ISO 8601, Unix time and IANA display timezone. |
| `device-information` | Implemented with tests | `/utilities#device`. Inspect the current runtime’s exposed platform and display values. |
| `docker-run-to-docker-compose-converter` | Implemented with tests | `/utilities#compose`. Common literal run flags and exec-form commands. Unsupported flags receive an explicit error. |
| `email-normalizer` | Implemented with tests | `/utilities#email`. Conservative normalization plus explicit consumer Gmail aliases. |
| `emoji-picker` | Implemented with tests | `/utilities#emoji`. English Unicode names from bundled Emojibase data. |
| `encryption` | Implemented with tests | `/utilities#encryption`. PBKDF2 and AES-GCM in a versioned Thor envelope. |
| `eta-calculator` | Implemented with tests | `/utilities#eta`. Estimated completion time and rate from observed progress. |
| `git-memo` | Implemented with tests | `/utilities#git`. Searchable command reference. |
| `hash-text` | Implemented with tests | `/utilities#hash`. SHA-1, SHA-2, SHA-3, Keccak-256 and MD5 digests. |
| `hmac-generator` | Implemented with tests | `/utilities#hmac`. SHA-1 and SHA-2 with three output encodings. |
| `html-entities` | Implemented with tests | `/utilities#entities`. Named and numeric references, strict decoding. |
| `html-wysiwyg-editor` | Implemented with tests | `/utilities#html-editor`. Rich text and source editing for safe document tags. |
| `http-status-codes` | Implemented with tests | `/utilities#http`. Search codes and reason phrases. |
| `iban-validator-and-parser` | Non-SWE / excluded | Excluded. Banking identifier validation lies outside general software-engineering workflows. |
| `integer-base-converter` | Implemented with tests | `/utilities#radix`. Live route base-converter. Arbitrary-precision bases 2–36. |
| `ipv4-address-converter` | Implemented with tests | `/utilities#ip4`. Dotted decimal, integer, hex and binary. |
| `ipv4-range-expander` | Implemented with tests | `/utilities#ip-range`. CIDR or start/end expansion, up to 1,024 offline addresses. |
| `ipv4-subnet-calculator` | Implemented with tests | `/utilities#subnet`. Network, mask, broadcast and host range, including /31 and /32. |
| `ipv6-ula-generator` | Implemented with tests | `/utilities#ula`. Random local /48 and a selectable /64 subnet. |
| `json-diff` | Implemented with tests | `/utilities#json-diff`. Canonical object keys and a bounded unified diff. |
| `json-minify` | Implemented with tests | `/utilities#json`. Minified JSON output. |
| `json-to-csv` | Implemented with tests | `/utilities#csv`. Record arrays, union of keys, quoting and spreadsheet formula escaping. |
| `json-to-toml` | Implemented with tests | `/utilities#json`. TOML output from a compatible JSON object. |
| `json-to-xml` | Implemented with tests | `/utilities#xml`. JSON object or ordered JSON tree to XML. |
| `json-to-yaml-converter` | Implemented with tests | `/utilities#json`. YAML output from bounded JSON. |
| `json-viewer` | Implemented with tests | `/utilities#json`. Live route json-prettify. Validated, indented JSON with copy. |
| `jwt-parser` | Already equivalent | Already equivalent. The native Toolbox opens Thor’s existing JWT inspector for local claims and expiration. |
| `keycode-info` | Implemented with tests | `/utilities#keyboard`. Key, code, legacy numeric code, location and modifiers. |
| `list-converter` | Implemented with tests | `/utilities#lists`. Delimiter conversion, trimming, deduplication and sorting. |
| `lorem-ipsum-generator` | Implemented with tests | `/utilities#lorem`. Selectable paragraph count for UI fixtures. |
| `mac-address-generator` | Implemented with tests | `/utilities#mac`. Random local-unicast MAC addresses or specified prefixes. |
| `mac-address-lookup` | Implemented with tests | `/utilities#mac-lookup`. Longest-prefix lookup in a user-selected official IEEE CSV. |
| `markdown-to-html` | Implemented with tests | `/utilities#markdown`. CommonMark and GFM conversion to inert HTML source. |
| `math-evaluator` | Implemented with tests | `/utilities#math`. Bounded arithmetic, constants and common numeric functions. |
| `meta-tag-generator` | Implemented with tests | `/utilities#meta`. Live route og-meta-generator. Escaped Open Graph, canonical and Twitter card markup. |
| `mime-types` | Implemented with tests | `/utilities#mime`. Offline lookups for a media type or extension. |
| `numeronym-generator` | Implemented with tests | `/utilities#numeronym`. Unicode-aware interior character counts. |
| `otp-code-generator-and-validator` | Implemented with tests | `/utilities#otp`. Live route otp-generator. RFC 6238 local TOTP generation and validation. |
| `password-strength-analyser` | Implemented with tests | `/utilities#password`. Local zxcvbn strength and guess estimates. |
| `pdf-signature-checker` | Implemented with tests | `/utilities#pdf`. Verify detached CMS against covered PDF bytes and inspect certificates. Trust, revocation and document change permissions require separate verification. |
| `percentage-calculator` | Implemented with tests | `/utilities#percentage`. Percentage of a value, portion and relative change. |
| `phone-parser-and-formatter` | Non-SWE / excluded | Excluded. General telephone-number formatting lies outside the developer Toolbox. |
| `qr-code-generator` | Implemented with tests | `/utilities#qr`. Live route qrcode-generator. Text and URL to downloadable PNG. |
| `random-port-generator` | Implemented with tests | `/utilities#port`. Cryptographically random port in a selected numerical range. |
| `regex-memo` | Implemented with tests | `/utilities#regex-reference`. Searchable reference for the RE2 tester dialect. |
| `regex-tester` | Implemented with tests | `/utilities#regex`. Bounded RE2 matching and capture groups. |
| `roman-numeral-converter` | Implemented with tests | `/utilities#roman`. Bidirectional conversion of canonical numerals. |
| `rsa-key-pair-generator` | Implemented with tests | `/utilities#rsa`. RSA public and private PEM for local development. |
| `safelink-decoder` | Implemented with tests | `/utilities#safe-links`. Extract the HTTP(S) destination of a Microsoft Safe Links URL locally. |
| `slugify-string` | Implemented with tests | `/utilities#slug`. Unicode-aware title-to-slug conversion. |
| `sql-prettify` | Implemented with tests | `/utilities#sql`. SQL formatting with a selected dialect. |
| `string-obfuscator` | Implemented with tests | `/utilities#mask`. Configurable visible prefix and suffix. |
| `svg-placeholder-generator` | Implemented with tests | `/utilities#svg`. Safe SVG source with configurable dimensions, label and colors. |
| `temperature-converter` | Non-SWE / excluded | Excluded. Physical-unit conversion lies outside the developer Toolbox. |
| `text-diff` | Implemented with tests | `/utilities#text-diff`. Unified line diff with work and output bounds. |
| `text-statistics` | Implemented with tests | `/utilities#statistics`. Counts for graphemes, words, lines, UTF-8 bytes and code points. |
| `text-to-binary` | Implemented with tests | `/utilities#binary`. Bidirectional UTF-8 bytes with validation. |
| `text-to-nato-alphabet` | Implemented with tests | `/utilities#nato`. Phonetic spelling for Latin letters. |
| `text-to-unicode` | Implemented with tests | `/utilities#unicode`. Convert to and from Unicode scalar values. |
| `token-generator` | Implemented with tests | `/utilities#token`. Random Base64url and hex bytes and configurable character groups. |
| `toml-to-json` | Implemented with tests | `/utilities#toml`. JSON output, with TOML dates made explicit as strings. |
| `toml-to-yaml` | Implemented with tests | `/utilities#toml`. YAML output, with TOML dates made explicit as strings. |
| `ulid-generator` | Implemented with tests | `/utilities#ulid`. Timestamp and cryptographic entropy in Crockford Base32. |
| `url-encoder` | Implemented with tests | `/utilities#url-encoding`. URL component encoding and strict decoding. |
| `url-parser` | Implemented with tests | `/utilities#url`. URL components and ordered query parameters. |
| `user-agent-parser` | Implemented with tests | `/utilities#user-agent`. Offline User-Agent browser, OS, platform and engine identification. |
| `uuid-generator` | Implemented with tests | `/utilities#uuid`. Random and timestamped UUIDs. |
| `wifi-qr-code-generator` | Implemented with tests | `/utilities#qr`. Live route wifi-qrcode-generator. Wi-Fi network configuration to PNG. |
| `xml-formatter` | Implemented with tests | `/utilities#xml`. Bounded formatter that preserves mixed content. |
| `xml-to-json` | Implemented with tests | `/utilities#xml`. JSON tree with ordered children, attributes, and CDATA. |
| `yaml-to-json-converter` | Implemented with tests | `/utilities#yaml`. YAML 1.2 core schema to JSON. |
| `yaml-to-toml` | Implemented with tests | `/utilities#yaml`. Compatible YAML mappings to TOML. |
| `yaml-viewer` | Implemented with tests | `/utilities#yaml`. Live route yaml-prettify. Validated and formatted YAML. |
