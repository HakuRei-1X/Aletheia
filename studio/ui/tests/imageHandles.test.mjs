import assert from 'node:assert/strict';
import test from 'node:test';
import { changesPlacement, cornerScale, draggableImages, settleHeld } from '../src/lib/imagePose.ts';

const place = (extra = {}) => ({ x: 50, y: 50, width: 20, rotation: 0, aspect: 0.5, path: 'a.png', keys: [], ...extra });
const image = (index, extra = {}, start = 0, end = 10) => ({ id: { kind: 'image', index }, place: place(extra), start, end, name: `i${index}` });

test('Dragging a rotated corner directly outward grows the image the same at every angle', () => {
  // The review case: a 400x200 image at 20 % width, dragged away from its
  // centre by 38 % of the centre-to-corner vector, should save about 27.60 %.
  const frame = 1000;
  for (const rotation of [0, 90, 180, -45, 30]) {
    const hw = 20 * frame / 200, hh = hw * 0.5, t = rotation * Math.PI / 180;
    const vx = hw * Math.cos(t) - hh * Math.sin(t), vy = hw * Math.sin(t) + hh * Math.cos(t);
    const scale = cornerScale(0.38 * vx, 0.38 * vy, 20, frame, 0.5, rotation);
    assert.ok(Math.abs(20 * scale - 27.6) < 1e-9, `${rotation}°: ${20 * scale}%`);
    // Inward shrinks, at every angle.
    assert.ok(cornerScale(-0.25 * vx, -0.25 * vy, 20, frame, 0.5, rotation) < 1, `${rotation}° inward`);
  }
});

test('Corner resizing uses the engine limits', () => {
  assert.equal(cornerScale(1e6, 1e6, 20, 1000, 0.5, 0), 5, 'width never passes 100 %');
  assert.equal(cornerScale(-1e6, -1e6, 20, 1000, 0.5, 0), 0.05, 'scale never drops below 0.05');
  assert.equal(cornerScale(-1e6, -1e6, 2, 1000, 0.5, 0), 0.5, 'width never drops below 1 %');
});

test('Invisible layers never intercept drags, in either stack order or during fades', () => {
  const ids = (list) => list.map((i) => i.id.index);
  const visible = image(0, { width: 30 });
  const clear = image(1, { opacity: 0 });
  // Transparent layer on top: only the visible picture below takes the drag.
  assert.deepEqual(ids(draggableImages([visible, clear], 5, null)), [0]);
  // Transparent layer below: the visible top one takes it.
  assert.deepEqual(ids(draggableImages([image(0, { opacity: 0 }), image(1)], 5, null)), [1]);
  // Fully opaque on top keeps its normal priority (drawn last = on top).
  assert.deepEqual(ids(draggableImages([visible, image(1, { opacity: 100 })], 5, null)), [0, 1]);
  // A layer still fading in from zero does not take drags until it shows.
  const fading = image(1, { fade: 1 }, 4, 10);
  assert.deepEqual(ids(draggableImages([visible, fading], 4.0, null)), [0]);
  assert.deepEqual(ids(draggableImages([visible, fading], 4.5, null)), [0, 1]);
  // Chosen on the timeline: a hidden layer stays editable on purpose.
  assert.deepEqual(ids(draggableImages([visible, clear], 5, { kind: 'image', index: 1 })), [0, 1]);
  assert.deepEqual(ids(draggableImages([visible, clear], 5, { kind: 'lyric', index: 1 })), [0]);
  // Hidden image track or outside its time: nothing.
  assert.deepEqual(draggableImages([visible], 5, null, false), []);
  assert.deepEqual(draggableImages([visible], 10, null), []);
});

test('A drag that snaps back holds no copy, and a late answer never clears a newer drag', () => {
  assert.equal(changesPlacement(0, 0, 1), false, 'snapped back to centre');
  assert.equal(changesPlacement(0.0004, 0, 1.00005), false);
  assert.equal(changesPlacement(0.4, 0, 1), true);
  assert.equal(changesPlacement(0, 0, 1.2), true, 'a resize');
  const first = { seq: 1 }, second = { seq: 2 };
  assert.equal(settleHeld(first, 1), null, 'its own edit settled: let go');
  assert.equal(settleHeld(second, 1), second, 'an older edit settling keeps the newer copy');
  assert.equal(settleHeld(null, 1), null);
});
