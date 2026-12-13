import {readFileSync} from 'node:fs';
import assert from 'node:assert/strict';
import test from 'node:test';
import {pages} from '../src/lib/workspace.ts';

const source = file => readFileSync(new URL(file, import.meta.url), 'utf8');

test('Every action-search label has a direct Céline route, including alternate states', () => {
  const palette = source('../src/App.svelte').split('const actions = $derived<Action[]>([')[1].split(']);')[0];
  const labels = new Set();
  for (const [,expr] of palette.matchAll(/\{ name: (.*?), detail:/g)) {
    if (expr.startsWith('`')) {
      assert.ok(['`Toggle ${what}`', '`${name} page`'].includes(expr), expr);
      continue;
    }
    const quoted = [...expr.matchAll(/'([^']+)'/g)];
    assert.ok(quoted.length, expr);
    for (const [,label] of quoted.slice(expr.includes('?') ? -2 : -1)) labels.add(label);
  }
  for (const [,label] of palette.matchAll(/\['\w+', '([^']+)'\]/g)) labels.add('Toggle '+label);
  for (const page of pages) labels.add(page+' page');

  const commands = source('../../src/celine/commands.rs').split('const COMMANDS:')[1].split('];')[0];
  const routes = new Map([...commands.matchAll(/\(\s*"([^"]+)",\s*(\w+)/g)].map(([,name,mode]) => [name,mode]));
  assert.match(source('../../src/celine.rs'), /command\s*==\s*"generate captions"/);
  routes.set('Generate captions', 'Transcribe');
  for (const label of labels) assert.ok(routes.has(label), 'Missing route for '+label);
  for (const [name,mode] of routes) {
    if (mode === 'Ui') assert.ok(labels.has(name), 'Unknown editor button '+name);
  }
  for (const name of ['Join clips', 'Cinematic bars', 'Detect beats', 'Split at playhead', 'Delete selected']) {
    assert.ok(labels.has(name) && routes.get(name) !== 'Ui', name+' must create a draft');
  }
  console.log(labels.size+' action labels, '+routes.size+' direct commands');
});
