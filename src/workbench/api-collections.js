"use strict";
const POSTMAN_SCHEMA = "https://schema.getpostman.com/json/collection/v2.1.0/collection.json";
const SECRET_NAME = /^(authorization|proxy-authorization|cookie|set-cookie|x-api-key|.*api[_-]?key.*|.*token.*|.*secret.*|.*password.*)$/i;
function parseTemplateUrl(raw, mask) {
  const address = raw.trim();
  const base = address.match(/^\{\{[^}]+\}\}(?=[/?#]|$)/)?.[0];
  const authority = base ?? address.match(/^https?:\/\/[^/?#\\]+/i)?.[0] ?? "";
  // URL requires a numeric port, so use a temporary value for validation.
  const port = authority.match(/:\d*(?:\{\{[^}]+\}\}\d*)+$/)?.[0] ?? "";
  const suffix = address.slice(authority.length);
  const addressToParse = port ? authority.slice(0, -port.length) + ":65535" + suffix : address;
  const url = new URL((base ? "https://" : "") + mask(addressToParse));
  if (port) url.port = "";
  const path = suffix.split(/[?#]/, 1)[0];
  // Base and path variables can expand to multiple segments before dot segments are resolved.
  const preservePath = base || (authority && path.startsWith("/") && /\{\{[^}]+\}\}/.test(path));
  function serialize() {
    if (!port && !preservePath) return url.href;
    const hash = url.href.indexOf("#");
    return (base ?? url.origin) + port + (preservePath ? path : url.pathname) + url.search +
      (hash < 0 ? "" : url.href.slice(hash));
  }
  return { url, serialize };
}
function pairsFromUrl(url) {
  const raw = typeof url === "string" ? url : url?.raw;
  if (typeof raw !== "string" || !raw.trim()) throw new Error("Collection request is missing a URL.");
  try { parseTemplateUrl(raw, value => value.replace(/\{\{[^}]+\}\}/g, "thor-placeholder")); }
  catch { throw new Error("Collection request has an invalid URL."); }
  const hash = raw.indexOf("#");
  const address = hash < 0 ? raw : raw.slice(0, hash);
  const queryStart = address.indexOf("?");
  const query = typeof url === "object" && Array.isArray(url.query)
    ? url.query.filter(x => !x.disabled).map(x => ({ name: String(x.key), value: String(x.value ?? "") }))
    : queryStart < 0 ? [] : [...new URLSearchParams(address.slice(queryStart + 1))].map(([name, value]) => ({name, value}));
  return { url: (queryStart < 0 ? address : address.slice(0, queryStart)) + (hash < 0 ? "" : raw.slice(hash)), query };
}
function parseCollection(collection) {
  if (collection?.info?.schema !== POSTMAN_SCHEMA) throw new Error("Import a Postman Collection v2.1 JSON file.");
  if (!Array.isArray(collection.item) || collection.item.length > 1000) throw new Error("Collection must contain at most 1,000 request items.");
  const requests = [];
  function visit(items, prefix, depth) {
    if (depth > 12) throw new Error("Collection folder nesting exceeds 12 levels.");
    for (const item of items) {
      if (item?.request) {
        const request = item.request;
        if (typeof request === "string") throw new Error("Imported cURL strings are not supported.");
        const {url,query}=pairsFromUrl(request.url);
        const headers=(request.header||[]).filter(h=>!h.disabled).map(h=>({name:String(h.key),value:String(h.value??"")}));
        const auth=request.auth;
        const containsLiteralSecret=(name,value)=>SECRET_NAME.test(name)&&Boolean(value)&&!/^\{\{[^}]+\}\}$/.test(value.trim());
        if(headers.some(h=>containsLiteralSecret(h.name,h.value))||query.some(h=>containsLiteralSecret(h.name,h.value))) throw new Error("Replace literal credentials with {{variable}} references before importing.");
        if (auth && auth.type && auth.type !== "noauth") {
          const values=auth[auth.type];
          if (Array.isArray(values) && values.some(x=>SECRET_NAME.test(x.key||"")&&!/^\{\{[^}]+\}\}$/.test(x.value||""))) throw new Error("Replace literal credentials with {{variable}} references before importing.");
        }
        const body=request.body;
        let normalizedBody={type:"empty"};
        if(body?.mode==="raw"&&typeof body.raw==="string"){
          const json=(body.options?.raw?.language==="json");
          const contentType = headers.find(header => header.name.toLowerCase() === "content-type")?.value;
          normalizedBody=json?{type:"json",value:JSON.parse(body.raw)}:{type:"text",text:body.raw,content_type:contentType ?? "text/plain"};
        } else if(body&&body.mode==="urlencoded") normalizedBody={type:"form",entries:(body.urlencoded||[]).filter(x=>!x.disabled).map(x=>({name:String(x.key),value:String(x.value??"")}))};
        else if(body&&body.mode&&body.mode!=="none") throw new Error(`Unsupported request body mode: ${body.mode}`);
        const checkBody=(value)=>{if(Array.isArray(value))return value.some(checkBody);if(value&&typeof value==="object")return Object.entries(value).some(([key,item])=>containsLiteralSecret(key,String(item??""))||checkBody(item));return false;};
        if(checkBody(normalizedBody)) throw new Error("Replace literal credentials with {{variable}} references before importing.");
        const title=[...prefix,item.name||"Request"].filter(Boolean).join(" / ");
        requests.push({title,request:{method:String(request.method||"GET").toUpperCase(),url,headers,query,body:normalizedBody,auth:{type:"none"}}});
        if(requests.length>1000) throw new Error("Collection contains more than 1,000 requests.");
      } else if(Array.isArray(item?.item)) visit(item.item,[...prefix,item.name||"Folder"],depth+1);
    }
  }
  visit(collection.item,[],0);
  return {name:String(collection.info.name||"Imported collection").slice(0,160),requests};
}
function redactPair(pair){return {name:pair.name,value:SECRET_NAME.test(pair.name)?"{{redacted_secret}}":pair.value};}
function redactJson(value){if(Array.isArray(value))return value.map(redactJson);if(value&&typeof value==="object")return Object.fromEntries(Object.entries(value).map(([key,item])=>[key,SECRET_NAME.test(key)?"{{redacted_secret}}":redactJson(item)]));return value;}
function exportUrl(request) {
  const query = request.query ?? [];
  const original = [request.url, ...query.flatMap(({ name, value }) => [name, value])];
  const decodedUrl = request.url.replace(/%([\da-f]{2})/gi, (_, hex) => String.fromCharCode(parseInt(hex, 16)));
  let prefix = "thor-variable-";
  while ([...original, decodedUrl].some(value => value.toLowerCase().includes(prefix))) prefix += "x";
  const variables = [];
  const mask = value => value.replace(/\{\{[^}]+\}\}/g, variable => {
    variables.push(variable);
    return `${prefix}${variables.length - 1}-`;
  });
  const { url, serialize } = parseTemplateUrl(request.url, mask);
  url.username = "";
  url.password = "";
  const restore = value => value.replace(new RegExp(`${prefix}(\\d+)-`, "g"), (_, index) => variables[index]);
  const parameters = [...url.searchParams, ...query.map(({ name, value }) => [mask(name), mask(value)])];
  const redacted = mask("{{redacted_secret}}");
  url.search = "";
  for (const [key, value] of parameters) url.searchParams.append(key, SECRET_NAME.test(restore(key)) ? redacted : value);
  return restore(serialize());
}
function exportCollection(name, documents) {
  return {info:{name:String(name||"Thor collection").slice(0,160),schema:POSTMAN_SCHEMA},item:documents.map(doc=>{
    const req=doc.request;
    if (req.body && !["empty", "json", "text", "form"].includes(req.body.type)) {
      throw new Error(`“${doc.title}” has a ${req.body.type} body that cannot be embedded in a Postman collection.`);
    }
    const item={name:doc.title,request:{method:req.method,url:exportUrl(req),header:(req.headers||[]).map(h=>{const safe=redactPair({name:h.name,value:h.value});return {key:safe.name,value:safe.value};}),auth:{type:"noauth"}}};
    if(req.body?.type==="json") item.request.body={mode:"raw",raw:JSON.stringify(redactJson(req.body.value),null,2),options:{raw:{language:"json"}}};
    else if (req.body?.type === "text") {
      let text = req.body.text;
      try {
        const parsed = JSON.parse(text);
        const safe = redactJson(parsed);
        if (JSON.stringify(safe) !== JSON.stringify(parsed)) text = JSON.stringify(safe, null, 2);
      } catch {
        text = text.replace(/((?:token|secret|password|api[_-]?key)\s*[=:]\s*)[^\s&,;]+/ig, "$1{{redacted_secret}}");
      }
      if (req.body.content_type && !item.request.header.some(header => header.key.toLowerCase() === "content-type")) {
        item.request.header.push({ key: "Content-Type", value: req.body.content_type });
      }
      item.request.body = { mode: "raw", raw: text };
    }
    else if(req.body?.type==="form") item.request.body={mode:"urlencoded",urlencoded:req.body.entries.map(e=>{const safe=redactPair(e);return {key:safe.name,value:safe.value};})};
    return item;
  })};
}
const THOR_COLLECTION_FORMAT = "thor-api-collection";

