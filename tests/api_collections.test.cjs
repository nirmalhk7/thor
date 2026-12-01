const test=require('node:test');const assert=require('node:assert/strict');const {parseCollection,exportCollection,POSTMAN_SCHEMA}=require('../src/workbench/api-collections.js');
const collection={info:{name:'Local fixtures',schema:POSTMAN_SCHEMA},item:[{name:'users',item:[{name:'get',request:{method:'GET',url:'http://127.0.0.1:3000/users?limit=2',header:[{key:'Accept',value:'application/json'}] }},{name:'create',request:{method:'POST',url:'http://localhost:3000/users',body:{mode:'raw',raw:'{"name":"A"}',options:{raw:{language:'json'}}}}}]}]};
test('imports nested Postman requests without sending traffic and exports round-trip',()=>{const parsed=parseCollection(collection);assert.equal(parsed.requests.length,2);assert.equal(parsed.requests[0].title,'users / get');assert.deepEqual(parsed.requests[0].request.query,[{name:'limit',value:'2'}]);assert.equal(parsed.requests[1].request.body.value.name,'A');const out=exportCollection(parsed.name,parsed.requests);assert.equal(out.info.schema,POSTMAN_SCHEMA);assert.equal(out.item.length,2);assert.match(out.item[1].request.url,/localhost/)});
test('rejects unsupported schemas, cURL strings, literal credential auth and too many items',()=>{assert.throws(()=>parseCollection({...collection,info:{schema:'other'}}));assert.throws(()=>parseCollection({...collection,item:[{request:'curl https://example.test'}]}));assert.throws(()=>parseCollection({...collection,item:[{request:{url:'http://localhost',auth:{type:'bearer',bearer:[{key:'token',value:'plain-secret'}]}}}]}));assert.throws(()=>parseCollection({...collection,item:Array(1001).fill({name:'x',request:{url:'http://localhost'}})}))});
test('never includes saved authentication material in exports',()=>{const out=exportCollection('x',[{title:'request',request:{method:'GET',url:'http://localhost',headers:[],query:[],auth:{type:'bearer',token:'secret-ref:opaque'}}}]);assert.doesNotMatch(JSON.stringify(out),/opaque|secret-ref/)})
test('rejects literal credentials in headers, query and bodies before returning imports',()=>{
 for(const request of [
  {url:'http://localhost',header:[{key:'Authorization',value:'Bearer plain'}]},
  {url:'http://localhost?api_key=plain'},
  {url:'http://localhost',body:{mode:'raw',raw:'{"password":"plain"}',options:{raw:{language:'json'}}}}
 ]) assert.throws(()=>parseCollection({...collection,item:[{request}]}),/literal credentials/);
});
test('environment values are local input and secret-named values are blanked on export',()=>{const {parseEnvironment,exportEnvironment}=require('../src/workbench/api-collections.js');const env=parseEnvironment({name:'Local',values:[{key:'base_url',value:'http://127.0.0.1:3000',enabled:true},{key:'api_token',value:'secret-value',enabled:true},{key:'disabled',value:'skip',enabled:false}]});assert.deepEqual(env.values,{base_url:'http://127.0.0.1:3000',api_token:'secret-value'});const out=exportEnvironment(env.name,env.values);assert.doesNotMatch(JSON.stringify(out),/secret-value/);assert.equal(out.values.find(item=>item.key==="api_token").value,"");});
test('redacts legacy credentials from query, headers, JSON and form bodies on export',()=>{const saved={title:'unsafe legacy',request:{method:'POST',url:'http://user:pass@localhost/?api_key=old-query',headers:[{name:'Authorization',value:'Bearer old-header'}],query:[],body:{type:'json',value:{password:'old-body'}},auth:{type:'none'}}};const out=JSON.stringify(exportCollection('x',[saved]));for(const secret of ['old-query','old-header','old-body','user:pass@'])assert.doesNotMatch(out,new RegExp(secret));assert.match(out,/redacted_secret/)})
test('evaluates declarative response checks without executing scripts',()=>{const {evaluateResponseChecks}=require('../src/workbench/api-collections.js');const response={status:200,headers:[{name:'content-type',value:'application/json'}],body:{encoding:'utf8',data:'{"ok":true,"meta":{"count":2}}'}};const checks=evaluateResponseChecks(response,{status:200,headers:{'Content-Type':'application/json'},json:{ok:true,meta:{count:2}}});assert.equal(checks.length,4);assert.ok(checks.every(x=>x.passed));assert.throws(()=>evaluateResponseChecks(response,{script:'alert(1)'}),/only status/);assert.throws(()=>evaluateResponseChecks({...response,body:{encoding:'base64',data:''}},{json:{ok:true}}),/UTF-8/)});

test('evaluates scalar, null and empty object assertions explicitly', () => {
  const { evaluateResponseChecks } = require('../src/workbench/api-collections.js');
  const checks = (body, spec) => evaluateResponseChecks({ body: { encoding: 'utf8', data: JSON.stringify(body) } }, spec);
  for (const value of [2, null, {}, [], [1, { a: 1, b: 2 }]]) {
    assert.deepEqual(checks(value, { json: value }), [{ name: 'JSON body matches', passed: true }]);
  }
  for (const value of [2, null, [], { profile: {} }, { profile: { name: 'Thor' } }]) {
    assert.deepEqual(checks({}, { json: value }).map(check => check.passed), [false]);
  }
  assert.deepEqual(checks({ profile: { name: 'Thor', active: true } }, { json: { profile: { name: 'Thor' } } })
    .map(check => check.passed), [true]);
  assert.deepEqual(checks({}, { headers: {} }), []);
});

