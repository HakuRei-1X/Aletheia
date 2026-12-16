import assert from 'node:assert/strict';
import test from 'node:test';
import { acceptsFrame, monitorTime } from '../src/lib/monitorFrame.ts';

test('pointer moves in one frame share a draft time while release preserves the precise time', () => {
  assert.equal(monitorTime(1.001, 60, true), monitorTime(1.016, 60, true));
  assert.equal(monitorTime(61 / 60, 60, true), 61 / 60);
  assert.equal(monitorTime(1.016, 60, false), 1.016);
});

test('an intermediate native frame is valid during a drag but cannot replace a released seek', () => {
  const draft = { run_id: null, at: 4, native_draft: true };
  assert.equal(acceptsFrame(draft, false, true, 4.25), true);
  assert.equal(acceptsFrame(draft, false, false, 4.25), false);
  assert.equal(acceptsFrame({ run_id: null, at: 4.25 }, false, false, 4.25), true);
});

test('late playback frames and paused results cannot overwrite each other', () => {
  const playing = { run_id: 3, at: 8 };
  assert.equal(acceptsFrame(playing, false, false, 8), false);
  assert.equal(acceptsFrame(playing, true, false, 7.99), true);
  assert.equal(acceptsFrame({ run_id: null, at: 8 }, true, false, 8), false);
});
