// Windows WebView2 regression on a five second project at 30 fps.
import assert from 'node:assert/strict';
import {setTimeout as delay} from 'node:timers/promises';

export async function checkExact({evaluate, wait}) {
  const time = "document.querySelector('.monitor .tc').value";
  const image = "document.querySelector('.monitor img.live')";
  const still = image+"?.src.includes('/frame?id=') && "+image+"?.naturalWidth>0";
  const play = "document.querySelector('.monitor button.play').click()";
  const paused = "!!document.querySelector('.monitor button[aria-label=Play]')";
  const key = k => evaluate("document.body.dispatchEvent(new KeyboardEvent('keydown',{key:"+JSON.stringify(k)+",bubbles:true}))");
  await wait(still);
  assert.equal(await evaluate("!!document.querySelector('.monitor video, .monitor button.mode')"),false);
  assert.equal(await evaluate("document.querySelector('.monitor .mode').textContent.trim()"),'Exact');
  await evaluate(`(async () => {
    const api=window.__TAURI_INTERNALS__;
    window.framesQA=[];
    window.errorsQA=[];
    for (const event of ['frame','stopped','notice']) {
      const handler = api.transformCallback(({payload:p})=>{
        if(event==='frame' && p.run_id!=null) window.framesQA.push([p.run_id,p.at,performance.now()]);
        if(p.error || (event==='notice' && /sound|audio|ffmpeg/i.test(p))) window.errorsQA.push(p);
      });
      await api.invoke('plugin:event|listen',{event,target:{kind:'Any'},handler});
    }
  })()`);
  await evaluate(play);
  await wait('window.framesQA.length >= 12');
  await wait(image+"?.src.includes('/stream?t=') && "+image+"?.naturalWidth>0");
  await wait("document.querySelector('.monitor canvas.playback')?.clientWidth>0 && !document.querySelector('.monitor img.live').clientWidth",30);
  const first = await evaluate('window.framesQA.slice()');
  assert.equal(first[0][1],0);
  assert.ok(first.every(([id,t],i)=>id===first[0][0] && (!i || t>first[i-1][1])));
  await key('End');
  await wait(paused+' && '+time+"==='00:00:05:00'");
  await wait(still);
  await delay(350);
  assert.equal(await evaluate("!!document.querySelector('.monitor canvas.playback')"),false);
  assert.equal(await evaluate(time),'00:00:05:00');
  await evaluate(play);
  await wait('window.framesQA.at(-1)[0] !== '+first[0][0]);
  await key('Home');
  await wait(paused+' && '+time+"==='00:00:00:00'");
  await evaluate(play);
  await key('End');
  await delay(500);
  assert.equal(await evaluate(time),'00:00:05:00');
  await key('Home');
  await evaluate(play);
  await wait(paused+' && '+time+"==='00:00:05:00'",150);
  await wait(still);
  const frames = await evaluate("window.framesQA.filter(([id])=>id===window.framesQA.at(-1)[0])");
  const elapsed = (frames.at(-1)[2]-frames[0][2])/1000;
  assert.equal(frames[0][1],0);
  assert.ok(frames.length>=120 && elapsed>4.5 && elapsed<5.5,JSON.stringify([frames.length,elapsed]));
  assert.deepEqual(await evaluate('window.errorsQA'),[]);
  return {frames:frames.length,elapsed};
}
