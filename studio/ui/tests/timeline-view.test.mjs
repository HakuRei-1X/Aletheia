import assert from 'node:assert/strict';
import test from 'node:test';
import { timecode, parseTimecode } from '../src/lib/time.ts';
import { captionPose, moveCaption } from '../src/lib/captionPose.ts';
import { lengthFilters, matchesLength } from '../src/lib/clipLength.ts';

test('typed playhead time accepts frames and elapsed seconds and rejects invalid fields', () => {
  const at = 3661 + 12 / 30;
  assert.equal(parseTimecode(timecode(at, 30), 30), at);
  assert.equal(parseTimecode('1:02.5', 30), 62.5);
  assert.equal(parseTimecode('3.5', 24), 3.5);
  for (const text of ['', '1::02', '1:60', '00:00:01:30', '2e3', '-1']) {
    assert.equal(parseTimecode(text, 30), null, text);
  }
});

test('caption placement uses the canvas bounds and Classic center snapping', () => {
  assert.deepEqual(moveCaption([40, 50], [36, -150], [400, 200]), [50, 0]);
  assert.deepEqual(moveCaption([20, 70], [-200, 13], [400, 200]), [0, 76.5]);
});

test('the caption target follows held and eased keyframes', () => {
  const layout = { keys: [
    { time: 0, x_pct: 10, y_pct: 40, scale_pct: 100, rotation_deg: 0, easing: 'hold' },
    { time: 1, x_pct: 40, y_pct: 40, scale_pct: 100, rotation_deg: 0, easing: 'in' },
    { time: 2, x_pct: 80, y_pct: 80, scale_pct: 200, rotation_deg: 40, easing: 'linear' },
  ] };
  assert.deepEqual(captionPose(layout, 0.75, 3), { x: 10, y: 40, scale: 1, rotation: 0 });
  assert.deepEqual(captionPose(layout, 1.5, 3), { x: 50, y: 50, scale: 1.25, rotation: 10 });
});

test('Medal length boundaries match Classic, including its tolerance at two minutes', () => {
  const only = (seconds) => lengthFilters.slice(1).map(([filter]) => filter).filter((filter) => matchesLength(filter, seconds));
  assert.deepEqual([29.9, 30, 59.9, 60, 121, 121.01, null].map(only),
    [['short'], ['medium'], ['medium'], ['long'], ['long'], ['extended'], []]);
  assert.equal(matchesLength('any', null), true);
});
