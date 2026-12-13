// Run on lyrics43.json with the Studio desktop smoke harness.
import assert from 'node:assert/strict';

export async function checkFollowUp({evaluate,connect,listViews,until}) {
  const invoke=(cmd,args={})=>evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)},${JSON.stringify(args)})`);
  const look=async()=>Object.fromEntries((await invoke('look')).properties.map(p=>[p.key,p.value]));
  const send=async (run,text,id)=>{
    await run(`(() => {
      const field=document.querySelector('#ask');
      field.value=${JSON.stringify(text)};
      field.dispatchEvent(new Event('input',{bubbles:true}));
      field.form.requestSubmit();
    })()`);
    try {
      await until(()=>run(`[...document.querySelectorAll('.draft strong')].some(e=>e.textContent.endsWith(' #${id}'))`),'missing proposal',60);
    } catch(e) {throw Error(text+' '+await run("document.querySelector('.celine .body').innerText"))}
  };
  const keep=async run=>{
    await until(()=>run(`(() => {
      const btn=[...document.querySelectorAll('.celine .draft .keep')].at(-1);
      if(!btn || btn.disabled) return false;
      btn.click(); return true;
    })()`),'Keep unavailable');
    await until(()=>run("!!document.querySelector('.celine .draft .acts button:not([disabled])') && !document.querySelector('.celine .draft .keep')"),'Keep failed');
  };
  const start=await look();
  await send(evaluate,'make captions bigger',1);
  await evaluate(`document.querySelector('button[aria-label="Open Céline in her own window"]').click()`);
  const view=await until(async()=>(await listViews()).find(v=>/[?&]celine\b/.test(v.url)),'missing popout');
  const mirror=await connect(view);
  try {
    await until(()=>mirror.evaluate("!!document.querySelector('.draft .keep')"),'draft missing in popout');
    await send(mirror.evaluate,'make it bigger',2);
    await send(mirror.evaluate,'try another',3);
    assert.deepEqual(await look(),start);
    await keep(mirror.evaluate);
    const bigger=await look();
    assert.ok(bigger['style.size']>start['style.size']);
    await send(mirror.evaluate,'make it black and white',4);
    await keep(mirror.evaluate);
    assert.equal((await look())['fx.saturation'],0);
    await invoke('edit',{edit:{op:'output',name:'Manual rename'}});
    await send(mirror.evaluate,'undo the second one',5);
    assert.equal((await look())['fx.saturation'],0);
    const close=JSON.stringify("button[aria-label=\"Close Céline's window\"]");
    await mirror.evaluate(`setTimeout(()=>document.querySelector(${close}).click(),50)`);
    await until(()=>evaluate("!!document.querySelector('.celine .draft .keep')"),'missing reversal on return');
    await keep(evaluate);
    assert.deepEqual(await look(),bigger);
    const undo=await invoke('edit',{edit:{op:'undo'}});
    assert.equal(undo.project.name,'Manual rename');
    assert.equal((await look())['fx.saturation'],0);
    await send(evaluate,'make captions bigger and set the music volume to 40%',6);
    const labels=await evaluate("[...document.querySelectorAll('.celine .draft')].at(-1).querySelector('ul').innerText");
    assert.match(labels,/#6\.1/);
    assert.match(labels,/#6\.2/);
    assert.doesNotMatch(labels,/#6\.3/);
    await keep(evaluate);
    const current=await look();
    assert.ok(current['style.size']>bigger['style.size']);
    await send(evaluate,'undo #6.2',7);
    await keep(evaluate);
    assert.deepEqual(await look(),current);
    const beforeStepUndo=(await invoke('edit',{edit:{op:'undo'}})).project;
    assert.equal(beforeStepUndo.mixer.song_volume,0.4);
    const afterStepUndo=(await invoke('edit',{edit:{op:'redo'}})).project;
    assert.equal(afterStepUndo.mixer.song_volume,1);
    assert.equal(afterStepUndo.name,'Manual rename');
    console.log('Numbered steps, targeted volume reversal, Undo and Redo passed.');
    console.log('Variations, pop-out, targeted reversal, unchanged rename and ordinary Undo passed.');
  } finally {mirror.socket.close()}
}