test('preserves URL templates and supported bodies in export and re-import', () => {
  const request = {
    method: 'POST',
    url: 'https://{{host}}/users/{{userId}}?kind={{type}}',
    query: [{ name: 'page', value: '{{pageNumber}}' }, { name: 'api_token', value: 'secret' }],
    body: { type: 'text', text: ' { "hello" : "world" }\n', content_type: 'text/markdown' },
  };
  const exported = exportCollection('Templates', [{ title: 'Example', request }]);
  assert.equal(exported.item[0].request.url,
    'https://{{host}}/users/{{userId}}?kind={{type}}&page={{pageNumber}}&api_token={{redacted_secret}}');
  const reopened = parseCollection(exported).requests[0].request;
  assert.equal(reopened.url, 'https://{{host}}/users/{{userId}}');
  assert.deepEqual(reopened.query, [
    { name: 'kind', value: '{{type}}' },
    { name: 'page', value: '{{pageNumber}}' },
    { name: 'api_token', value: '{{redacted_secret}}' },
  ]);
  assert.deepEqual(reopened.body, request.body);

  request.body = { type: 'text', text: '', content_type: 'text/plain' };
  assert.deepEqual(parseCollection(exportCollection('Empty text', [{ title: 'Example', request }]))
    .requests[0].request.body, request.body);
});

test('rejects collection export when a named request has a binary body', () => {
  const request = {
    method: 'POST', url: 'http://localhost/',
    body: { type: 'binary', data: 'AAH/', content_type: 'application/octet-stream' },
  };
  assert.throws(() => exportCollection('Binary fixture', [{ title: 'Upload file', request }]),
    /Upload file.*binary body/);
});

test('round-trips base URL and port variables with form and JSON bodies', () => {
  const fixtures = [
    {
      title: 'Base URL template',
      request: {
        method: 'POST', url: '{{baseUrl}}/../items/{{itemId}}#{{section}}',
        query: [{ name: 'filter', value: '{{itemFilter}}' }], headers: [], auth: { type: 'none' },
        body: { type: 'form', entries: [{ name: 'item', value: 'one\ntwo' }, { name: 'item', value: '' }] },
      },
    },
    {
      title: 'Port template',
      request: {
        method: 'PATCH', url: 'http://{{host}}:{{port}}/{{prefix}}/../items/{{itemId}}',
        query: [{ name: 'filter', value: '{{itemFilter}}' }], headers: [], auth: { type: 'none' },
        body: { type: 'json', value: { label: '{{itemLabel}}', values: [null, false, 0] } },
      },
    },
  ];
  const out = exportCollection('Templates', fixtures);
  assert.deepEqual(out.item.map(item => item.request.url), [
    '{{baseUrl}}/../items/{{itemId}}?filter={{itemFilter}}#{{section}}',
    'http://{{host}}:{{port}}/{{prefix}}/../items/{{itemId}}?filter={{itemFilter}}',
  ]);
  assert.deepEqual(parseCollection(JSON.parse(JSON.stringify(out))).requests, fixtures);
});

test('Thor collection round-trips checks with their requests and excludes credentials and scripts', () => {
  const { exportThorCollection, parseRequestCollection } = require('../src/workbench/api-collections.js');
  const saved = {
    title: 'Example',
    request: {
      method: 'GET',
      url: 'http://{{host}}/accounts?api_key=fixture-credential',
      auth: { type: 'bearer', token: 'secret-ref:fixture' },
    },
    checks: { status: 200, headers: { 'content-type': 'application/json' }, json: { ok: true, nested: [null, 7] } },
  };
  const document = exportThorCollection('Thor format', [saved, { ...saved, title: 'Other', checks: { json: null } }]);
  assert.doesNotMatch(JSON.stringify(document), /fixture-credential|secret-ref/);
  document.item[0].event = [{ listen: 'test', script: { exec: ['throw new Error("must stay inert")'] } }];
  const parsed = parseRequestCollection(JSON.parse(JSON.stringify(document)));
  assert.deepEqual(parsed.requests.map(item => item.checks), [saved.checks, { json: null }]);
  assert.deepEqual(parsed.requests[0].request.auth, { type: 'none' });
  assert.equal(parsed.requests[0].request.url, 'http://{{host}}/accounts');
  assert.equal(parsed.requests[0].request.query[0].value, '{{redacted_secret}}');
  assert.equal(parsed.requests[0].event, undefined);
  assert.equal(parseRequestCollection(exportCollection('Postman format', [saved])).requests[0].checks, undefined);
  assert.throws(() => parseRequestCollection({ ...document, version: 2 }), /supported Thor API collection/);
  assert.throws(() => exportThorCollection('Credential fixture', [
    { ...saved, checks: { headers: { Authorization: 'fixture-credential' } } },
  ]), /Remove literal credentials/);
  assert.throws(() => exportThorCollection('Credential fixture', [
    { ...saved, checks: { json: { access_tokens: ['fixture-credential'] } } },
  ]), /Remove literal credentials/);
});
