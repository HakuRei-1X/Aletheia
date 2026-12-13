// Native WebView2 on the desktop video fixture. Compare actual compositor
// pixels with refraction disabled, keeping blur, tint and content identical.
import assert from 'node:assert/strict';
import {setTimeout as pause} from 'node:timers/promises';

export async function checkGlass({cdp,evaluate,wait,shot}) {
  const el = selector=>'document.querySelector('+JSON.stringify(selector)+')';
  const click = selector=>evaluate(el(selector)+'.click()');
  const key = async (key,n) => {
    for(const type of ['keyDown','keyUp']) await cdp('Input.dispatchKeyEvent',{type,key,code:key,windowsVirtualKeyCode:n});
  };
  const system = value=>cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value}]});
  const lens = async selector=>{
    await wait(el(selector)+'?.classList.contains("liquid-on")');
    await pause(260);
    assert.equal(await evaluate(`(()=>{
      const node=${el(selector)}, r=node.getBoundingClientRect();
      return node.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2));
    })()`),true,'Unreachable surface '+selector);
    assert.ok(await evaluate('getComputedStyle('+el(selector)+').backdropFilter.includes("liquid-")'),selector);
  };
  await cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  await wait("document.querySelector('.monitor img.live')?.naturalWidth>0",180);
  await lens('aside.celine .frost');
  await system('reduce');
  await pause(300);
  const box=await evaluate(el('aside.celine .frost')+'.getBoundingClientRect().toJSON()');
  const clip={x:Math.round(box.x),y:Math.round(box.y),width:Math.round(box.width),height:Math.round(box.height),scale:1};
  const sample=async ()=>(await cdp('Page.captureScreenshot',{clip,format:'png'})).data;
  const original=await sample();
  const filter="document.getElementById(getComputedStyle("+el('aside.celine .frost')+").backdropFilter.match(/liquid-\\d+/)[0])";
  const shift=filter+".querySelector('feDisplacementMap')";
  const scale=await evaluate(shift+".getAttribute('scale')");
  await evaluate(shift+".setAttribute('scale','0')");
  await pause(250);
  const flat=await sample();
  await evaluate(shift+".setAttribute('scale',"+JSON.stringify(scale)+")");
  await pause(250);
  const restored=await sample();
  const diff=await evaluate(`(async()=>{
    const [a,b,c]=await Promise.all(${JSON.stringify([original,flat,restored])}.map(async data=>{
      const img=new Image();
      img.src='data:image/png;base64,'+data;
      await img.decode();
      const canvas=document.createElement('canvas');
      const w=canvas.width=img.width,h=canvas.height=img.height;
      const g=canvas.getContext('2d');
      g.drawImage(img,0,0);
      return g.getImageData(0,0,w,h);
    }));
    let rim=0,center=0,noise=0;
    for(let i=0;i<a.data.length;i+=4){
      const x=i/4%a.width,y=Math.floor(i/4/a.width);
      const edge=Math.min(x,y,a.width-1-x,a.height-1-y);
      const delta=z=>Math.max(...[0,1,2].map(k=>Math.abs(a.data[i+k]-z.data[i+k])));
      if(delta(c)>3)noise++;
      if(delta(b)>3) { if(edge<26) rim++; else if(edge>36) center++; }
    }
    return {rim,center,noise};
  })()`);
  console.log('Displacement A/B/A',diff);
  assert.ok(diff.rim>100 && diff.rim>diff.noise && diff.center<diff.rim*.1, JSON.stringify(diff));
  await system('no-preference');
  await shot('editor');
  await click('.filemenu > button');
  await lens('.filemenu .menu');
  await shot('file');
  await key('Escape',27);
  await click('.toolsmenu > button');
  await lens('.toolsmenu .menu');
  await shot('tools');
  const target=await evaluate(`(()=>{
    const button=[...document.querySelectorAll('.toolsmenu button')].find(b=>b.textContent.includes('app preferences'));
    button.scrollIntoView({block:'nearest'});
    const r=button.getBoundingClientRect();
    return {x:r.x+r.width/2, y:r.y+r.height/2};
  })()`);
  for (const type of ['mousePressed','mouseReleased']) await cdp('Input.dispatchMouseEvent',{type,...target,button:'left',clickCount:1});
  await lens('.sheet');
  await wait("!!document.querySelector('.sheet .track-choice')");
  await shot('preferences');
  await click('.scrim');
  await click('[popovertarget="media-filter"]');
  await lens('#media-filter');
  await evaluate(el('#media-filter')+'.hidePopover()');
  await evaluate(el('.area canvas')+".dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true,clientX:window.innerWidth-32,clientY:window.innerHeight-94}))");
  await lens('.ctx');
  assert.ok(await evaluate("parseFloat(getComputedStyle(document.querySelector('.ctx')).transformOrigin)>80"));
  await shot('timeline');
  await key('Escape',27);
  await click('.preview-settings');
  await lens('#preview-settings');
  await shot('preview');
  await evaluate(el('#preview-settings')+'.hidePopover()');
  await click('button[title^="Search actions"]');
  await lens('.palette');
  await key('ArrowDown',40);
  await key('ArrowDown',40);
  await pause(180);
  assert.equal(await evaluate(el('.palette li[aria-selected=true]')+'.parentElement.style.getPropertyValue("--row")'),'2');
  await shot('search');
  await key('Escape',27);
  await evaluate(el('.pages .seg button')+".dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true}))");
  await lens('.options');
  await shot('placement');
  await key('Escape',27);
  await evaluate("[...document.querySelectorAll('.pages .seg button')].find(b=>b.textContent.trim()==='Deliver').click()");
  await wait("!!document.querySelector('.deliver .seg.track-choice')");
  for (const sel of ['.deliver .seg button:last-child','.deliver .seg button:first-child']) {
    await click(sel);
    await pause(250);
    assert.ok(await evaluate(`(()=>{
      const button=${el(sel)}, group=button.parentElement, style=getComputedStyle(group,'::before');
      const m=new DOMMatrix(style.transform);
      return getComputedStyle(button).backgroundColor==='rgba(0, 0, 0, 0)' && button.ariaPressed==='true' && Math.abs(m.m41-button.offsetLeft)<1 &&
        Math.abs(m.m42-button.offsetTop)<1 && Math.abs(parseFloat(style.width)-button.offsetWidth)<1;
    })()`),sel);
  }
  await shot('deliver');
  await cdp('Emulation.setDeviceMetricsOverride',{width:1100,height:680,deviceScaleFactor:1,mobile:false});
  await evaluate("document.documentElement.style.zoom='1.5'");
  await pause(260);
  await click('.toolsmenu > button');
  await lens('.toolsmenu .menu');
  await shot('tools-scaled');
  const rect=await evaluate(el('.toolsmenu .menu')+'.getBoundingClientRect().toJSON()');
  assert.ok(rect.top>=0 && rect.right<=1100,JSON.stringify(rect));
  await key('Escape',27);
  await system('reduce');
  await click('.filemenu > button');
  await pause(40);
  assert.equal(await evaluate(el('.filemenu .menu')+".getAnimations().filter(a=>a.playState==='running').length"),0);
  await key('Escape',27);
  await pause(150);
  // The hidden preview settings popover stays mounted, just like its
  // trigger. Every definition must belong to exactly one live surface.
  const definitions=()=>evaluate(`[...document.querySelectorAll('#liquid-defs filter')].map(f=>[
    f.id,[...document.querySelectorAll('.liquid-on')].filter(node=>node.style.backdropFilter.match(/liquid-\\d+/)?.[0]===f.id).map(n=>n.id||n.classList[0])
  ])`);
  const baseline=await definitions();
  console.log('Mounted glass',baseline);
  assert.ok(baseline.every(([,owners])=>owners.length===1));
  assert.deepEqual(baseline.flatMap(([,owners])=>owners).sort(),['conversation','preview-settings']);
  for(let i=0;i<5;i++){
    await click('.filemenu > button');
    await wait("!!document.querySelector('.filemenu .menu.liquid-on')");
    await key('Escape',27);
    await wait("!document.querySelector('.filemenu .menu')");
  }
  assert.deepEqual(await definitions(),baseline);
  console.log('Menus, search, preferences, media filter, preview, placement, Deliver, reduced motion and cleanup passed.');
}