function portableChecks(value, title) {
  if (!isObject(value)) throw new Error(`“${title}” must use a response checks object.`);
  try { parseResponseChecks(value); }
  catch (error) { throw new Error(`“${title}”: ${error.message}`); }
  function hasLiteralCredential(item, sensitive = false) {
    if (typeof item === "string") {
      return sensitive && item.length > 0 && !/^(?:Bearer )?\{\{[^{}]+\}\}$/.test(item.trim());
    }
    if (Array.isArray(item)) return item.some(entry => hasLiteralCredential(entry, sensitive));
    return isObject(item) && Object.entries(item).some(([name, expected]) =>
      hasLiteralCredential(expected, sensitive || SECRET_NAME.test(name)));
  }
  if (hasLiteralCredential(value)) {
    throw new Error(`Remove literal credentials from the response checks for “${title}”.`);
  }
  return value;
}

function exportThorCollection(name, documents) {
  const collection = exportCollection(name, documents);
  const item = collection.item.map((request, index) => ({
    ...request,
    checks: portableChecks(documents[index].checks ?? {}, request.name),
  }));
  return { format: THOR_COLLECTION_FORMAT, version: 1, ...collection, item };
}

function parseRequestCollection(collection) {
  if (collection?.format !== THOR_COLLECTION_FORMAT) return parseCollection(collection);
  if (collection.version !== 1 || !Array.isArray(collection.item) ||
      collection.item.some(item => !item?.request || Object.hasOwn(item, "item"))) {
    throw new Error("Import a supported Thor API collection (version 1, with a flat request list).");
  }
  const parsed = parseCollection(collection);
  for (const [index, request] of parsed.requests.entries()) {
    request.checks = portableChecks(collection.item[index].checks, request.title);
  }
  return parsed;
}

function isObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}
function equalJson(actual, expected) {
  if (Array.isArray(expected)) {
    return Array.isArray(actual) && actual.length === expected.length &&
      expected.every((value, index) => equalJson(actual[index], value));
  }
  if (isObject(expected)) {
    const entries = Object.entries(expected);
    return isObject(actual) && Object.keys(actual).length === entries.length &&
      entries.every(([key, value]) => Object.hasOwn(actual, key) && equalJson(actual[key], value));
  }
  return actual === expected;
}
function parseResponseChecks(source) {
  const spec = typeof source === "string" ? JSON.parse(source) : source;
  if (!isObject(spec) || Object.keys(spec).some(key => !["status", "headers", "json"].includes(key))) {
    throw new Error("Checks may contain only status, headers, and json.");
  }
  if (spec.status !== undefined && !Number.isInteger(spec.status)) {
    throw new Error("Expected status must be an integer.");
  }
  if (spec.headers !== undefined &&
      (!isObject(spec.headers) || Object.values(spec.headers).some(value => typeof value !== "string"))) {
    throw new Error("Expected headers must be a JSON object of strings.");
  }
  return spec;
}
function evaluateResponseChecks(response, source) {
  const spec = parseResponseChecks(source);
  const checks = [];
  if (spec.status !== undefined) {
    checks.push({ name: `HTTP status is ${spec.status}`, passed: response.status === spec.status });
  }
  if (spec.headers !== undefined) {
    for (const [name, value] of Object.entries(spec.headers)) {
      const actual = (response.headers || []).find(header => header.name.toLowerCase() === name.toLowerCase())?.value;
      checks.push({ name: `Header ${name} matches`, passed: actual === value });
    }
  }
  if (Object.hasOwn(spec, "json")) {
    if (response.body?.encoding !== "utf8") throw new Error("JSON checks require a UTF-8 JSON response.");
    let body;
    try { body = JSON.parse(response.body.data); }
    catch { throw new Error("Response body is not valid JSON."); }

    function visit(actual, expected, path) {
      const entries = isObject(expected) ? Object.entries(expected) : [];
      if (!entries.length) {
        checks.push({ name: path ? `JSON ${path} matches` : "JSON body matches", passed: equalJson(actual, expected) });
        return;
      }
      for (const [key, value] of entries) {
        const child = isObject(actual) && Object.hasOwn(actual, key) ? actual[key] : undefined;
        visit(child, value, path ? `${path}.${key}` : key);
      }
    }
    visit(body, spec.json, "");
  }
  return checks;
}
function parseEnvironment(environment){
 if(!environment||!Array.isArray(environment.values)||environment.values.length>1000)throw new Error("Import a Postman environment with at most 1,000 variables.");
 const values={};for(const item of environment.values){if(item.enabled===false)continue;if(!/^[A-Za-z_][A-Za-z0-9_.-]{0,127}$/.test(item.key||""))throw new Error("Environment contains an invalid variable name.");if(typeof item.value!=="string")throw new Error("Environment values must be strings.");values[item.key]=item.value;}
 return {name:String(environment.name||"Imported environment").slice(0,120),values};
}
function exportEnvironment(name,values){
 return {id:"thor-local-environment",name:String(name||"Thor environment").slice(0,120),values:Object.entries(values).map(([key,value])=>({key,value:SECRET_NAME.test(key)?"":String(value),enabled:true,type:SECRET_NAME.test(key)?"secret":"default"})),_postman_variable_scope:"environment",_postman_exported_using:"Thor"};
}
const api={parseCollection,exportCollection,parseRequestCollection,exportThorCollection,parseEnvironment,exportEnvironment,parseResponseChecks,evaluateResponseChecks,POSTMAN_SCHEMA};
if(typeof module!=="undefined") module.exports=api;
if(typeof window!=="undefined") window.ThorCollections=api;
