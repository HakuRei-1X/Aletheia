// WebView2 against a disposable, saved timeline containing one silent clip.
// Check the real editor response after every shortcut, including redraws
// that finish after a later edit has already replaced the project.
import assert from 'node:assert/strict';
import {setTimeout as delay} from 'node:timers/promises';

export async function checkHistoryStress({evaluate,wait}) {
  const image = "document.querySelector('.monitor img.live')";
  const ready = image+"?.naturalWidth>0 && "+image+"?.src.includes('/frame?id=')";
  await wait(ready);
  assert.equal(await evaluate("document.querySelectorAll('.pool .thumb').length"),1);
  const result = await evaluate(`(async()=>{
    const key=(key,ctrlKey=true)=>document.body.dispatchEvent(new KeyboardEvent('keydown',
        {key,ctrlKey,bubbles:true,cancelable:true}));
    const sleep=ms=>new Promise(r=>setTimeout(r,ms));
    async function check(n,step) {
      for(let i=0;i<400;i++) {
        const play=document.querySelector('.monitor button.play');
        if(document.querySelectorAll('.pool .thumb').length===n && play?.disabled===!n &&
          play.ariaLabel==='Play' && document.querySelector('.monitor .tc').value==='00:00:00:00' &&
          !document.querySelector('.monitor .error') &&
          (n || !document.querySelector('.monitor img.live,.monitor video')) &&
          !document.querySelector('header button[aria-label='+(n?'Redo':'Undo')+']').disabled) return;
        await sleep(5);
      }
      throw Error('History failed at '+step);
    }
    document.querySelector('.pool .thumb').click();
    key('Delete',false);
    await check(0,'delete');
    const start=performance.now();
    for(let i=0;i<75;i++){
      key('z'); await check(1,'undo '+i);
      key('y'); await check(0,'redo '+i);
    }
    return performance.now()-start;
  })()`);
  await delay(1000);
  assert.equal(await evaluate("!!document.querySelector('.monitor img.live,.monitor video,.monitor .error')"),false);
  await evaluate("document.body.dispatchEvent(new KeyboardEvent('keydown',{key:'z',ctrlKey:true,bubbles:true}))");
  await wait(ready);
  return {pairs:75,ms:Math.round(result)};
}
