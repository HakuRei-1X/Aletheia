// Run with video.json in an isolated Studio QA profile.
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { once } from 'node:events';

export async function checkWorkerPlan({ evaluate, runtime }) {
  const invoke = (cmd, args = {}) => evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)},${JSON.stringify(args)})`);
  const { prefs } = await invoke('ai_settings');
  const baseline = await invoke('native_plan');
  const ask = request => invoke('celine', {
    request:'AI: ' + request, history:[], playhead:0, selectedClip:0, selectedAudio:null
  });
  const undo = () => invoke('edit', {edit:{op:'undo'}});
  const local = await invoke('set_ai_settings', {prefs:{...prefs, ai_provider:0, ai_assistant_dir:runtime}});
  assert.equal(local.found,runtime);
  const answer = await ask('Mute clip 1 and set the music volume to 40%');
  console.log('Local model', JSON.stringify(answer));
  assert.match(answer.reply,/Local model/);
  assert.equal(answer.drafts.length,1);
  const [{id,review,lines}] = answer.drafts;
  assert.ok(review.length);
  assert.match(lines.join(' '), /muted the sound of clip 1/);
  assert.match(lines.join(' '), /music volume 40%/);
  await invoke('preview_draft',{id});
  await invoke('preview_draft',{id:null});
  assert.deepEqual(await invoke('native_plan'),baseline);
  const {project} = await invoke('keep_draft',{id});
  assert.deepEqual(project.clip_mutes,[true]);
  assert.equal(project.mixer.song_volume,0.4);
  assert.equal(project.mixer.ducking_enabled,false);
  const restored = (await undo()).project;
  assert.deepEqual(restored.clip_mutes,[false]);
  assert.equal(restored.mixer.song_volume,1);
  assert.deepEqual(await invoke('native_plan'),baseline);

  // Exercise the transport with deliberately invalid worker responses.
  let steps, seen;
  const server = createServer(async (req,res) => {
    let data = '';
    for await(const chunk of req) data += chunk;
    seen = JSON.parse(data);
    const content = JSON.stringify({steps,seconds:30,summary:'Proposed changes'});
    res.end(JSON.stringify({choices:[{message:{content}}]}));
  });
  server.listen(0,'127.0.0.1');
  await once(server,'listening');
  try {
    await invoke('set_ai_settings',{prefs:{...prefs, ai_provider:2, ai_key:'', ai_url:'http://127.0.0.1:'+server.address().port+'/v1'}});
    const plan = () => ask('plan: mute clip 1 and add a fade');
    steps = [{action:'mute',clip:1,muted:true},{action:'fades',clip:1,fade_in:30,fade_out:0}];
    await assert.rejects(plan(),/half the clip/);
    assert.equal(seen.response_format.json_schema.schema.properties.steps.items.oneOf.length,34);
    assert.equal(JSON.parse(seen.messages.at(-1).content).selected_clip,1);
    steps = [{action:'delete_clip',clip:20}];
    await assert.rejects(plan(),/does not exist/);
    steps = [{action:'unknown'}];
    await assert.rejects(plan(),/unknown variant/);
    steps = [{action:'duck_under_dialogue'}];
    await assert.rejects(plan(),/suggested dialogue ducking/);
    assert.deepEqual(await invoke('native_plan'),baseline);
    steps = [{action:'mute',clip:1,muted:true},{action:'fades',clip:1,fade_in:0.5,fade_out:0.3}];
    const result = await plan();
    assert.equal(result.drafts.length,1);
    const kept = await invoke('keep_draft',{id:result.drafts[0].id});
    assert.deepEqual(kept.project.clip_fades,[[0.5,0.3]]);
    assert.deepEqual(kept.project.clip_mutes,[true]);
    await undo();
    assert.deepEqual(await invoke('native_plan'),baseline);
    console.log('Server schema, context, rejection, atomic keep and undo passed.');
  } finally {
    server.close();
    await invoke('set_ai_settings',{prefs});
  }
}
