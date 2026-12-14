import assert from 'node:assert/strict';
import test from 'node:test';
import { playbackProgress } from '../src/lib/playbackProgress.ts';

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
