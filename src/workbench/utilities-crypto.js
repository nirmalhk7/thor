(function cryptoTools() {
  "use strict";
  const { add, area, choice, field, assert, integer, json, utf8, utf8Text, hex, base64, unbase64, randomInt } = thorUtilityCore;
  const lib = thorUtilityCrypto;
  const passwordField = (label = "Password") => field("password", label, "", { type: "password" });
  const randomBytes = size => crypto.getRandomValues(new Uint8Array(size));
  const b64url = bytes => base64(bytes).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
  const hashAlgorithms = ["SHA-256", "SHA-384", "SHA-512", "SHA-1"];
  const extraDigests = {
    "MD5": lib.md5, "SHA3-224": lib.sha3_224, "SHA3-256": lib.sha3_256,
    "SHA3-384": lib.sha3_384, "SHA3-512": lib.sha3_512, "Keccak-256": lib.keccak_256,
  };

  add("token", [
    choice("style", "Alphabet", ["Base64url", "Hex", "Alphanumeric", "Printable symbols and letters", "Digits"]),
    field("count", "Bytes or characters", "32"),
  ], ({ count, style }) => {
    const size = integer(count, 1, 1024);
    if (style === "Base64url") return b64url(randomBytes(size));
    if (style === "Hex") return hex(randomBytes(size));
    const alphabets = {
      "Alphanumeric": "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
      "Digits": "0123456789",
      "Printable symbols and letters": Array.from({ length: 94 }, (_, i) => String.fromCharCode(i + 33)).join(""),
    };
    const alphabet = alphabets[style];
    return Array.from({ length: size }, () => alphabet[randomInt(alphabet.length)]).join("");
  });

  const digestOutput = choice("format", "Output", ["Hex", "Base64", "Base64url"]);
  const encodeDigest = (bytes, format) => format === "Hex" ? hex(bytes) : format === "Base64" ? base64(bytes) : b64url(bytes);
  add("hash", [choice("algorithm", "Digest", [...hashAlgorithms, ...Object.keys(extraDigests)]),
    digestOutput, area("input", "Message", "hello")], async ({ algorithm, format, input }) => {
    const bytes = utf8.encode(input);
    const digest = Object.hasOwn(extraDigests, algorithm) ? extraDigests[algorithm](bytes) : new Uint8Array(await crypto.subtle.digest(algorithm, bytes));
    return encodeDigest(digest, format);
  });

  async function hmac(algorithm, secret, data) {
    assert(secret.length, "Enter a nonempty secret.");
    const key = await crypto.subtle.importKey("raw", secret, { name: "HMAC", hash: algorithm }, false, ["sign"]);
    return new Uint8Array(await crypto.subtle.sign("HMAC", key, data));
  }

  add("hmac", [choice("algorithm", "Digest", hashAlgorithms), digestOutput, passwordField("Shared key (UTF-8)"),
    area("input", "Message", "hello")], async ({ algorithm, format, password, input }) =>
    encodeDigest(await hmac(algorithm, utf8.encode(password), utf8.encode(input)), format));

  add("bcrypt", [
    choice("mode", "Operation", ["Hash", "Verify"]), passwordField(),
    field("cost", "Work factor", "10"), field("hash", "Stored bcrypt hash"),
  ], async ({ mode, password, cost, hash }) => {
    assert(!lib.bcrypt.truncates(password), "bcrypt supports up to 72 UTF-8 bytes.");
    if (mode === "Hash") {
      assert(password.length, "Enter a password to hash.");
      return lib.bcrypt.hash(password, integer(cost, 4, 12));
    }
    assert(/^\$2[aby]\$\d{2}\$[./A-Za-z0-9]{53}$/.test(hash), "Enter a valid bcrypt hash.");
    integer(hash.slice(4, 6), 4, 12);
    return await lib.bcrypt.compare(password, hash) ? "Password matches." : "Password does not match.";
  }, { cost: ["Hash"], hash: ["Verify"] });

  let passwordConfigured = false;
  add("password", [passwordField()], ({ password }) => {
    assert(password.length >= 1 && password.length <= 128, "Enter 1 to 128 characters.");
    if (!passwordConfigured) {
      lib.zxcvbnOptions.setOptions({
        graphs: thorUtilityPassword.adjacencyGraphs,
        dictionary: thorUtilityPassword.dictionary,
      });
      passwordConfigured = true;
    }
    const { score, guessesLog10, sequence } = lib.zxcvbn(password);
    return `Strength: ${score} / 4\nEstimated guess count: 10^${guessesLog10.toFixed(1)}\nPatterns: ${[...new Set(sequence.map(match => match.pattern))].join(", ")}`;
  });

  function uuid(version) {
    const bytes = randomBytes(16);
    if (version === "v7") {
      let now = BigInt(Date.now());
      for (let i = 5; i >= 0; i--) {
        bytes[i] = Number(now & 255n);
        now >>= 8n;
      }
    }
    bytes[6] = (bytes[6] & 15) | (version === "v7" ? 0x70 : 0x40);
    bytes[8] = (bytes[8] & 63) | 0x80;
    const text = hex(bytes);
    return `${text.slice(0, 8)}-${text.slice(8, 12)}-${text.slice(12, 16)}-${text.slice(16, 20)}-${text.slice(20)}`;
  }
  add("uuid", [choice("version", "Version", ["v4", "v7"]), field("count", "Quantity", "1")],
    ({ version, count }) => Array.from({ length: integer(count, 1, 100) }, () => uuid(version)).join("\n"));

  const crockford = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
  function ulid(now) {
    let n = randomBytes(10).reduce((id, byte) => id << 8n | BigInt(byte), BigInt(now));
    let text = "";
    for (let i = 0; i < 26; i++) {
      text = crockford[Number(n & 31n)] + text;
      n >>= 5n;
    }
    return text;
  }
  add("ulid", [field("count", "Quantity", "1")], ({ count }) =>
    Array.from({ length: integer(count, 1, 100) }, () => ulid(Date.now())).join("\n"));

  async function aesKey(passphrase, salt, usage) {
    assert(passphrase.length >= 12 && passphrase.length <= 1024, "Enter a passphrase of 12 to 1,024 characters.");
    const material = await crypto.subtle.importKey("raw", utf8.encode(passphrase), "PBKDF2", false, ["deriveKey"]);
    return crypto.subtle.deriveKey({ name: "PBKDF2", salt, iterations: 600000, hash: "SHA-256" },
      material, { name: "AES-GCM", length: 256 }, false, [usage]);
  }

  add("encryption", [choice("mode", "Operation", ["Encrypt", "Decrypt"]),
    passwordField("Passphrase"), area("input", "Plaintext or Thor AES-GCM envelope")],
  async ({ mode, password, input }) => {
    if (mode === "Encrypt") {
      const message = utf8.encode(input);
      assert(message.length <= 180000, "Encryption supports up to 180,000 UTF-8 bytes.");
      const salt = randomBytes(16);
      const iv = randomBytes(12);
      const key = await aesKey(password, salt, "encrypt");
      const cipher = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, message);
      return JSON.stringify({ version: 1, salt: b64url(salt), iv: b64url(iv), ciphertext: b64url(new Uint8Array(cipher)) }, null, 2);
    }
    const envelope = json(input);
    assert(envelope?.version === 1 && [envelope.salt, envelope.iv, envelope.ciphertext].every(value => typeof value === "string"),
      "Enter a Thor AES-GCM envelope with version 1.");
    const salt = unbase64(envelope.salt);
    const iv = unbase64(envelope.iv);
    const cipher = unbase64(envelope.ciphertext);
    assert(salt.length === 16 && iv.length === 12 && cipher.length >= 16, "Invalid AES-GCM envelope sizes.");
    const key = await aesKey(password, salt, "decrypt");
    try {
      const plain = await crypto.subtle.decrypt({ name: "AES-GCM", iv }, key, cipher);
      return utf8Text.decode(plain);
    } catch {
      throw new Error("The envelope could not be authenticated with this passphrase.");
    }
  });

  function pem(type, data) {
    const lines = base64(new Uint8Array(data)).match(/.{1,64}/g).join("\n");
    return `-----BEGIN ${type}-----\n${lines}\n-----END ${type}-----`;
  }

  add("rsa", [choice("bits", "Key size", ["2048", "3072", "4096"])], async ({ bits }) => {
    const pair = await crypto.subtle.generateKey({
      name: "RSASSA-PKCS1-v1_5", modulusLength: Number(bits),
      publicExponent: new Uint8Array([1, 0, 1]), hash: "SHA-256",
    }, true, ["sign", "verify"]);
    const [publicKey, privateKey] = await Promise.all([
      crypto.subtle.exportKey("spki", pair.publicKey), crypto.subtle.exportKey("pkcs8", pair.privateKey),
    ]);
    return `${pem("PUBLIC KEY", publicKey)}\n\n${pem("PRIVATE KEY", privateKey)}`;
  });

  add("basic-auth", [field("user", "Username", "demo"), passwordField()], ({ user, password }) => {
    assert(user && !/[:\x00-\x1f\x7f]/.test(user) && !/[\x00-\x1f\x7f]/.test(password),
      "Use a username without colons and credentials without control characters.");
    return `Authorization: Basic ${base64(utf8.encode(`${user}:${password}`))}`;
  });

  function decodeBase32(secret) {
    const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    const normalized = secret.toUpperCase().replace(/[\t\r\n ]/g, "");
    const clean = normalized.replace(/=+$/, "");
    assert(/^[A-Z2-7]{2,256}$/.test(clean) && [0, 2, 4, 5, 7].includes(clean.length % 8) &&
      (!normalized.includes("=") || normalized.length % 8 === 0), "Enter a valid Base32 shared key.");
    const result = [];
    let buffer = 0;
    let bits = 0;
    for (const char of clean) {
      buffer = (buffer << 5) | alphabet.indexOf(char);
      bits += 5;
      if (bits >= 8) {
        bits -= 8;
        result.push((buffer >>> bits) & 255);
      }
    }
    assert((buffer & ((1 << bits) - 1)) === 0, "Invalid Base32 padding bits.");
    return new Uint8Array(result);
  }

  add("otp", [
    choice("mode", "Operation", ["Generate", "Validate"]), passwordField("Shared key (Base32)"),
    choice("algorithm", "HMAC digest", ["SHA-1", "SHA-256", "SHA-512"]),
    choice("digits", "Digits", ["6", "8"]), field("step", "Period in seconds", "30"),
    field("time", "Unix seconds (blank for now)"), field("code", "Code to validate"),
  ], async ({ mode, password, algorithm, digits, step, time, code }) => {
    const period = integer(step, 15, 300);
    const epoch = time.trim() ? integer(time, 0, 8640000000000) : Math.floor(Date.now() / 1000);
    const counter = Math.floor(epoch / period);
    const message = new Uint8Array(8);
    new DataView(message.buffer).setBigUint64(0, BigInt(counter));
    const mac = await hmac(algorithm, decodeBase32(password), message);
    const offset = mac.at(-1) & 15;
    const value = new DataView(mac.buffer).getUint32(offset) & 0x7fffffff;
    const token = String(value % 10 ** Number(digits)).padStart(Number(digits), "0");
    if (mode === "Validate") {
      assert(/^\d+$/.test(code) && code.length === Number(digits), `Enter a ${digits}-digit code.`);
      return token === code ? "Code matches this time step." : "Code does not match this time step.";
    }
    return { text: token, detail: `Time step ends at ${new Date((counter + 1) * period * 1000).toISOString()}.` };
  }, { code: ["Validate"] });

  add("bip39", [choice("mode", "Operation", ["Generate", "Validate"]),
    choice("words", "Words", ["12", "15", "18", "21", "24"]), area("mnemonic", "English recovery phrase"),
  ], ({ mode, words, mnemonic }) => {
    if (mode === "Generate") return lib.generateMnemonic(lib.wordlist, Number(words) * 32 / 3);
    assert(mnemonic.length <= 512, "Enter a BIP39 phrase with up to 24 words.");
    return lib.validateMnemonic(mnemonic.trim().replace(/\s+/g, " "), lib.wordlist) ? "Valid English BIP39 phrase." :
      "Invalid English BIP39 word list or checksum.";
  }, { words: ["Generate"], mnemonic: ["Validate"] });
})();
