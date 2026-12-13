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
  assert.equal(await evaluate("document.querySelectorAll('.celine .shim').length"),0);
  // The lamp belongs behind the glass in both motion modes.
  const lamp = "document.querySelector('aside.celine canvas.lava')";
  const snapshot = () => evaluate(lamp + '.toDataURL()');
  const glass = "getComputedStyle(document.querySelector('aside.celine .frost')).backdropFilter";
  assert.match(await evaluate(glass),/url\(|blur\(/);
  assert.ok(await evaluate(lamp+".width > 8 && "+lamp+".width <= 192"));
  const before = await snapshot();
  await pause(300);
  assert.notEqual(await snapshot(),before,'Lamp should move behind the glass');
  await cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value:'reduce'}]});
  await pause(120);
  const still = await snapshot();
  await pause(210);
  assert.equal(await snapshot(),still,'Reduced motion should freeze the lamp');
  await cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value:'no-preference'}]});
  await pause(300);
  assert.notEqual(await snapshot(),still,'Lamp should resume without reopening the panel');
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

  // A scrollbar check misses controls that are in bounds but stacked over
  // each other. Check the actual click targets after UI zoom, too.
  const problems=[];
  for (const [width,height,zoom] of [[960,640,1],[1100,680,1.25],[1100,680,1.5],[1440,900,1]]) {
    await cdp('Emulation.setDeviceMetricsOverride',{width,height,deviceScaleFactor:1,mobile:false});
    await evaluate("document.documentElement.style.zoom="+zoom);
    await pause(180);
    const issues=await evaluate(`(()=>{
      const keys=['.preview-mute','.preview-settings','[aria-label="Back one second"]','.play','[aria-label="Forward one second"]'];
      const controls=keys.map(s=>document.querySelector('.transport '+s));
      const issues=[];
      const box=document.querySelector('.transport').getBoundingClientRect();
      for (const [i,node] of controls.entries()) {
        const r=node.getBoundingClientRect();
        if (!r.width || r.left < box.left-1 || r.right > box.right+1 ||
            !node.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2))) issues.push(keys[i]+' obstructed');
        if(i && controls[i-1].getBoundingClientRect().right>r.left+0.5) issues.push(keys[i]+' overlaps '+keys[i-1]);
      }
      for (const s of ['.top','.monitor .bar','.transport','.pages','.celine header','.ask']) {
        const el=document.querySelector(s);
        if(el.scrollWidth>el.clientWidth+1) issues.push(s+' overflow');
      }
      return issues;
    })()`);
    if(issues.length) problems.push({width,zoom,issues});
    if(zoom===1.5) await shot('scaled');
  }
  assert.deepEqual(problems,[]);
  assert.doesNotMatch(await evaluate("document.querySelector('.poolbar')?.innerText || ''"),/^1 items\b/);

  for (const system of [false,true]) {
    await evaluate("document.documentElement.classList.toggle('reduce-motion',"+!system+")");
    await cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value:system?'reduce':'no-preference'}]});
    await page(system?'Look':'Deliver');
    await pause(45);
    assert.deepEqual(await evaluate("document.getAnimations().filter(a=>a.playState==='running').map(a=>a.animationName??a.transitionProperty)"),[]);
  }
  console.log('Glass, lamp movement and pause, scaled transport hit targets, keyboard suggestions, draft preview, three desktop widths and both reduced motion modes passed.');
}
