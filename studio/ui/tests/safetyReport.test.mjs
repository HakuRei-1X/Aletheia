import assert from 'node:assert/strict';
import test from 'node:test';
import { makeReport, reportText } from '../src/lib/safetyReport.ts';

const reply = { from:'celine', id:25, text:'secret reply', matches:[{text:'secret cue'}],
  drafts:[{id:7, title:'secret title', lines:['secret line']}] };

test('report includes only the reviewed fields, never message, transcript or draft text', () => {
  const report = makeReport('0.9.40', 'Privacy concern', reply, null, '  Check this  ');
  assert.deepEqual(report, {version:'0.9.40', category:'Privacy concern', context:'Draft', note:'Check this'});
  assert.doesNotMatch(reportText(report), /secret/);
  assert.equal(makeReport('1', 'Other safety concern', reply, null, 'a'.repeat(2000)).note.length, 1200);
});

test('report context distinguishes kept, previewed, expired and error responses', () => {
  const context = (m, p = null) => makeReport('1', 'Unintended edit', m, p, '').context;
  assert.equal(context(reply, 7), 'Preview');
  assert.equal(context(reply, 8), 'Draft');
  assert.equal(context({...reply, kept:7}), 'Kept draft');
  assert.equal(context({...reply, kept:null}), 'Draft');
  assert.equal(context({...reply, error:true}), 'Error');
  assert.equal(context({...reply, drafts:undefined}), 'Reply');
});
