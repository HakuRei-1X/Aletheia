import assert from 'node:assert/strict';
import test from 'node:test';
import {imageAlpha, imagePose} from '../src/lib/imagePose.ts';

const place = (extra = {}) => ({x: 50, y: 50, width: 20, rotation: 0, aspect: 0.5, path: 'a.png', keys: [], ...extra});

test('A fully transparent layer is invisible, so drags reach the picture below', () => {
  assert.equal(imageAlpha(place({opacity: 0}), 0, 10, 5), 0);
  assert.equal(imageAlpha(place({opacity: 100}), 0, 10, 5), 1);
  assert.equal(imageAlpha(place(), 0, 10, 5), 1, 'older projects without opacity stay visible');
});

test('Keyframed opacity and fades follow the renderer', () => {
  const keyed = place({keys: [{time: 0, x: 50, y: 50, width: 20, rotation: 0, opacity: 0, easing: 'linear'},
    {time: 1, x: 50, y: 50, width: 20, rotation: 0, opacity: 100, easing: 'linear'}]});
  assert.equal(imagePose(keyed, 0).opacity, 0);
  assert.ok(Math.abs(imagePose(keyed, 0.5).opacity - 0.5) < 1e-9);
  const faded = place({fade: 1});
  assert.equal(imageAlpha(faded, 2, 6, 2), 0);
  assert.ok(Math.abs(imageAlpha(faded, 2, 6, 2.5) - 0.5) < 1e-9);
  assert.equal(imageAlpha(faded, 2, 6, 4), 1);
});
