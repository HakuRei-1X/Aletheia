import test from 'node:test';
import assert from 'node:assert/strict';
import { setImmediate as settle } from 'node:timers/promises';
import { overviewWindow, followPosition, SourceQueue, sourceStart, frameIndex, paintStrip, fadeHandles, hitFade, dragFade } from '../src/lib/timelineMedia.ts';

test('visible split sources decode once, evict old media and reject stale results', async () => {
  const calls = [];
  const pending = [];
  let paints = 0;
  const queue = new SourceQueue(2, path => {
    calls.push(path);
    return new Promise(resolve => pending.push(resolve));
  }, () => paints++);
  queue.update(1, ['a','a','b']);
  assert.deepEqual(calls, ['a']);
  queue.update(2, ['a','c']);
  pending.shift()('old a');
  await settle();
  assert.equal(queue.get('a'), undefined);
  pending.shift()('new a');
  await settle();
  pending.shift()('new c');
  await settle();
  assert.equal(queue.get('a'), 'new a');
  queue.update(2, ['a','d']);
  pending.shift()('new d');
  await settle();
  assert.equal(queue.get('c'), undefined);
  assert.deepEqual(calls, ['a','a','c','d']);
  assert.equal(paints, 3);
});

test('overview pans within the project and follow leaves visible positions alone', () => {
  assert.equal(overviewWindow(7,1,10,4), 6);
  assert.equal(overviewWindow(9,1,10,4), 6);
  assert.equal(overviewWindow(0,1,10,4), 0);
  assert.equal(followPosition(3,1,4,6), 1);
  assert.equal(followPosition(0,3,4,6), 0);
  assert.equal(followPosition(10,0,4,6), 6);
});

test('failed samples stay cached without retry loops', async () => {
  let calls = 0;
  const queue = new SourceQueue(1, async () => { calls++; throw Error('missing'); }, () => {});
  queue.update(1, ['a']);
  await settle();
  queue.update(1, ['a']);
  await settle();
  assert.equal(calls, 1);
  assert.equal(queue.get('a'), null);
});

test('strip and waveform use the trimmed source offset and effective rate', () => {
  const source = { path:'video', from:3, rate:2 }, item = { start:2, end:5 };
  assert.equal(sourceStart(source, item, 4, 7), 3);
  assert.equal(sourceStart(source, item, 2.5, 5), 4);
  assert.equal(sourceStart(source, item, 2, 4), 3);
  const tiles = [];
  paintStrip({drawImage: (_, x) => tiles.push(x / 128)},
    {image:{}, duration:12, frames:12, width:128, height:72},
    3, 6, {x0:30,x1:300,top:0,h:40});
  assert.deepEqual(tiles, [4,6,8]);
  assert.equal(frameIndex(12,12,12), 11);
  assert.equal(frameIndex(-1,12,12), 0);
});

test('fade handles preserve trim grips and both remain usable when touching', () => {
  const box = { x0:20, x1:250, top:30, h:40 };
  const h = fadeHandles(box, 5, [0,0]);
  assert.equal(hitFade(h, 25), null);
  assert.equal(hitFade(h, 35), 0);
  assert.equal(hitFade(h, 235), 1);
  assert.deepEqual(dragFade([0,0], 1, -40 / h.scale, 5), [0,1]);
  assert.deepEqual(dragFade([0,1], 0, 100, 5), [4,1]);
  assert.deepEqual(dragFade([4,1], 1, 2, 5), [4,0]);
  const meeting = fadeHandles(box, 5, [4,1]);
  assert.equal(hitFade(meeting, meeting.left - 2), 0);
  assert.equal(hitFade(meeting, meeting.right + 2), 1);
  assert.equal(fadeHandles({...box, x1:35}, 5, [0,0]), null);
});
