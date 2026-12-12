import test from 'node:test';
import assert from 'node:assert/strict';
import { pickLine, remapLines, shiftGroup } from '../src/lib/lyricSelection.ts';

test('range and toggle use the visible cues and retain an active cue', () => {
  const visible = [0,2,3,6];
  const range = pickLine([2],2,6,visible,false,true);
  assert.deepEqual(range, {indices:[2,3,6],anchor:2,active:6});
  const fewer = pickLine(range.indices,2,6,visible,true,false);
  assert.deepEqual(fewer.indices, [2,3]);
  assert.equal(fewer.active,3);
  assert.equal(pickLine([2],2,2,visible,true,false).active, null);
});

test('group drag clamps at zero and remaps stable equal-time ties', () => {
  const lines = [0,1,2,4].map(start => ({start}));
  assert.equal(shiftGroup(lines,[1,3],-9), -1);
  assert.deepEqual(remapLines(lines,{kind:'shift',indices:[1,3],seconds:-9}), [0,1,2,3]);
  assert.deepEqual(remapLines(lines,{kind:'shift',indices:[0,1],seconds:2}), [0,2,1,3]);
  assert.deepEqual(remapLines(lines,{kind:'stretch',indices:[1,2],factor:4}), [0,1,3,2]);
});
