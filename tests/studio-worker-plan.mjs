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
  assert.deepEqual(answer.drafts[0].step_numbers,[1,2]);
  const volume=lines.findIndex(line=>line.includes('music volume'))+1;
  const askStep=n=>invoke('celine',{request:'undo #'+id+'.'+n,history:[],playhead:0});
  await assert.rejects(askStep(3),/did not change/);
  const reversal=await askStep(volume);
  assert.equal(reversal.drafts.length,1);
  const reverseId=reversal.drafts[0].id;
  await invoke('preview_draft',{id:reverseId});
  await invoke('preview_draft',{id:null});
  const partial=(await invoke('keep_draft',{id:reverseId})).project;
  assert.deepEqual(partial.clip_mutes,[true]);
  assert.equal(partial.mixer.song_volume,1);
  const combined=(await undo()).project;
  assert.deepEqual(combined.clip_mutes,[true]);
  assert.equal(combined.mixer.song_volume,0.4);
  console.log('Reversed just the volume step of a real local model plan and preserved clip mute.');
  const restored = (await undo()).project;
  assert.deepEqual(restored.clip_mutes,[false]);
  assert.equal(restored.mixer.song_volume,1);
  assert.deepEqual(await invoke('native_plan'),baseline);

  for (const at of [1,3]) await invoke('edit',{edit:{op:'split',at,snap_beats:false}});
  const selected = (index=1) => invoke('celine',{
    request:'AI: plan: mute the selected clip', history:[], playhead:0, selection:{kind:'clip',index}
  });
  const localTarget = await selected();
  assert.match(localTarget.reply,/Local model/);
  assert.equal(localTarget.drafts.length,1);
  const localKept = await invoke('keep_draft',{id:localTarget.drafts[0].id});
  assert.deepEqual(localKept.project.clip_mutes,[false,true,false]);
  assert.deepEqual((await undo()).project.clip_mutes,[false,false,false]);
  await undo();
  await undo();
  assert.deepEqual(await invoke('native_plan'),baseline);
  console.log('Local model muted only the selected middle clip.');

  // Exercise the transport with deliberately invalid worker responses.
  let steps, seen, duringTurn;
  const server = createServer(async (req,res) => {
    let data = '';
    for await(const chunk of req) data += chunk;
    seen = JSON.parse(data);
    if (duringTurn) { const edit=duringTurn; duringTurn=null; await edit(); }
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
    // Change the live project while the server holds the reply. Change it
    // again after Preview. Keep and Undo must both preserve the manual work.
    const manual = edit => invoke('edit',{edit});
    const split = () => manual({op:'split',at:2,snap_beats:false});
    duringTurn = () => manual({op:'output',name:'Manual rename'});
    const pending = (await plan()).drafts[0].id;
    await invoke('preview_draft',{id:pending});
    await manual({op:'output',fps:48});
    const merged = (await invoke('keep_draft',{id:pending})).project;
    assert.equal(merged.name,'Manual rename');
    assert.equal(merged.fps,48);
    assert.deepEqual(merged.clip_mutes,[true]);
    await assert.rejects(invoke('keep_draft',{id:pending}),/expired/);
    const manualOnly = (await undo()).project;
    assert.deepEqual(manualOnly.clip_mutes,[false]);
    assert.equal(manualOnly.name,'Manual rename');
    assert.equal(manualOnly.fps,48);
    await undo();
    await undo();
    duringTurn=split;
    await assert.rejects(plan(),/Video clips changed/);
    await undo();
    const conflict = (await plan()).drafts[0].id;
    await invoke('preview_draft',{id:conflict});
    await split();
    await assert.rejects(invoke('preview_draft',{id:conflict}),/Video clips changed/);
    await assert.rejects(invoke('keep_draft',{id:conflict}),/Video clips changed/);
    await undo();
    assert.deepEqual(await invoke('native_plan'),baseline);
    console.log('Compatible changes, Keep, Undo and conflicts during and after inference passed.');
    // The model may return "all" or a neighbor even for a specific selection.
    for (const at of [1,3]) await invoke('edit',{edit:{op:'split',at,snap_beats:false}});
    await assert.rejects(selected(9),/Select the item again/);
    steps = [{action:'mute',clip:1,muted:true}];
    await assert.rejects(selected(),/different clip/);
    const choices = seen.response_format.json_schema.schema.properties.steps.items.oneOf;
    assert.deepEqual(choices.map(c=>c.properties.action.enum),[['mute']]);
    steps = [{action:'mute',clip:2,muted:false}];
    await assert.rejects(selected(),/does not match/);
    steps = [{action:'music_volume',volume:0.2}];
    await assert.rejects(selected(),/does not match/);
    steps = [{action:'mute',clip:0,muted:true}];
    const targeted = await selected();
    const context = JSON.parse(seen.messages.at(-1).content);
    assert.equal(context.selected_clip,2);
    assert.equal(context.selection.start,1);
    assert.equal(context.selection.duration,2);
    const targetId = targeted.drafts[0].id;
    const changed = await invoke('keep_draft',{id:targetId});
    assert.deepEqual(changed.project.clip_mutes,[false,true,false]);
    await selected(2);
    const next = JSON.parse(seen.messages.at(-1).content);
    assert.ok(next.previous_drafts.some(d=>d.id===targetId && d.status==='kept'));
    assert.deepEqual((await undo()).project.clip_mutes,[false,false,false]);
    await undo();
    await undo();
    assert.deepEqual(await invoke('native_plan'),baseline);
    console.log('Server schema, context, rejection, atomic keep and undo passed.');
  } finally {
    server.close();
    await invoke('set_ai_settings',{prefs});
  }
}
