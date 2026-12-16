import assert from 'node:assert/strict';
import test from 'node:test';
import { pauseAfterStart, playbackProgress, soundtrackSync } from '../src/lib/playbackProgress.ts';

test('a seek during startup retires the old run without restoring its clock', async () => {
  const start = Promise.withResolvers();
  const paused = Promise.withResolvers();
  let calls = 0;
  let current = true;
  const result = pauseAfterStart(start.promise, () => {
    calls++;
    return paused.promise;
  }, () => current);
  assert.equal(calls, 0);
  start.resolve();
  await start.promise;
  assert.equal(calls, 1);
  current = false;
  paused.resolve(17);
  assert.equal(await result, null);
});

test('ordinary pause retains the exact backend position including zero', async () => {
  for (const at of [0, 1.25, null]) {
    assert.equal(await pauseAfterStart(null, async () => at, () => true), at);
  }
});

test('a stalled video cannot repeatedly rewind the mix at display refresh rate', () => {
  const sync = soundtrackSync();
  const corrections = [];
  for (let ms = 0; ms < 1500; ms += 10) {
    const action = sync(ms, 8, 8 + ms / 1000, false);
    if (action !== 'continue') corrections.push(action);
    if (action === 'fallback') break;
  }
  assert.deepEqual(corrections, ['seek', 'fallback']);
});

test('temporary drift and in-progress seeks leave the audio buffer intact', () => {
  const sync = soundtrackSync();
  assert.equal(sync(0, 1, 1.09, false), 'continue');
  assert.equal(sync(80, 1.09, 1.10, false), 'continue');
  assert.equal(sync(200, 2, 2.2, true), 'continue');
  assert.equal(sync(400, 2, 2.2, false), 'continue');
  assert.equal(sync(505, 2, 2.2, false), 'seek');
  assert.equal(sync(700, 2.2, 2.2, false), 'continue');
  assert.equal(sync(3000, 5, 5.2, false), 'continue');
  assert.equal(sync(3110, 5, 5.2, false), 'seek');
});

test('a stalled movie falls back once, then gives the renderer its own timeout', () => {
  const sample = playbackProgress(0, 15);
  assert.equal(sample(500, 15, true, false), 'moving');
  assert.equal(sample(750, 15, true, false), 'waiting');
  assert.equal(sample(3500, 15, true, false), 'fallback');
  assert.equal(sample(12000, 15, false, false), 'waiting');
  assert.equal(sample(15500, 15, false, false), 'stop');
});

test('the watchdog resets on progress and ignores hidden windows', () => {
  const sample = playbackProgress(0, 1);
  assert.equal(sample(1000, 1, false, false), 'waiting');
  assert.equal(sample(2000, 1.01, false, false), 'moving');
  assert.equal(sample(13000, 1.01, false, false), 'waiting');
  assert.equal(sample(50000, 1.01, true, true), 'moving');
  assert.equal(sample(50200, 1.01, true, false), 'moving');
});
