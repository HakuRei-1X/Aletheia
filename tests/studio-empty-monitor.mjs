// Disposable project: one five-second clip, no other items, already saved.
// This test writes ONLY the supplied disposable fixture.
import assert from 'node:assert/strict';
import {setTimeout as delay} from 'node:timers/promises';
import {readFile} from 'node:fs/promises';

export async function checkEmptyMonitor({evaluate, wait, fixture}) {
  assert.match(fixture, /[\\/]empty-monitor-test\.json$/);
  const key=(key,ctrlKey=false)=>evaluate("document.body.dispatchEvent(new KeyboardEvent('keydown',"+
    JSON.stringify({key,ctrlKey,bubbles:true,cancelable:true})+"))");
  const image="document.querySelector('.monitor img.live')";
  const ready=image+"?.naturalWidth>0 && "+image+"?.src.includes('/frame?id=')";
  const playing="!!document.querySelector('.monitor button[aria-label=Pause]')";
  const play="document.querySelector('.monitor button.play')";
  const count="document.querySelectorAll('.pool .thumb').length";
  const tc="document.querySelector('.monitor .tc').value";
  const blank="!"+image+" && "+count+"===0 && "+play+".disabled && !("+playing+") && "+
    tc+"==='00:00:00:00' && !document.querySelector('.monitor .error')";
  const start=async()=>{
    await wait(ready);
    await key(' ');
    await wait(playing+" && "+image+"?.src.includes('/stream?t=') && "+tc+"!=='00:00:00:00'");
  };
  const empty=async()=>{
    await wait(blank,60);
    await delay(600);
    assert.equal(await evaluate(blank),true);
    assert.equal(await evaluate("window.__TAURI_INTERNALS__.invoke('pause')"),null);
  };
  await start();
  await key('s',true);
  await wait("document.body.innerText.includes('Project saved')");
  assert.equal(JSON.parse(await readFile(fixture,'utf8')).clips.length,1);
  assert.equal(await evaluate(playing),true);
  await evaluate("document.querySelector('.pool .thumb').click()");
  await key('Delete');
  await empty();
  await key('s',true);
  await delay(500);
  assert.equal(JSON.parse(await readFile(fixture,'utf8')).clips.length,0);
  await key('z',true);
  await start();
  await key('y',true);
  await empty();
  await key('z',true);
  await start();
  await key('n',true);
  await empty();
  return 'Save while playing, delete last clip, save empty, undo, redo during playback and New';
}
