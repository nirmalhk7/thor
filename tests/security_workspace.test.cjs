const assert = require('node:assert/strict');
const fs = require('node:fs');
const test = require('node:test');
const vm = require('node:vm');

const controller = fs.readFileSync(require.resolve('../src/workbench/security.js'), 'utf8');

class Element {
  constructor() {
    this.dataset = {};
    this.listeners = {};
    this.textContent = '';
    this.value = '';
  }

  addEventListener(type, callback) { this.listeners[type] = callback; }
  setAttribute() {}
  fire(type) { return this.listeners[type]({ preventDefault() {} }); }
}

function workspace() {
  const elements = new Map();
  const get = id => {
    if (!elements.has(id)) elements.set(id, new Element());
    return elements.get(id);
  };
  const buttons = ['headers', 'jwt', 'diff'].map(tool => {
    const button = new Element();
    button.dataset.tool = tool;
    return button;
  });
  const attempts = [];
  vm.runInNewContext(controller, {
    document: { getElementById: get, querySelectorAll: () => buttons },
    window: { location: { hash: '' }, addEventListener() {}, cefQuery: attempt => attempts.push(attempt) },
  });
  const input = get('analysis-input');
  return {
    attempts, get, input,
    analyze() {
      input.value = 'Content-Type: text/plain';
      return get('analysis-form').fire('submit');
    },
    choose: name => buttons.find(button => button.dataset.tool === name).fire('click'),
  };
}

test('a delayed success stays hidden after switching analyzers', async () => {
  const ui = workspace();
  const pending = ui.analyze();
  ui.choose('diff');
  ui.attempts[0].onSuccess('{"result":{"headers":true}}');
  await pending;
  assert.equal(ui.get('status').textContent, 'Ready');
  assert.equal(ui.get('result').textContent, '');
});

test('a delayed error stays hidden after switching away and back', async () => {
  const ui = workspace();
  const old = ui.analyze();
  ui.choose('diff');
  ui.choose('headers');
  const current = ui.analyze();
  ui.attempts[0].onFailure(400, 'old failure');
  await old;
  assert.equal(ui.get('status').textContent, 'Analyzing…');
  assert.equal(ui.get('analyze').disabled, true);
  ui.attempts[1].onSuccess('{"result":{"current":true}}');
  await current;
  assert.match(ui.get('result').textContent, /current/);
});

test('an edited input invalidates a pending analysis', async () => {
  const ui = workspace();
  const pending = ui.analyze();
  ui.input.value = 'Content-Type: application/json';
  ui.input.fire('input');
  ui.attempts[0].onFailure(400, 'stale failure');
  await pending;
  assert.equal(ui.get('status').textContent, 'Ready');
  assert.equal(ui.get('status').dataset.error, 'false');
  assert.equal(ui.get('result').textContent, '');
});
