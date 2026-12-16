import assert from 'node:assert/strict';
import test from 'node:test';
import { timelinePointer } from '../src/lib/timelinePointer.ts';

function fixture() {
  const captured = new Set();
  const canvas = {
    setPointerCapture(id) { captured.add(id); },
    hasPointerCapture(id) { return captured.has(id); },
    releasePointerCapture(id) { captured.delete(id); },
  };
  const pointer = timelinePointer();
  const begin = (pointerId, button = 0, isPrimary = true) =>
    pointer.begin(canvas, { pointerId, button, isPrimary });
  return { begin, pointer, captured };
}

test('a second pointer cannot move or end a timeline drag', () => {
  const { begin, pointer } = fixture();
  assert.equal(begin(7, 2), false);
  assert.equal(begin(7, 0, false), false);
  assert.equal(begin(1), true);
  assert.equal(begin(2), false);
  assert.equal(pointer.acceptsMove(2), false);
  assert.equal(pointer.finish(2), false);
  assert.equal(pointer.acceptsMove(1), true);
  assert.equal(pointer.finish(1), true);
});

test('lost capture after pointerup leaves the released edit intact', () => {
  const { begin, pointer } = fixture();
  begin(3);
  assert.equal(pointer.finish(3), true);
  assert.equal(pointer.finish(3), false);
  assert.equal(begin(4), true);
  assert.equal(pointer.finish(3), false);
  assert.equal(pointer.finish(4), true);
});

test('replacing a project releases capture and ignores the stale pointerup', () => {
  const { begin, pointer, captured } = fixture();
  begin(8);
  pointer.reset();
  assert.equal(captured.size, 0);
  assert.equal(pointer.finish(8), false);
  assert.equal(begin(9), true);
  assert.equal(pointer.finish(9), true);
});
