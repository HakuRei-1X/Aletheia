// Real WebView2 in an isolated profile with video.json. Dialog automation
// is bound to the candidate process and a new temporary folder.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';

export async function checkWorkspace({evaluate,wait,folder,choose}) {
  const invoke=(cmd,args={})=>evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)},${JSON.stringify(args)})`);
  const ask=request=>invoke('celine',{request,playhead:0.25,history:[]});
  const undo=async()=> (await invoke('edit',{edit:{op:'undo'}})).project;
  const keep=async({drafts,action})=>{
    assert.equal(action,undefined);
    assert.equal(drafts.length,1);
    const {id}=drafts[0];
    await invoke('preview_draft',{id});
    await invoke('preview_draft',{id:null});
    return (await invoke('keep_draft',{id})).project;
  };
  const labels=JSON.parse(readFileSync(new URL('../studio/ui/src/lib/workspaceCommands.json',import.meta.url),'utf8'));
  for(const name of Object.keys(labels)){
    const label=name.endsWith('#')?name+'1':name;
    const result=await ask(label);
    assert.equal(result.action,label,JSON.stringify(result));
    assert.equal(result.drafts.length,0);
  }
  for (const phrase of ["Don't quit","Never export video","Do not retry export #1"]) {
    const result=await ask(phrase);
    assert.equal(result.action,undefined);
    assert.equal(result.drafts.length,0);
  }
  console.log(Object.keys(labels).length+' file and render requests dispatched. Negations passed.');
  const ready="!!document.querySelector('.celine .gear:enabled')";
  const send=async text=>{
    await wait(ready);
    await evaluate(`(() => {
      const field=document.querySelector('#ask');
      field.value=${JSON.stringify(text)};
      field.dispatchEvent(new Event('input',{bubbles:true}));
      field.form.requestSubmit();
    })()`);
  };
  const expect=async expression=>{
    try {await wait(expression,65);}
    catch(e) {throw Error(e+' '+await evaluate("document.querySelector('.celine .body')?.innerText.slice(-600)"))}
  };
  await send('show autosaves');
  await expect("!!document.querySelector('dialog[aria-label=Autosaves] header button:enabled')");
  await evaluate("document.querySelector('dialog header button').click()");
  await send('Rename project');
  await expect("!!document.querySelector('dialog form input')");
  await evaluate("document.querySelector('dialog').dispatchEvent(new Event('cancel',{cancelable:true}))");
  await expect("!document.querySelector('dialog')");
  await send('show render queue');
  await expect("!!document.querySelector('.deliver .targets')");
  for(const [label,index] of [['TikTok',1],['Reels',2],['Stories',3],['Phone',4],['Original',0]]){
    await send(label+' export');
    await expect(`!!document.querySelectorAll('.deliver .targets button')[${index}]?.classList.contains('on')`);
    if(index===1){
      await send('set bitrate to 4x');
      await expect("document.querySelector('.celine .body')?.innerText.includes('Choose Original')");
    }
  }
  for(const [i,what] of ['Small file','High','Best'].entries()){
    await send(what+' quality');
    await expect(`document.querySelector('.deliver .seg button.on')?.textContent.trim()===${JSON.stringify(what)}`);
  }
  for(const [input,visible] of [['1.5x','1.5×'],['2x','2×'],['3x','3×'],['4x','4×'],['Auto','Auto']]){
    await send(input+' bitrate');
    await expect(`document.querySelectorAll('.deliver .seg button.on')[1]?.textContent.trim()===${JSON.stringify(visible)}`);
  }
  for(const enabled of [false,true,false]){
    await send(enabled?'Enable GPU encoding':'Use CPU encoding');
    await expect(`document.querySelector('.deliver .check input:enabled')?.checked===${enabled}`);
    await expect(ready);
    assert.equal((await invoke('preferences')).prefs.hardware_export,enabled);
  }
  await send('Cancel export #1');
  await expect("document.querySelector('.celine .body')?.innerText.includes('unavailable for this queue entry')");
  console.log('File dialogs, five destinations, three qualities, five bitrate options, hardware preference and disabled actions passed.');

  const dest=join(folder,'output.mp4');
  await send('Add to render queue');
  await choose(dest,'export');
  await wait("document.querySelector('.deliver .job')?.innerText.includes('Saved')",240);
  const {stdout}=await promisify(execFile)('ffprobe',['-v','error','-show_streams','-of','json',dest],{windowsHide:true});
  const streams=JSON.parse(stdout).streams;
  assert.ok(streams.some(s=>s.codec_name==='aac'));
  assert.ok(streams.some(s=>s.codec_name==='h264'&&s.tags?.encoder?.includes('libx264')));
  assert.equal((await invoke('export_queue')).jobs.length,1);
  console.log('Real CPU MP4 and AAC export through chat passed.');

  const srt=join(folder,'captions.srt');
  await writeFile(srt,'1\n00:00:01,000 --> 00:00:02,000\nImported line\n');
  const [result]=await Promise.all([ask('Import SRT'),choose(srt,'open')]);
  assert.equal((await keep(result)).lyrics[0].name,'Imported line');
  assert.equal((await undo()).lyrics[0].name,'Audio test');
  const renamed=await keep(await ask('Please rename project to Demo Mix 57'));
  assert.equal(renamed.name,'Demo Mix 57');
  assert.equal((await undo()).name,'Audio QA');
  for(const [key,width,height] of [['720p',1280,720],['1080p',1920,1080],['1440p',2560,1440],['9:16',1080,1920],['4:5',1080,1350],['1:1',1080,1080]]) {
    const p=await keep(await ask('set output to '+key));
    assert.deepEqual([p.width,p.height],[width,height]);
    await undo();
  }
  const rate=await keep(await ask('set frame rate to 59.94 fps'));
  assert.equal(rate.fps,59.94);
  await undo();
  const preset=await keep(await ask('1440p 120fps'));
  assert.deepEqual([preset.width,preset.height,preset.fps],[2560,1440,120]);
  const restored=await undo();
  assert.deepEqual([restored.width,restored.height,restored.fps],[320,180,30]);
  console.log('Real subtitle dialog, rename, resolution, fractional FPS, combined preset, Preview and Undo passed.');
}
