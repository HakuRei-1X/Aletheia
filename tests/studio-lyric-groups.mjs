// Run on a disposable five-second video project, with default lane heights and
// three half-second cues named First cue, Second cue, Third cue at 0.5, 1.5, 3s.
// Isolate LOCALAPPDATA for the staged lane-height preference check.
import assert from 'node:assert/strict';
import { setTimeout as delay } from 'node:timers/promises';

export async function checkLyricGroups({ evaluate, wait, cdp }) {
  const key = (key, ctrlKey = false) => evaluate('document.body.dispatchEvent(new KeyboardEvent("keydown",' +
    JSON.stringify({key,bubbles:true,ctrlKey}) + '))');
  const click = async (name, scope = 'document') => {
    const node = '[...' + scope + '.querySelectorAll("button")].find(b=>b.textContent.trim()===' + JSON.stringify(name) + ')';
    await wait('!!(' + node + ') && !(' + node + ').disabled',50);
    await evaluate(node + '.click()');
  };
  const prop = (index, name) => "window.__TAURI_INTERNALS__.invoke('inspect',{item:{kind:'lyric',index:" + index +
    "}}).then(line=>line?.properties.find(p=>p.key==='" + name + "')?.value)";
  const expect = (index, start) => wait(prop(index,'start') + '.then(x=>Math.abs(x-' + start + ')<0.01)',60);
  const rect = await evaluate("document.querySelector('canvas[aria-label^=Timeline]').getBoundingClientRect().toJSON()");
  const pointer = (type, at, y, buttons) => cdp('Input.dispatchMouseEvent', {
    type, x:rect.left + (rect.width-16) * at/5, y:rect.top+y,
    buttons, button:'left', clickCount:1, modifiers:1
  });
  const drag = async (from, to, y = 88) => {
    await pointer('mouseMoved',from,y,0);
    await pointer('mousePressed',from,y,1);
    await pointer('mouseMoved',to,y+4,1);
    await pointer('mouseReleased',to,y+4,0);
  };
  const count = n => wait('document.querySelectorAll(".lyrics .lines li.on").length === ' + n,60);
  const menu = 'document.querySelector(".toolsmenu")';
  const dialog = 'document.querySelector("dialog[aria-label=Tracks]")';
  const openTracks = async () => {
    await click('Tools',menu);
    await click('Track settings…',menu);
    await wait(dialog + '?.open',50);
  };
  const input = async (selector, number) => evaluate('(() => { const el=document.querySelector(' + JSON.stringify(selector) +
    '); el.value=' + number + '; el.dispatchEvent(new Event("input",{ bubbles:true })); })()');
  const closeTracks = async name => { await click(name, dialog); await wait('!' + dialog,50); };
  const checkbox = name => dialog + '.querySelector(\'input[aria-label="' + name + '"]\')';
  const heights = 'window.__TAURI_INTERNALS__.invoke("preferences").then(v=>[v.prefs.video_lane_height,v.prefs.audio_lane_height])';

  await drag(0.2,2.3);
  await count(2);
  await drag(0.75,2.75);
  await expect(0,2.5);
  await expect(1,3);
  await expect(2,3.5);
  await count(2);
  assert.equal(await evaluate(prop(1,'text')), 'Third cue');
  assert.equal(await evaluate('document.querySelector(".lyrics .lines li:nth-child(2)").classList.contains("on")'),false);
  await key('Delete');
  await count(0);
  await wait(prop(0,'text') + ".then(t=>t==='Third cue')",50);
  await key('z',true);
  await expect(2,3.5);
  await key('z',true);
  await expect(0,0.5);
  await drag(0.2,2.3);
  await count(2);
  await evaluate('document.querySelector(".lyrics details:last-of-type").open=true');
  await input('.lyrics details:last-of-type input[min="0.01"]', 150);
  await click('Stretch selected');
  await expect(0,0.5);
  await expect(1,2);
  await expect(2,3);
  await key('Home');
  await click('Align start to playhead');
  await expect(0,0);
  await expect(1,1.5);
  await key('z',true);
  await expect(0,0.5);
  await key('z',true);
  await expect(1,1.5);
  await click('Edit','document.querySelector("nav.pages")');
  await wait("!document.querySelector('.lyrics .lines')");
  await key('a',true);
  await count(3);
  await key('Escape');
  await count(0);

  await openTracks();
  await evaluate(checkbox('Mute Video') + '.click()');
  await input('dialog input[aria-label="Video track height"]',220);
  await closeTracks('Cancel');
  assert.deepEqual(await evaluate(heights),[176,48]);
  await openTracks();
  assert.equal(await evaluate(checkbox('Mute Video') + '.checked'),false);
  await evaluate(checkbox('Mute Video') + '.click()');
  await evaluate(dialog + '.querySelector(".lock input").click()');
  await input('dialog input[aria-label="Video track height"]',220);
  await input('dialog input[aria-label="Audio track height"]',64);
  await closeTracks('Apply');
  assert.deepEqual(await evaluate(heights),[220,64]);
  await wait('document.querySelector(".heads .head").clientHeight >= 59');
  await key('a',true);
  await count(3);
  await key('Delete');
  await delay(120);
  await expect(2,3);
  await key('z',true);
  await count(0);
  await openTracks();
  assert.equal(await evaluate(checkbox('Mute Video') + '.checked'),false);
  assert.equal(await evaluate(dialog + '.querySelector(".lock input").checked'),false);
  await closeTracks('Cancel');
  await key('y',true);
  await delay(150);
  await openTracks();
  assert.equal(await evaluate(checkbox('Mute Video') + '.checked'),true);
  assert.equal(await evaluate(dialog + '.querySelector(".lock input").checked'),true);
  await closeTracks('Cancel');
  // Lane heights persist outside the project. Leave the disposable profile
  // at the documented defaults for the next run of this test.
  await openTracks();
  await input('dialog input[aria-label="Video track height"]',176);
  await input('dialog input[aria-label="Audio track height"]',48);
  await closeTracks('Apply');
  assert.deepEqual(await evaluate(heights),[176,48]);
  return 'Marquee, crossing cues, selection, stretch, alignment, batch delete, locks, staging, heights and undo/redo passed.';
}
