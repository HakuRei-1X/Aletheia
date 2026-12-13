// Desktop UI only. Expects a 16:9 project with a real landscape thumbnail.
import {setTimeout as pause} from 'node:timers/promises';
import assert from 'node:assert/strict';

export async function checkFraming({evaluate,wait,shot,cdp}) {
  const q = selector=>"document.querySelector("+JSON.stringify(selector)+")";
  const page = async name=>{
    await evaluate("[...document.querySelectorAll('.pages .seg > button')].find(b=>b.textContent.trim()==="+JSON.stringify(name)+").click()");
    await wait(q('.'+name.toLowerCase()+' .framing .foreground')+"?.classList.contains('ready')",150);
  };
  const click = selector=>evaluate(q(selector)+'.click()');
  const set = async (selector,value,event='change')=>{
    await evaluate(`(()=>{ const node=${q(selector)}; node.value=${JSON.stringify(value)}; node.dispatchEvent(new Event('${event}',{bubbles:true})); })()`);
    await pause(240);
  };
  const reveal = async selector=>{
    await evaluate(q(selector)+".scrollIntoView({block:'start'})");
    await pause(230);
  };
  const bounds = async ()=>{
    const issues=await evaluate(`[...document.querySelectorAll('.format button,.format,.framing,.framing .controls,.framing .seg,.framing .layout')].filter(el=>el.scrollWidth>el.clientWidth+1).map(el=>el.innerText)`);
    assert.deepEqual(issues,[]);
  };
  const geometry = ()=>evaluate(`(()=>{
    const box=document.querySelector('.framing .canvas').getBoundingClientRect();
    const img=document.querySelector('.framing img.foreground');
    const front=img.getBoundingClientRect();
    const back=document.querySelector('.framing .backdrop');
    return {canvas:box.width/box.height,foreground:front.width/front.height,
      gapX:box.width-front.width,gapY:box.height-front.height,
      centered:Math.abs(front.left+front.right-box.left-box.right)<1 && Math.abs(front.top+front.bottom-box.top-box.bottom)<1,
      blurred:!!back && back.src===img.src && getComputedStyle(back).filter.startsWith('blur(') && getComputedStyle(img).filter==='none'};
  })()`);
  await wait("document.querySelector('.monitor img.live')?.naturalWidth>0",200);
  await page('Deliver');
  const labels = await evaluate("[...document.querySelectorAll('.format button')].map(b=>b.ariaLabel)");
  assert.deepEqual(labels,['720p · 16:9','1080p · 16:9','1440p · 16:9','Portrait 9:16','Square 1:1','Portrait 4:5']);
  assert.equal(await evaluate("document.querySelectorAll('.deliver .targets span').length"),5);
  await bounds();
  await click('.format button:nth-child(4)');
  await wait("document.querySelector('.ratio-label span')?.textContent.startsWith('9:16')");
  await reveal('.ratio-label');
  await shot('fit');
  await click('.framing [aria-label="Blurred background"]');
  await set('.framing input','62','input');
  await reveal('.ratio-label');
  const portrait=await geometry();
  assert.ok(portrait.blurred && portrait.centered && portrait.gapY>50 && Math.abs(portrait.foreground-16/9)<.03,JSON.stringify(portrait));
  await shot('portrait');
  await page('Look');
  assert.equal(await evaluate(q('.framing input')+'.value'),'62');
  await set('.framing select','1:1');
  const square=await geometry();
  assert.ok(square.centered && square.blurred && Math.abs(square.foreground-1)<.02 && Math.abs(square.canvas-9/16)<.02);
  await shot('look');
  await set('.framing select','fill');
  assert.ok(!(await geometry()).blurred);
  assert.ok(await evaluate(q('.framing p')+".textContent.includes('No background')"));
  await set('.framing select','4:5');
  await page('Deliver');
  assert.equal(await evaluate(q('.framing select')+'.value'),'4:5');
  await click('.format button:nth-child(2)');
  await wait("document.querySelector('.ratio-label span')?.textContent.startsWith('16:9')");
  await reveal('.ratio-label');
  const wide=await geometry();
  assert.ok(wide.centered && wide.gapX>40 && wide.blurred && Math.abs(wide.foreground-.8)<.02,JSON.stringify(wide));
  await shot('landscape');
  for(const zoom of [1.25,1.5,1]){
    await cdp('Emulation.setDeviceMetricsOverride',{width:1100,height:680,deviceScaleFactor:1,mobile:false});
    await evaluate("document.documentElement.style.zoom="+zoom);
    await reveal('.framing');
    await bounds();
    if(zoom===1.5) await shot('compact');
  }
  await click('.framing header button');
  assert.equal(await evaluate(q('.framing select')+'.value'),'fit');
  assert.ok(!(await geometry()).blurred);
  console.log('Six ratio labels, portrait and landscape fill, shared Look crop, blur strength, same-ratio behavior, reset, scales 100-150% passed.');
}
