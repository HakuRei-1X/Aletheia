// Run in a fresh Windows app on a 10 s clip with spoken "blue bird".
// For mixer checks add a 10 s click track as main song and four transcript cues.
import assert from 'node:assert/strict';

export async function checkEditingDrafts({ evaluate, voice }) {
  const invoke = (name, args = {}) => evaluate(
    "window.__TAURI_INTERNALS__.invoke(" + JSON.stringify(name) + "," + JSON.stringify(args) + ")");
  const cases = voice ? [
    ['Add captions', (p, plan) => assert.match(plan.captions.map(c=>c.text).join(' '), /blue bird/i)],
    ['Make a 5-second vertical promo from this interview with captions', (p, plan) => {
      assert.deepEqual([p.width, p.height], [1080, 1920]);
      assert.ok(p.duration > 0 && p.duration <= 5.1 && p.lyrics.length > 0);
      assert.equal(plan.grade.zoom, 3.17);
    }],
  ] : [
    ['Make the music quieter', p => assert.ok(p.mixer.song_volume < 1)],
    ['Lower the music under dialogue', (p, plan) => {
      assert.ok(p.mixer.ducking_enabled && p.mixer.ducking_ranges > 0);
      assert.equal(plan.ducking.level, .25);
      assert.ok(plan.ducking.ranges.some(([a,b]) => a <= 3 && b >= 4.5));
    }],
    ['Cut to the beat', p => {
      assert.ok(p.clips.length > 5);
      assert.ok(p.clips.slice(1).every(c => p.beats.some(b => Math.abs(b - c.start) < .002)));
    }],
    ['Make it black and white', (p, plan) => assert.equal(plan.grade.saturation, 0)],
    ['Speed up all clips 1.5x', (p, plan) => assert.equal(plan.segments[0].speed, 1.5)],
  ];
  const results = [];
  const baseline = await invoke('native_plan');
  for (const [request, check] of cases) {
    const answer = await invoke('celine', {request, history:[], playhead:0, selectedClip:null, selectedAudio:null});
    assert.equal(answer.drafts.length, 1, JSON.stringify(answer));
    const {id} = answer.drafts[0];
    await invoke('preview_draft', {id});
    await invoke('preview_draft', {id:null});
    const {project:p} = await invoke('keep_draft', {id});
    check(p, await invoke('native_plan'));
    results.push([request, p.duration, p.clips.length, p.lyrics.length]);
    await invoke('edit', {edit:{op:'undo'}});
    assert.deepEqual(await invoke('native_plan'), baseline, request);
  }
  return results;
}
