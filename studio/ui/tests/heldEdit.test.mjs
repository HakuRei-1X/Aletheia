import assert from 'node:assert/strict';
import test from 'node:test';
import { createHold } from '../src/lib/heldEdit.ts';

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
const later = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

test('A failed or unchanged timeline edit lets go of the dragged position as soon as it is answered', async () => {
  let released = 0;
  const held = createHold(() => released++, 10_000);
  held.hold(Promise.resolve(false));
  await tick();
  assert.equal(released, 1, 'answered false: no waiting for the fallback timer');
  held.hold(Promise.reject(new Error('gone')));
  await tick();
  assert.equal(released, 2, 'a failed edit also lets go');
  // An applied edit is released by the new project instead (in the component).
  held.hold(Promise.resolve(true));
  await tick();
  assert.equal(released, 2);
  held.drop();
});

test('A newer drag or Undo is never cleared by an older answer or timer', async () => {
  let released = 0;
  const held = createHold(() => released++, 30);
  let answerFirst;
  held.hold(new Promise((resolve) => { answerFirst = resolve; }));
  held.hold(new Promise(() => {}));
  answerFirst(false);
  await tick();
  assert.equal(released, 0, 'the first edit answered late; the second still owns the drawing');
  // Dropped by a new gesture: its timer does nothing.
  held.drop();
  await later(60);
  assert.equal(released, 0);
  // An edit never answered falls back to the timer.
  held.hold();
  await later(60);
  assert.equal(released, 1);
});
