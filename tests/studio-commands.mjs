// Windows WebView2 integration. One 5s video with audio, two cues, a
// separate track, and a 10s main song with a regular beat and no markers.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';

export async function checkCommands({evaluate,wait}) {
  const invoke = (cmd,args={}) => evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)},${JSON.stringify(args)})`);
  const ask = (request,playhead=0.25,selection=null,options={}) =>
    invoke('celine',{request,playhead,selection,options,history:[]});
  const edit = edit => invoke('edit',{edit});
  const undo = async () => (await edit({op:'undo'})).project;
  const keep = async id => (await invoke('keep_draft',{id})).project;
  const draft = async (...args) => {
    const result=await ask(...args);
    assert.equal(result.action,undefined,JSON.stringify(result));
    assert.equal(result.drafts.length,1,JSON.stringify(result));
    const {id}=result.drafts[0];
    await invoke('preview_draft',{id});
    await invoke('preview_draft',{id:null});
    return id;
  };

  // Exercise the real composer and Svelte action bridge as well as dispatch.
  const send = async text => {
    await wait("!!document.querySelector('#ask:enabled')");
    await evaluate(`(() => {
      const field=document.querySelector('#ask');
      field.value=${JSON.stringify(text)};
      field.dispatchEvent(new Event('input',{bubbles:true}));
      field.form.requestSubmit();
    })()`);
  };
  const canUndo = "!!document.querySelector('header button[aria-label=Undo]:enabled')";
  const canRedo = "!!document.querySelector('header button[aria-label=Redo]:enabled')";
  assert.equal(await evaluate(canUndo),false);
  await send('Cinematic bars');
  await wait("!!document.querySelector('.celine .draft .keep:enabled')");
  await evaluate("document.querySelector('.celine .draft .acts button').click()");
  await wait("!!document.querySelector('.celine .draft.on .keep:enabled')");
  assert.equal(await evaluate(canUndo),false);
  await evaluate("document.querySelector('.celine .draft .keep').click()");
  await wait(canUndo);
  await send('Undo edit');
  await wait(canRedo);
  assert.equal(await evaluate(canUndo),false);
  await send('Redo edit');
  await wait(canUndo);
  await send('Undo edit');
  await wait(canRedo);
  console.log('Composer, Preview, Keep, Undo edit and Redo edit passed.');

  // Inspect dispatch only. Do not click destructive or file commands.
  const catalog=readFileSync(new URL('../studio/src/celine/commands.rs',import.meta.url),'utf8');
  const buttons=[...catalog.matchAll(/\(\s*"([^"]+)",\s*Ui,/g)].map(m=>m[1]);
  assert.ok(buttons.length>=35);
  for (const label of buttons) {
    const result=await ask(label);
    assert.equal(result.action,label,JSON.stringify(result));
    assert.equal(result.drafts.length,0);
  }
  console.log(buttons.length+' UI commands dispatched through chat.');
  for (const phrase of ["Don't join clips","Never start over","Do not detect beats"]) {
    const result=await ask(phrase);
    assert.equal(result.action,undefined);
    assert.equal(result.drafts.length,0);
  }
  const plan=await invoke('native_plan');
  const bars=await draft('Please add cinematic bars here');
  assert.deepEqual(await invoke('native_plan'),plan);
  const edited=await keep(bars);
  assert.equal(edited.effects.length,1);
  assert.equal(edited.effects[0].name,'Cinematic bars');
  assert.equal(edited.effects[0].start,0.25);
  assert.equal((await undo()).effects.length,0);

  await assert.rejects(ask('Join clips'),/split pair/);
  const stale=await draft('Cinematic bars');
  assert.equal((await keep(await draft('Split at playhead',2))).clips.length,2);
  await assert.rejects(keep(stale),/Video clips/);
  assert.equal((await keep(await draft('Join clips'))).clips.length,1);
  assert.equal((await undo()).clips.length,2);
  assert.equal((await undo()).clips.length,1);
  console.log('Bars, split, join, stale draft and editor undo passed.');

  const clip={kind:'clip',index:0}, lyric={kind:'lyric',index:0};
  for (const [name,check] of [
    ['Duplicate selected',p=>p.clips.length===2],
    ['Toggle clip mute',p=>p.clip_mutes[0]],
    ['Detach audio',p=>p.mixer.tracks.length===2],
    ['Delete selected',p=>p.clips.length===0],
  ]) {
    assert.ok(check(await keep(await draft(name,0.25,clip))),name);
    assert.equal((await undo()).clips.length,1);
  }
  assert.equal((await keep(await draft('Lower clip',0.25,clip))).clips[0].track,1);
  assert.equal((await keep(await draft('Raise clip',0.25,clip))).clips[0].track,0);
  await undo();
  await undo();
  const selection={lines:[0,1]};
  const review=async name=>(await keep(await draft(name,1,lyric,selection))).lyrics;
  assert.ok((await review('Mark selected lyrics reviewed')).every(l=>l.reviewed));
  assert.ok((await review('Mark selected lyrics unreviewed')).every(l=>!l.reviewed));
  await undo();
  await undo();
  assert.equal((await keep(await draft('Merge selected lyrics',1,lyric,selection))).lyrics.length,1);
  assert.equal((await undo()).lyrics.length,2);
  assert.ok((await keep(await draft('Toggle caption lock'))).tracks.lock_lyrics);
  await assert.rejects(ask('Delete selected',1,lyric,selection),/locked/);
  await undo();
  console.log('Clip and multi-line selection, detach, mute and lock passed.');

  await assert.rejects(ask('Detect beats',0,null,{busy:true}),/Wait/);
  const beats=await draft('Detect beats');
  const detected=await keep(beats);
  assert.ok(detected.beats.length>2);
  assert.ok((await keep(await draft('Cut on beats'))).clips.length>1);
  assert.equal((await undo()).clips.length,1);
  assert.equal((await undo()).beats.length,0);
  console.log('Beat analysis, beat cuts and separate undo passed.');
}
