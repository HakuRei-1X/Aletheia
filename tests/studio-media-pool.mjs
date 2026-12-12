// Use a disposable copy of the video + main song + one track fixture.
// Send a desktop video drop event. Import, probe, editing and recovery use Studio.
import assert from 'node:assert/strict';

export async function checkMediaPool({evaluate,wait,click,undo,video}) {
  const count = "document.querySelectorAll('.pool .thumb').length";
  const title = "document.querySelector('.title').textContent.trim()";
  const input = (label, text, event) => evaluate(`(() => {
    const element = document.querySelector('[aria-label="${label}"]');
    element.value = ${JSON.stringify(text)};
    element.dispatchEvent(new Event('${event}', {bubbles:true}));
  })()`);
  await wait(count + '===3', 60);
  await click('Filter');
  await input('Media type','audio','change');
  await wait(count + '===2', 50);
  await input('Search media','  TRACK  ','input');
  await wait(count + '===1', 50);
  assert.match(await evaluate("document.querySelector('.pool .thumb .name').textContent"), /Test track/);
  await input('Search media','','input');
  await input('Media type','video','change');
  await click('Filter');
  await evaluate("document.querySelector('.pool .thumb').click()");
  await wait("!!document.querySelector('.inspector h2') && !!document.querySelector('.thumb[aria-pressed=true]')", 60);
  const path = await evaluate(`(() => {
    const dataTransfer = new DataTransfer();
    document.querySelector('.pool .thumb').dispatchEvent(new DragEvent('dragstart',{dataTransfer,bubbles:true}));
    document.querySelector('[aria-label="Timeline drop area"]').dispatchEvent(new DragEvent('drop',{dataTransfer,bubbles:true}));
    return JSON.parse(dataTransfer.getData('application/x-slenvy-paths'))[0];
  })()`);
  assert.equal(path,video);
  await wait(count + '===2', 80);
  await evaluate("document.querySelectorAll('.pool .thumb')[1].click()");
  await wait("document.querySelectorAll('.pool .thumb')[1].ariaPressed==='true'");
  await undo();
  await wait(count + '===1', 50);
  const choose = async (path, label) => {
    const drop = {event:'tauri://drag-drop', payload:{paths:[path],position:{x:150,y:250}}};
    await evaluate("window.__TAURI_INTERNALS__.invoke('plugin:event|emit'," + JSON.stringify(drop) + ")");
    await wait("!!document.querySelector('dialog[aria-label=\"Open video\"]')");
    await click(label);
  };
  await choose(video,'Cancel');
  await wait("!document.querySelector('dialog[open]')");
  await choose(video+'.missing.mp4','New project from video');
  await wait("!!document.querySelector('dialog [role=alert]')",80);
  assert.equal(await evaluate(title),'Audio QA');
  await click('Cancel');
  await choose(video,'Add to current');
  await wait(count + '===2',80);
  assert.equal(await evaluate(title),'Audio QA');
  await choose(video,'New project from video');
  await wait(title + "==='video' && " + count + '===1',80);
  const drafts = await evaluate("window.__TAURI_INTERNALS__.invoke('autosaves')");
  assert.ok(drafts.some(d=>d.name==='Audio QA' && !d.active));
  assert.ok(drafts.some(d=>d.name==='video' && d.active));
  return 'Media search, type filter, select, drag, duplicate selection, undo, cancel, failed probe, add, new project and autosaves';
}
