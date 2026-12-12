// Disposable project on Edit, default lane heights and scale. Use a 6s silent
// source (2s each of red, lime and blue), in/out 1..5, speed 2, one lyric
// and a separate audible track covering 1..4s. Pass WebView2 test helpers.
import assert from 'node:assert/strict';

export async function checkTimelineMedia({evaluate, wait, cdp}) {
  const canvas = 'document.querySelector(\'canvas[aria-label^="Timeline"]\')';
  const rect = await evaluate(canvas + '.getBoundingClientRect().toJSON()');
  const span = rect.width - 16, clip = span / 2;
  const mouse = (type, px, py, buttons) => cdp('Input.dispatchMouseEvent', {
    type, x:rect.left + px, y:rect.top + py, button:'left', buttons, clickCount:1, modifiers:1
  });
  const drag = async (from, to, y, immediate = false) => {
    await mouse('mouseMoved',from,y,0);
    await mouse('mousePressed',from,y,1);
    if (!immediate) await mouse('mouseMoved',to,y,1);
    await mouse('mouseReleased',to,y,0);
  };
  const key = (key,ctrlKey=false) => evaluate('document.body.dispatchEvent(new KeyboardEvent("keydown",' +
    JSON.stringify({key,ctrlKey,bubbles:true}) + '))');
  const expect = (kind,property,value) => wait(
    "window.__TAURI_INTERNALS__.invoke('inspect',{item:{kind:'" + kind +
    "',index:0}}).then(item=>Math.abs(item.properties.find(p=>p.key==='" + property + "').value - " + value + ") < 0.01)");
  const samples = '(' + function sample() {
    const canvas = document.querySelector('canvas[aria-label^="Timeline"]');
    const ctx = canvas.getContext('2d');
    const dpr = canvas.width / canvas.clientWidth;
    return [0.1,0.5,0.9].map(t => [...ctx.getImageData(
      Math.round(t*(canvas.clientWidth-16)*0.5*dpr), Math.round(55*dpr), 1,1).data].slice(0,3));
  }.toString() + ')()';
  await wait(samples + '.every((rgb,index) => rgb[index] > Math.max(...rgb.filter((_,i) => i!==index)))', 320);
  const pixels = await evaluate(samples);
  await drag(15,15+(clip-30)/4,32);
  await expect('clip','fade_in',0.5);
  await expect('clip','source_start',1);
  await drag(clip-15,clip-15-(clip-30)/2,32);
  await expect('clip','fade_out',1);
  await key('z',true);
  await expect('clip','fade_out',0);
  await expect('clip','fade_in',0.5);
  await key('y',true);
  await expect('clip','fade_out',1);
  await drag(span-15,span-15-(span*0.75-30)/3,116);
  await expect('audio','fade_out',1);
  await key('z',true);
  await expect('audio','fade_out',0);
  // A fast release may precede the preview callback, even with no intermediate move.
  await drag(3,3+span/16,47,true);
  await expect('clip','source_start',1.5);
  await key('z',true);
  await expect('clip','source_start',1);
  const toggle = i => evaluate("document.querySelectorAll('.ruler-tools button')[" + i + "].click()");
  await toggle(0);
  await wait("!!document.querySelector('.overview-position')");
  await drag(span/10,span/4,12);
  const cursor = "new DOMMatrix(document.querySelector('.playhead').style.transform).m41";
  await wait("Math.abs(" + cursor + " - " + span/4 + ") < 2");
  await key('Home');
  await wait(cursor + ' === 0');
  await toggle(1);
  await key('+');
  await key('+');
  await drag(span/4,span*0.9,12);
  await wait(cursor + ' < -10');
  await toggle(1);
  await wait(cursor + ' === 0');
  await toggle(0);
  await key('0');
  assert.equal(await evaluate("document.querySelector('.overview-position') === null"),true);
  return {pixels, checks: 'clip and audio fades, undo/redo, quick trim, overview seek, pan and follow'};
}
