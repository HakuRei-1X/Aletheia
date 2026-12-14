import test from 'node:test';
import assert from 'node:assert/strict';
import { keepLocal } from '../src/lib/shortcutScope.ts';

const local = (key, modifiers = {}, button = false) => keepLocal({
  key, isComposing: false, ctrlKey: false, altKey: false, metaKey: false, shiftKey: false, ...modifiers,
}, button);

test('unrelated modifier chords cannot edit, import, play, or seek', () => {
  for (const key of ['a', 'b', 'i', 'n', 's', 'j', 'k', 'l', 'ArrowLeft', 'ArrowRight', 'Delete', ' ']) {
    assert.equal(local(key, { altKey: true }), true, 'Alt+' + key);
    assert.equal(local(key, { ctrlKey: true, altKey: true }), true, 'AltGr+' + key);
  }
  for (const key of ['i', 'n', 'o', 'b', 'k', 'd']) {
    assert.equal(local(key, { ctrlKey: true, shiftKey: true }), true, 'Ctrl+Shift+' + key);
    assert.equal(local(key, { metaKey: true }), true, 'Meta+' + key);
  }
  for (const key of ['.', ' ', 'Home', 'ArrowRight', 'Delete']) {
    assert.equal(local(key, { ctrlKey: true }), true);
  }
});

test('documented keyboard commands still reach the editor', () => {
  for (const key of ['a','b','c','d','i','k','n','o','s','v','y','z',',']) {
    assert.equal(local(key, { ctrlKey: true }), false, 'Ctrl+' + key);
  }
  for (const key of ['S','Z']) assert.equal(local(key, { ctrlKey: true, shiftKey: true }), false);
  assert.equal(local('p', { altKey: true }), false);
  assert.equal(local('a', { metaKey: true }), false);
  for (const key of ['ArrowLeft', 'ArrowRight', '?', '+']) assert.equal(local(key, { shiftKey: true }), false);
});

test('composition stays local, and keyboard focus owns Space without changing mouse playback', () => {
  for (const key of [' ', 'b', 's', 'Enter', 'Escape', '?']) assert.equal(local(key, { isComposing: true }), true);
  assert.equal(local(' ', {}, true), true);
  assert.equal(local(' '), false);
  assert.equal(local('l', {}, true), false);
});
