import test from 'node:test';
import assert from 'node:assert/strict';
import { referenceIntent } from '../src/lib/references.ts';

test('only explicit search or link requests prepare a consent prompt', () => {
  for (const text of ['search the transcript for hello','add captions','show me where the mixer is','check the timeline','look at clip 2']) {
    assert.equal(referenceIntent(text),null);
  }
  assert.deepEqual(referenceIntent('Search Wikipedia for film editing'),{source:'wiki',input:'film editing'});
  assert.deepEqual(referenceIntent('can you search the internet for color grading'),{source:'web',input:'color grading'});
  assert.deepEqual(referenceIntent('find references for neon lighting'),{source:'web',input:'neon lighting'});
  assert.deepEqual(referenceIntent('see https://example.org/story?x=2 thanks'),{source:'link',input:'https://example.org/story?x=2'});
  assert.deepEqual(referenceIntent('www.example.org'),{source:'link',input:'https://www.example.org'});
});
