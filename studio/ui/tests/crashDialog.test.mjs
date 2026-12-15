import assert from 'node:assert/strict';
import test from 'node:test';
import { crashActions, guardKey } from '../src/lib/crashDialog.ts';

const key = (target) => {
  const seen = { stopped: false, prevented: false };
  return { seen, event: { target, stopImmediatePropagation: () => { seen.stopped = true; }, preventDefault: () => { seen.prevented = true; } } };
};

test('While the crash dialog is open, no key reaches the editor behind it', () => {
  const dialog = { name: 'dialog button' };
  const inside = (target) => target === dialog;
  // S (split), Ctrl+K (Search) and Tab aimed at the page behind are stopped and do nothing.
  for (const target of [{ name: 'search box' }, { name: 'inspector' }, null]) {
    const { seen, event } = key(target);
    guardKey(event, inside);
    assert.deepEqual(seen, { stopped: true, prevented: true });
  }
  // Keys on the dialog's own buttons still work, but never reach app shortcuts.
  const { seen, event } = key(dialog);
  guardKey(event, inside);
  assert.deepEqual(seen, { stopped: true, prevented: false });
});

test('A failed recovery copy offers Retry, Save as and Close without saving, never another Force close', () => {
  const ids = (actions) => actions.map((a) => a.id);
  assert.deepEqual(ids(crashActions(false, '', false)), ['force', 'keep']);
  assert.equal(crashActions(false, '', true)[0].label, 'Saving…');
  assert.ok(crashActions(false, '', true)[0].disabled, 'one save at a time');
  const failed = crashActions(false, 'No recovery copy was saved: the project was still busy.', false);
  assert.deepEqual(ids(failed), ['retry', 'saveas', 'discard', 'keep']);
  assert.ok(!failed.some((a) => a.id === 'force'));
  assert.equal(failed.find((a) => a.id === 'discard').label, 'Close without saving');
  assert.ok(crashActions(false, 'x', true).filter((a) => a.id !== 'keep').every((a) => a.disabled), 'no second attempt while saving');
  assert.ok(!crashActions(false, 'x', true).find((a) => a.id === 'keep').disabled, 'Keep working stays available');
  assert.deepEqual(ids(crashActions(true, '', false)), ['recovery', 'dismiss']);
});
