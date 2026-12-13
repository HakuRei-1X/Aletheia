// Run in an isolated Studio profile with a single six-word cue from 1 to 4 s.
import assert from 'node:assert/strict';

export async function checkLyricPhrasing({evaluate,runtime,wait}) {
  const invoke=(cmd,args={})=>evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)},${JSON.stringify(args)})`);
  const {prefs}=await invoke('ai_settings');
  const settings=await invoke('set_ai_settings',{prefs:{...prefs,ai_provider:0,ai_assistant_dir:runtime}});
  assert.equal(settings.found,runtime);
  await evaluate(`(() => {
    window.qaSteps=[];
    const api=window.__TAURI_INTERNALS__;
    const handler=api.transformCallback(({payload})=>window.qaSteps.push(payload));
    return api.invoke('plugin:event|listen',{event:'celine-step',target:{kind:'Any'},handler});
  })()`);
  const baseline=await invoke('native_plan');
  const cases=[
    ['can u make it impact the lines are too long',3],
    ['not that impact lyric impact i want it to be shorter each line',3],
    ['AI: Regroup my captions into pairs of words',2],
  ];
  for(const [request,limit] of cases) {
    await evaluate('window.qaSteps=[]');
    const answer=await invoke('celine',{request,history:[],playhead:1,selectedClip:null,selectedAudio:null});
    const model=request.startsWith('AI:');
    const steps=await evaluate('window.qaSteps');
    assert.equal(steps.some(step=>/asking my local model/i.test(step)),model,JSON.stringify(steps));
    assert.equal(answer.drafts.length,1,JSON.stringify(answer));
    assert.match(answer.reply,model?/^(?!Local model|AI server)/:/^Built-in edit/);
    const {id,title}=answer.drafts[0];
    assert.equal(title,'Shorter lyric lines');
    await invoke('preview_draft',{id});
    await invoke('preview_draft',{id:null});
    assert.deepEqual(await invoke('native_plan'),baseline);
    const {project:{lyrics}}=await invoke('keep_draft',{id});
    assert.equal(lyrics.map(l=>l.name).join(' '),'Keep every single word I wrote');
    assert.equal(lyrics.length,6/limit);
    assert.equal(lyrics[0].start,1);
    assert.equal(lyrics.at(-1).end,4);
    for(const [i,line] of lyrics.entries()){
      assert.equal(line.name.split(' ').length,limit);
      if(i)assert.equal(line.start,lyrics[i-1].end);
    }
    const undone=await invoke('edit',{edit:{op:'undo'}});
    assert.equal(undone.project.lyrics.length,1);
    assert.deepEqual(await invoke('native_plan'),baseline);
    console.log(answer.reply,lyrics.map(l=>l.name));
  }
  // Exercise the same composer and draft actions the user clicked.
  const send=text=>evaluate(`(() => {
    const field=document.querySelector('#ask');
    field.value=${JSON.stringify(text)};
    field.dispatchEvent(new Event('input',{bubbles:true}));
    field.form.requestSubmit();
  })()`);
  const click=label=>evaluate(`[...document.querySelectorAll('.celine .draft button')].find(b=>b.textContent.trim()===${JSON.stringify(label)}).click()`);
  await send(cases[0][0]);
  await wait("!!document.querySelector('.celine .draft')");
  await click('Preview');
  await wait("document.querySelector('.celine .draft').innerText.includes('Stop')");
  await click('Keep');
  await wait("!!document.querySelector('header button[aria-label=Undo]:enabled')");
  await evaluate("document.querySelector('header button[aria-label=Undo]').click()");
  await wait("!!document.querySelector('header button[aria-label=Undo]:disabled')");
  await send(cases[1][0]);
  await wait("document.querySelectorAll('.celine .draft').length>=2");
  assert.ok(!await evaluate("document.querySelector('.celine .body').textContent.includes('Impact hit')"));
}
