// Smoke test for the desktop editor and the shared Céline panel.
// Expects a project with video open in the default Edit layout.
import assert from 'node:assert/strict';
import {setTimeout as pause} from 'node:timers/promises';

export async function checkEditorMotion({evaluate,cdp,wait,shot}) {
  const animating = "document.querySelector('aside.celine').getAnimations({subtree:true}).filter(a=>a.playState==='running').map(a=>a.animationName)";
  const quiet = "document.querySelector('.celine .hint') && document.querySelector('.monitor img.live')?.naturalWidth>0";
  await wait(quiet,150);
  await cdp('Input.dispatchMouseEvent',{type:'mouseMoved',x:1,y:1});
  await pause(650);
  assert.deepEqual(await evaluate(animating),[]);
  assert.equal(await evaluate("document.querySelectorAll('.celine canvas, .celine .shim').length"),0);
  assert.equal(await evaluate("document.querySelector('.chips').getClientRects().length"),0);
  await shot('editor');

  // Suggestions remain opt-in, including keyboard navigation and dismissal.
  await cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  await evaluate("document.querySelector('.ideas').focus()");
  assert.equal(await evaluate("document.activeElement.matches('.ideas')"),true);
  const press = async (key,code,n) => {
    for (const type of ['keyDown','keyUp']) await cdp('Input.dispatchKeyEvent',{type,key,code,windowsVirtualKeyCode:n,text: key==='Enter' && type==='keyDown' ? '\r' : undefined});
  };
  await press('Enter','Enter',13);
  await wait("document.querySelector('.ideas').getAttribute('aria-expanded')==='true'");
  await shot('suggestions');
  await press('Escape','Escape',27);
  await wait("document.querySelector('.chips').hidden && document.activeElement.matches('.ideas')");
  await press('Tab','Tab',9);
  assert.equal(await evaluate("document.activeElement.id"),'ask');
  await evaluate(`(() => {
    const field=document.querySelector('#ask');
    field.value='Set output to 1440p at 120 fps';
    field.dispatchEvent(new Event('input',{bubbles:true}));
  })()`);
  await wait("!!document.querySelector('.ask button[type=submit]:enabled')");
  await press('Enter','Enter',13);
  await wait("document.querySelector('#ask').value===''" );
  await wait("!!document.querySelector('.draft .keep:enabled')");
  await shot('draft');
  await evaluate("document.querySelector('.draft .acts button').click()");
  await wait("!!document.querySelector('.draft.on .keep:enabled')");
  await evaluate("document.querySelector('.draft.on .acts button').click()");
  await wait("!!document.querySelector('.draft:not(.on) .keep:enabled')");

  const page=name=>evaluate(`[...document.querySelectorAll('.pages .seg button')].find(b=>b.textContent.trim()===${JSON.stringify(name)}).click()`);
  await page('Audio');
  await shot('audio');
  await page('Edit');
  for (const [width,height] of [[1080,720],[960,640],[1440,900]]) {
    await cdp('Emulation.setDeviceMetricsOverride',{width,height,deviceScaleFactor:1,mobile:false});
    await pause(220);
    const overflow=await evaluate(`['.top','.tools','.celine header','.pages','.ask','.upper'].filter(selector=>{
      const node=document.querySelector(selector);
      return !node || node.scrollWidth>node.clientWidth+1;
    })`);
    assert.deepEqual(overflow,[], 'Overflow at '+width+': '+overflow.join(', '));
    if(width===960) await shot('compact');
  }

  for (const system of [false,true]) {
    await evaluate("document.documentElement.classList.toggle('reduce-motion',"+!system+")");
    await cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value:system?'reduce':'no-preference'}]});
    await page(system?'Look':'Deliver');
    await pause(45);
    assert.deepEqual(await evaluate("document.getAnimations().filter(a=>a.playState==='running').map(a=>a.animationName??a.transitionProperty)"),[]);
  }
  console.log('Idle, keyboard suggestions, draft preview, three desktop widths and both reduced motion modes passed.');
}
