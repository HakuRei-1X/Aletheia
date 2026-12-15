import assert from 'node:assert/strict';
import test from 'node:test';
import { spreadLines } from '../src/lib/lyricSpread.ts';

const lines = (n) => Array.from({ length: n }, (_, i) => `Line ${i + 1}`);
const fits = (timed, from, end) => {
  for (const [i, line] of timed.entries()) {
    assert.ok(line.start >= from - 1e-9 && line.end <= end + 1e-9, `line ${i + 1} ${line.start}-${line.end} leaves ${from}-${end}`);
    assert.ok(line.end - line.start >= 0.05 - 1e-9, `line ${i + 1} is too short`);
    if (i) assert.ok(timed[i - 1].end <= line.start + 1e-9, `line ${i} overlaps line ${i + 1}`);
  }
};

test('Spread evenly keeps eight lines from 8.80 s inside a 10 s clip', () => {
  // The review case: 10 s, no beats, playhead at 8.80 s. It used to put the
  // last two lines at 10.00-10.20 and 10.20-10.25 s.
  const timed = spreadLines(lines(8), 8.8, 10, []);
  assert.equal(timed.length, 8);
  fits(timed, 8.8, 10);
  assert.equal(timed[0].start, 8.8);
  assert.ok(Math.abs(timed[7].end - 10) < 1e-9);
  assert.ok(Math.abs(timed[7].start - 9.85) < 1e-9, 'an even 0.15 s share when 0.2 s does not fit');
});

test('Beats are used only while every remaining line still fits', () => {
  const beats = [8.81, 9.0, 9.5, 9.99, 10.0, 11];
  const timed = spreadLines(lines(8), 8.8, 10, beats);
  fits(timed, 8.8, 10);
  const roomy = spreadLines(lines(4), 2, 10, [2, 4.1, 6.05, 7.9, 9.8]);
  fits(roomy, 2, 10);
  assert.deepEqual(roomy.map((l) => l.start), [2, 4.1, 6.05, 7.9]);
});

test('Too many lines for the clip are refused, and a late playhead falls back to the start', () => {
  assert.equal(typeof spreadLines(lines(300), 0, 10, []), 'string');
  const late = spreadLines(lines(5), 9.5, 10, []);
  fits(late, 0, 10);
  assert.equal(late[0].start, 0);
  assert.deepEqual(spreadLines([], 3, 10, []), []);
});
