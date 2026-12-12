// speech.json contains a recording about a blue bird and two unrelated captions.
import assert from 'node:assert/strict';

export async function checkModelSpeech({evaluate,runtime}) {
  const invoke=(cmd,args={})=>evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)},${JSON.stringify(args)})`);
  const {prefs}=await invoke('ai_settings');
  const settings=await invoke('set_ai_settings',{prefs:{...prefs,ai_provider:0,ai_assistant_dir:runtime}});
  assert.equal(settings.found,runtime);
  await evaluate(`(() => {
    window.speechSteps=[];
    const api=window.__TAURI_INTERNALS__;
    const handler=api.transformCallback(({payload})=>window.speechSteps.push(payload));
    return api.invoke('plugin:event|listen',{event:'celine-step',target:{kind:'Any'},handler});
  })()`);
  const baseline=await invoke('native_plan');
  const ask=request=>invoke('celine',{turnId:91,request:'AI: '+request,history:[],playhead:0,selectedClip:null,selectedAudio:null});
  const answer=await ask('Transcribe my main song in English with Whisper tiny, word by word, lead 0.12, disable alignment');
  const steps=await evaluate('window.speechSteps');
  assert.ok(steps.some(s=>/asking my local model/i.test(s)),JSON.stringify(steps));
  assert.ok(steps.some(s=>s.startsWith('Whisper ·')),JSON.stringify(steps));
  assert.equal(answer.drafts.length,1,JSON.stringify(answer));
  const {id,lines}=answer.drafts[0];
  assert.match(lines[0],/main song.*tiny.*en.*word grouping.*0.12s.*alignment false/);
  await invoke('preview_draft',{id});
  await invoke('preview_draft',{id:null});
  assert.deepEqual(await invoke('native_plan'),baseline);
  const {project}=await invoke('keep_draft',{id});
  const lyrics=project.lyrics;
  assert.match(lyrics.map(l=>l.name).join(' '),/blue bird/i);
  assert.ok(lyrics.length>5 && lyrics.every(l=>l.start>=0 && l.end>l.start && l.end<=project.duration+.001));
  const undo=await invoke('edit',{edit:{op:'undo'}});
  assert.deepEqual(undo.project.lyrics.map(l=>l.name),['First line','Second line']);
  assert.deepEqual(await invoke('native_plan'),baseline);
  await assert.rejects(ask('Transcribe the selected audio track in English with Whisper tiny'),/Select an audio track/i);
  // Cancel after the model has returned and Whisper has claimed the job.
  await evaluate("window.speechSteps=[]");
  const pending=ask('Transcribe my main song in English with Whisper tiny').then(()=>null,e=>String(e));
  for(let i=0;i<600;i++){
    if(await evaluate("window.speechSteps.some(s=>s.startsWith('Whisper ·'))"))break;
    await new Promise(r=>setTimeout(r,50));
  }
  await new Promise(r=>setTimeout(r,50));
  assert.equal(await invoke('cancel_celine',{turnId:90}),false);
  assert.equal(await invoke('cancel_celine',{turnId:91}),true);
  assert.match(await pending,/cancel/i);
  assert.deepEqual(await invoke('native_plan'),baseline);
  console.log({steps,count:lyrics.length,first:lyrics[0].start,last:lyrics.at(-1).end});
}
