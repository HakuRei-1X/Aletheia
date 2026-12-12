// Run on video.json with a local GGUF runtime in an isolated QA profile.
import assert from 'node:assert/strict';

export async function checkDirection({evaluate,runtime}) {
  const invoke = (cmd,args={}) => evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)},${JSON.stringify(args)})`);
  const {prefs} = await invoke('ai_settings');
  const before = await invoke('native_plan');
  const look = async () => Object.fromEntries((await invoke('look')).properties.map(p=>[p.key,p.value]));
  const original = await look();
  const ask = request => invoke('celine',{request,history:[],playhead:0,selectedClip:null,selectedAudio:null});
  try {
    const settings=await invoke('set_ai_settings',{prefs:{...prefs,ai_provider:0,ai_assistant_dir:runtime}});
    assert.equal(settings.found,runtime);
    for(const request of ['make it bigger','undo the second one','try another',"don't start over",'do not save project']) {
      const answer=await ask(request);
      assert.match(answer.reply,/^(Which|I’ll leave).*\?/);
      assert.equal(answer.action,undefined);
      assert.deepEqual(answer.drafts,[]);
    }
    assert.equal((await ask('can you please open the inspector?')).action,'Inspector');
    assert.deepEqual(await invoke('native_plan'),before);
    for (const request of ['make it pop','more energy','make it hype','give it a moody look']) {
      const answer=await ask(request);
      console.log(request,answer.reply);
      assert.match(answer.reply,/^Local model/);
      assert.equal(answer.drafts.length,1);
      const {id}=answer.drafts[0];
      await invoke('preview_draft',{id});
      await invoke('preview_draft',{id:null});
      assert.deepEqual(await look(),original);
      await invoke('keep_draft',{id});
      const applied=await look();
      assert.ok(applied['fx.contrast']>original['fx.contrast']);
      assert.ok(request.includes('moody') ? applied['fx.saturation']<original['fx.saturation'] : applied['fx.saturation']>original['fx.saturation']);
      await invoke('edit',{edit:{op:'undo'}});
      assert.deepEqual(await look(),original);
      assert.deepEqual(await invoke('native_plan'),before);
    }
  } finally {
    await invoke('set_ai_settings',{prefs});
  }
}
