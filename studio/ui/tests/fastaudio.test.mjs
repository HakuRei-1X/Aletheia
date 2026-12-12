import assert from 'node:assert/strict';
import test from 'node:test';
import { duckedVolume, FastAudio, gainAt } from '../src/lib/fastaudio.ts';

test('ducking includes both ramps and leaves audio outside the range alone', () => {
  const ducking = { ranges: [[4, 6], [8, 9]], ramp: 0.5, level: 0.25 };
  assert.equal(duckedVolume(ducking, 3), 1);
  assert.equal(duckedVolume(ducking, 3.75), 0.625);
  assert.equal(duckedVolume(ducking, 5), 0.25);
  assert.equal(duckedVolume(ducking, 6.25), 0.625);
  assert.equal(duckedVolume(ducking, 7), 1);
  assert.equal(duckedVolume(ducking, 8.75), 0.25);
});

test('clip fades follow original bounds when an overlap hides part of the clip', () => {
  const sound = { start: 4, end: 8, envelope_start: 2, envelope_end: 9, fade_in: 1, fade_out: 2, volume: 1.5 };
  assert.equal(gainAt(sound, sound.start), 1.5);
  assert.equal(gainAt(sound, 7.5), 1.125);
});

test('coincident sounds play independently and pause and seek together', (context) => {
  const elements = [];
  const Audio = class {
    paused = true;
    currentTime = 0;
    duration = 10;

    constructor() { elements.push(this); }
    pause() { this.paused = true; }
    play() { this.paused = false; return Promise.resolve(); }
    removeAttribute() {}
    load() {}
  };
  const oldAudio = globalThis.Audio;
  globalThis.Audio = Audio;
  context.after(() => {
    if (oldAudio === undefined) delete globalThis.Audio;
    else globalThis.Audio = oldAudio;
  });

  const sound = {
    id: 'first', path: 'audio.wav', start: 0, end: 5, source: 0.5, speed: 1,
    envelope_start: 0, envelope_end: 5, fade_in: 0, fade_out: 0, volume: 1, music: true,
  };
  const plan = { sounds: [sound, { ...sound, id: 'second' }], mix_gain: 0.85, ducking: null };
  const mixer = new FastAudio(assert.fail);
  mixer.tick(plan, { 'audio.wav': 'audio.wav' }, 1, false);
  assert.equal(elements.length, 2);
  assert.ok(elements.every((element) => !element.paused && element.currentTime === 1.5));
  assert.ok(elements.every((element) => element.volume === 0.85));
  mixer.tick(plan, { 'audio.wav': 'audio.wav' }, 1, false, true);
  assert.ok(elements.every((element) => !element.paused && element.volume === 0));
  mixer.tick(plan, { 'audio.wav': 'audio.wav' }, 1, false, false);
  assert.equal(elements.length, 2);
  assert.ok(elements.every((element) => !element.paused && element.volume === 0.85));
  mixer.tick(plan, { 'audio.wav': 'audio.wav' }, 1.01, false, false, 0.4);
  assert.equal(elements.length, 2);
  assert.ok(elements.every(element => !element.paused && Math.abs(element.volume - 0.34) < 1e-9));
  mixer.pause();
  assert.ok(elements.every((element) => element.paused));
  mixer.tick(plan, { 'audio.wav': 'audio.wav' }, 3, true);
  assert.ok(elements.every((element) => !element.paused && element.currentTime === 3.5));
  mixer.clear();
  assert.ok(elements.every((element) => element.paused));
});
