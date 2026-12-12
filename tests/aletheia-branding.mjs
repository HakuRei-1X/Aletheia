// Launch the Windows candidate with the video.json test project.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

export async function checkBranding({evaluate}) {
  const settings=JSON.parse(await readFile(new URL('../studio/tauri.conf.json',import.meta.url),'utf8'));
  assert.equal(settings.productName,'Aletheia');
  assert.equal(settings.identifier,'com.slenvy.studio');
  assert.equal(settings.app.windows[0].title,settings.productName);
  const view=await evaluate(`(async()=>{
    const icon=document.querySelector('link[rel=icon]');
    const img=new Image();
    img.src=icon.href;
    await img.decode();
    const canvas=document.createElement('canvas');
    canvas.width=canvas.height=1024;
    const ctx=canvas.getContext('2d');
    ctx.drawImage(img,0,0,1024,1024);
    const pixel=(x,y)=>Array.from(ctx.getImageData(x,y,1,1).data);
    const background=[pixel(512,100),pixel(100,512),pixel(900,512),pixel(512,900)];
    if(!background.every(sample=>sample.join(',')==='39,26,41,255')) throw Error('Unexpected tile colors '+JSON.stringify(background));
    if(pixel(570,330).join(',')===pixel(748,700).join(',')) throw Error('Missing ribbon gradient');
    const badge=document.querySelector('.badge');
    return {title:document.title,badge:badge.textContent.trim(),tooltip:badge.title,
      width:img.naturalWidth,project:document.querySelector('.title').textContent.trim(),
      fits:badge.scrollWidth<=badge.clientWidth+1 && badge.scrollHeight<=badge.clientHeight+1};
  })()`);
  assert.deepEqual(view,{title:'Aletheia',badge:'Aletheia '+settings.version,tooltip:'Aletheia',width:1024,project:'Audio QA',fits:true});
  console.log(view);
}
