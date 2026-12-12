// Windows QA using a five-second clip, its mixed audio and real native file dialogs.
import assert from 'node:assert/strict';

export async function checkTransportKeys({evaluate, wait, submitOpen, fixture, video}) {
  const key = (key,ctrlKey=false,shiftKey=false) => evaluate(
    "document.body.dispatchEvent(new KeyboardEvent('keydown'," +
      JSON.stringify({key,ctrlKey,shiftKey,bubbles:true,cancelable:true}) + "))");
  const tc = "document.querySelector('.monitor .tc').value";
  const playing = "!!document.querySelector('button[aria-label=Pause]')";
  // Simulate typing into a search field. Editor keybindings must leave it alone.
  assert.equal(await evaluate(`(() => {
    document.querySelector('[aria-label="Filter media"]').click();
    const input = document.querySelector('[aria-label="Search media"]');
    input.focus();
    const keys = [' ', 'j','k','l','a','b','n','i','s','Backspace','Delete','Home','End','ArrowLeft','ArrowRight','?','+','-','0'];
    const passed = keys.every(key => input.dispatchEvent(new KeyboardEvent('keydown', {key,bubbles:true,cancelable:true})));
    document.querySelector('#media-filter').hidePopover();
    return passed;
  })()`), true);
  await wait(tc + "==='00:00:00:00' && !document.querySelector('aside.inspector') && !document.querySelector('button[aria-label=Pause]')", 50);
  await key('ArrowRight', false, true);
  await key('ArrowRight', false, true);
  await wait(tc + "==='00:00:02:00'",50);
  await key('j');
  await wait(tc + "==='00:00:01:00'",50);
  await key('l');
  await wait(playing + " && " + tc + "!=='00:00:01:00'",50);
  await key('k');
  await wait('!' + playing,50);
  await key(' ');
  await wait(playing,50);
  await key(' ');
  await wait('!' + playing,50);
  await key('i');
  await wait("!!document.querySelector('aside.inspector')",50);
  await key('i');
  await wait("!document.querySelector('aside.inspector')",50);
  await key(',',true);
  await wait("!!document.querySelector('[aria-label=Preferences][role=dialog]')",50);
  await evaluate("document.querySelector('[aria-label=Preferences][role=dialog]').dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))");
  await wait("!document.querySelector('[aria-label=Preferences][role=dialog]')",50);
  const x = "new DOMMatrix(document.querySelector('.playhead').style.transform).m41";
  const fitted = await evaluate(x);
  assert.ok(fitted > 1);
  await evaluate("document.querySelector('canvas[aria-label^=Timeline]').dispatchEvent(new WheelEvent('wheel',{clientX:document.querySelector('canvas[aria-label^=Timeline]').getBoundingClientRect().left+5,ctrlKey:true,deltaY:-200,bubbles:true,cancelable:true}))");
  await wait(x + ' > ' + fitted,50);
  await key('0');
  await wait('Math.abs(' + x + '-' + fitted + ') < 1',50);
  const clips = "document.querySelectorAll('.pool .thumb[draggable=true]').length";
  await key('n',true);
  await wait("document.querySelector('.title').textContent.trim()==='New project'",50);
  await key('o',true);
  await submitOpen(fixture);
  await wait(clips + '===3',50);
  await key('i',true);
  await submitOpen(video);
  await wait(clips + '===4',50);
  for (const remove of ['Backspace','Delete']) {
    await evaluate("document.querySelector('.pool .thumb').click()");
    await key(remove);
    await wait(clips + '===3',50);
    await key('z',true);
    await wait(clips + '===4',50);
  }
  return 'J/K/L and Space, Inspector, Preferences and Escape, Ctrl+wheel, fit, New, Open, Import, Backspace, Delete and undo';
}
