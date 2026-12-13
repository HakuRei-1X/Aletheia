// Windows WebView2, with the video.json fixture.
import assert from 'node:assert/strict';

export async function checkInspector({evaluate,wait}){
  const invoke=(cmd,args={})=>evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)},${JSON.stringify(args)})`);
  const clip={kind:'clip',index:0}, track={kind:'audio',index:0}, line={kind:'lyric',index:0};
  const ask=(request,selection=clip)=>invoke('celine',{request,history:[],playhead:0,selection});
  const read=async(item,key)=>(await invoke('inspect',{item})).properties.find(p=>p.key===key).value;
  const undo=()=>invoke('edit',{edit:{op:'undo'}});
  const ready="!!document.querySelector('.celine .gear:enabled')";
  const send=async text=>{
    await wait(ready);
    await evaluate(`(() => {
      const field=document.querySelector('#ask');
      field.value=${JSON.stringify(text)};
      field.dispatchEvent(new Event('input',{bubbles:true}));
      field.form.requestSubmit();
    })()`);
  };
  const select="[...document.querySelectorAll('.pool .thumb')].find(b=>b.innerText.toLowerCase().includes('video'))";
  await wait(select+'!==undefined');
  await evaluate(select+'.click()');
  const inspectSpeed="document.querySelector('.inspector input[aria-label=\"Speed value\"]')";
  await wait(inspectSpeed+'?.valueAsNumber===1');
  await evaluate("document.querySelector('.celine-toggle').click()");
  await send('Inspect selection');
  await wait("document.querySelector('.celine .body')?.innerText.includes('Speed = 1×')");
  await send('Set inspector speed to 125%');
  await wait("!!document.querySelector('.celine .draft .keep:enabled')");
  await evaluate("document.querySelector('.celine .draft .acts button').click()");
  await wait("!!document.querySelector('.celine .draft.on .keep:enabled')");
  assert.equal(await read(clip,'speed'),1);
  await evaluate("document.querySelector('.celine .draft .keep').click()");
  await wait(ready);
  assert.equal(await read(clip,'speed'),1.25);
  await evaluate(select+'.click()');
  await wait(inspectSpeed+'?.valueAsNumber===1.25');
  await evaluate("document.querySelector('header button[aria-label=Undo]').click()");
  // Undo clears the selection. No control from the previous read should remain.
  await wait(inspectSpeed+'===null');
  assert.equal(await read(clip,'speed'),1);
  await evaluate(select+'.click()');
  await wait(inspectSpeed+'?.valueAsNumber===1');
  console.log('Inspector selection, chat read, speed proposal, preview, Keep and UI Undo passed.');
  for(const [item,key,field,value,expected] of [
    [line,'text','text','Back to Me!','Back to Me!'],
    [track,'length','Length (0 plays to the end)','2.5 seconds',2.5],
    [clip,'fade_in','fade in','0.35s',0.35],
    [clip,'muted','mute','on',true],
    [track,'volume','volume','75%',0.75]
  ]){
    const before=await read(item,key);
    const result=await ask('Set inspector '+field+' to '+value,item);
    assert.equal(result.drafts.length,1,JSON.stringify(result));
    assert.equal(await read(item,key),before);
    await invoke('keep_draft',{id:result.drafts[0].id});
    assert.equal(await read(item,key),expected);
    await undo();
    assert.equal(await read(item,key),before);
  }
  assert.match((await ask('Read inspector format')).reply,/320×180/);
  await assert.rejects(ask('Set inspector file to test.mp4'),/read-only/);
  await assert.rejects(ask('Set inspector speed to 5x'),/between/);
  await assert.rejects(ask('Inspect selection',null),/Select a timeline/);
  const stale=await ask('set inspector speed to 1.2x');
  await invoke('edit',{edit:{op:'split',at:2,snap_beats:false}});
  await assert.rejects(invoke('keep_draft',{id:stale.drafts[0].id}),/Video clips/);
  await undo();
  console.log('Case, punctuation, embedded to, units, read-only fields, missing target and stale writes passed.');
}
