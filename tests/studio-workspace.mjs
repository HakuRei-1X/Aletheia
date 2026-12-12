import assert from 'node:assert/strict';
import {setTimeout as pause} from 'node:timers/promises';

export async function checkWorkspace({evaluate,cdp,wait,shot}) {
  const q = s => 'document.querySelector('+JSON.stringify(s)+')';
  const tabs = '[...document.querySelectorAll(".pages .seg > button")]';
  const tab = name => tabs+'.find(b=>b.textContent.trim()==='+JSON.stringify(name)+')';
  const box = selector => evaluate('('+selector+').getBoundingClientRect().toJSON()');
  const click = async selector => evaluate(selector+'.click()');
  const pointer = (type,x,y,buttons=1,button='left') => cdp('Input.dispatchMouseEvent',{type,x,y,buttons,button,clickCount:1});
  const center = b => [b.x+b.width/2,b.y+b.height/2];
  async function drag(name,where,water=false) {
    const [x,y] = center(await box(tab(name)));
    const a = await box(q('.upper'));
    const [endX,endY] = where==='left'||where==='right'||where==='cancel' ?
      [a.x+a.width*({left:.14,right:.86,cancel:.5}[where]),a.y+a.height*.52] : center(await box(tab(where)));
    await pointer('mouseMoved',x,y,0,'none');
    await pointer('mousePressed',x,y);
    if(water) {
      await pointer('mouseMoved',x,y-46);
      await wait('!!document.querySelector(".bridge path")',30);
      await pause(120);
      await shot('pull');
      assert.equal(await evaluate(q('.drag-layer')+'.innerText.trim()'),name);
      await pointer('mouseMoved',x,y-74);
      await wait('!!document.querySelector(".return circle")',30);
      await pause(350);
      assert.equal(await evaluate("document.querySelector('.return').getAnimations({subtree:true}).some(a=>a.playState==='running')"),false);
    }
    await pointer('mouseMoved',endX,endY);
    await wait('!!document.querySelector(".drag-layer")',30);
    if(where==='left'||where==='right'){
      assert.equal(await evaluate(q('.target.hot')+'?.dataset.side'),where);
      if(water) {
        const target = await box(q('.target.hot'));
        const panel = await box(q('aside.celine'));
        for (const key of ['left','top','right','bottom']) assert.ok(Math.abs(target[key]-panel[key]) < 1);
        await pause(200);
        await shot('dock');
      }
    }
    await pointer('mouseReleased',endX,endY,0);
    await wait('!document.querySelector(".drag-layer")',30);
    await pause(300);
  }
  const verify = async (name,where) => {
    const selector='.dock[data-page="'+name+'"] > section';
    await wait('!!'+q(selector),25);
    const panel = await box(q(selector));
    const viewer = await box(q('.monitor'));
    assert.ok(where==='left' ? panel.right<=viewer.left : panel.left>=viewer.right,JSON.stringify({name,where,panel,viewer}));
    assert.ok(panel.width>100 && viewer.width>100);
    assert.equal(await evaluate(q('nav.pages button[aria-current]')+'.textContent.trim()'),name);
    assert.equal(await evaluate('document.querySelectorAll('+JSON.stringify(selector)+').length'),1);
  };
  await wait('!!'+q('.ideas:enabled'));
  assert.equal(await evaluate(q('.chips')+'.getClientRects().length'),0);
  await click(q('.ideas'));
  await wait(q('.chips')+'.getClientRects().length>0');
  await cdp('Input.dispatchKeyEvent',{type:'keyDown',key:'Escape',code:'Escape',windowsVirtualKeyCode:27});
  await wait(q('.chips')+'.hidden',20);
  await evaluate(`(()=>{const input=document.querySelector('#ask');input.value='Keep this note';input.dispatchEvent(new Event('input',{bubbles:true}));})()`);
  await wait('document.querySelector(".monitor img.live")?.naturalWidth>0',120);
  await shot('quiet');
  await drag('Audio','right',true);
  await verify('Audio','right');
  assert.equal(await evaluate('!!'+q('aside.celine')),false);
  await drag('Lyrics','left');
  await verify('Lyrics','left');
  await shot('paired');
  await drag('Look','cancel');
  assert.equal(await evaluate(q('nav.pages button[aria-current]')+'.textContent.trim()'),'Lyrics');
  await click(q('.celine-toggle'));
  await wait(q('#ask')+"?.value==='Keep this note'");
  for (const name of ['Deliver','Media','Edit','Audio','Lyrics','Look']) {
    for (const side of ['right','left']) {
      await drag(name,side);
      await verify(name,side);
    }
  }
  const order = () => evaluate(tabs+'.map(b=>b.innerText.trim())');
  await drag('Look','Edit');
  assert.deepEqual(await order(),['Media','Look','Edit','Audio','Lyrics','Deliver']);
  await click(q('.workflow.next'));
  await wait(q('nav.pages button[aria-current]')+".innerText==='Edit'");
  await evaluate(tab('Lyrics')+'.focus()');
  await cdp('Input.dispatchKeyEvent',{type:'keyDown',key:'ArrowRight',code:'ArrowRight',windowsVirtualKeyCode:39,modifiers:1});
  await pause(300);
  await verify('Lyrics','right');
  const menu = async name=>{
    const [x,y]=center(await box(tab(name)));
    await pointer('mousePressed',x,y,2,'right');
    await pointer('mouseReleased',x,y,0,'right');
    await wait('!!'+q('.seg .options'),20);
  };
  await menu('Deliver');
  await click(q('.seg .options button:nth-child(1)'));
  await pause(300);
  await verify('Deliver','left');
  await menu('Edit');
  await click(q('.seg .options button:nth-child(2)'));
  await pause(300);
  await verify('Edit','right');
  await menu('Edit');
  await click(q('.seg .options button:last-child'));
  assert.deepEqual(await order(),['Media','Edit','Audio','Lyrics','Look','Deliver']);
  await wait('!!'+q('aside.celine'));
  await evaluate("document.documentElement.style.zoom='1.25'");
  await pause(450);
  await drag('Audio','right');
  await verify('Audio','right');
  await drag('Look','left');
  await verify('Look','left');
  await evaluate("document.documentElement.style.zoom='1'");
  await pause(450);
  await cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value:'reduce'}]});
  const [x,y]=center(await box(tab('Audio')));
  await pointer('mousePressed',x,y);
  await pointer('mouseMoved',x,y-45);
  await wait('!!'+q('.drag-layer'),20);
  assert.equal(await evaluate('!!'+q('.bridge')),false);
  await pointer('mouseMoved',x,y-85);
  await wait('document.querySelector(".drop")?.getBoundingClientRect().bottom < '+(y-56),20);
  assert.equal(await evaluate('!!'+q('.return')),false);
  await pointer('mouseReleased',x,y-45,0);
  console.log('Verified closed suggestions, liquid pull, left and right placement for 6 pages, neutral cancel, chat preservation, reordering, Next, keyboard, menu, reset and reduced motion.');
}
