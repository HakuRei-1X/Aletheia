// Compare native settled frames with the previous release's FFmpeg output.
// Width and height must match. Keep the baseline outside the repository.
import assert from 'node:assert/strict';
import {readFileSync,writeFileSync} from 'node:fs';
export async function checkSettled({evaluate,wait,record,path}) {
  await wait("document.querySelector('.monitor img.live')?.naturalWidth>0",300);
  const frames=await evaluate(`(async()=>{
    const api=window.__TAURI_INTERNALS__;
    let receive;
    const handler=api.transformCallback(({payload})=>receive?.(payload));
    await api.invoke('plugin:event|listen',{event:'frame',target:{kind:'Any'},handler});
    const out=[];
    for(const at of [0.25,0.625,1.125,1.9,4.5]){
      const frame=await new Promise((resolve,reject)=>{
        const timeout=setTimeout(()=>reject(Error('Timeout')),20000);
        receive=f=>{if(f.at===at){clearTimeout(timeout); resolve(f)}};
        api.invoke('request_frame',{at,width:640,height:360,draft:false}).catch(reject);
      });
      if(frame.error)throw Error(frame.error);
      const bitmap=await createImageBitmap(await (await fetch('http://slenvy.localhost/frame?id='+frame.id,{cache:'no-store'})).blob());
      const ctx=new OffscreenCanvas(640,360).getContext('2d');
      ctx.drawImage(bitmap,0,0);
      const pixels=ctx.getImageData(0,0,640,360).data;
      let bytes='';
      for(let i=0;i<pixels.length;i+=16384)bytes+=String.fromCharCode(...pixels.subarray(i,i+16384));
      out.push({at,ms:frame.ms,width:bitmap.width,height:bitmap.height,rgba:btoa(bytes)});
      bitmap.close();
    }
    // A new seek must supersede a caption render, even inside FFmpeg.
    let obsolete=false;
    const start=performance.now();
    const latest=await new Promise((resolve,reject)=>{
      const timer=setTimeout(()=>reject(Error('No fresh frame')),10000);
      receive=f=>{
        if(f.at===1.25)obsolete=true;
        if(f.at===0.875){clearTimeout(timer);resolve(f)}
      };
      const request=at=>api.invoke('request_frame',{at,width:640,height:360,draft:false});
      request(1.25).then(()=>setTimeout(()=>request(0.875).catch(reject),30)).catch(reject);
    });
    if(latest.error || obsolete)throw Error('Stale or failed seek');
    out[0].interrupted=performance.now()-start;
    return out;
  })()`);
  if(record){writeFileSync(path,JSON.stringify(frames));return;}
  const refs=JSON.parse(readFileSync(path,'utf8'));
  console.log('Superseded caption seek (ms)',frames[0].interrupted);
  for(const [i,f] of frames.entries()){
    const ref=refs[i];
    assert.deepEqual([f.at,f.width,f.height],[ref.at,ref.width,ref.height]);
    const a=Buffer.from(f.rgba,'base64'),b=Buffer.from(ref.rgba,'base64');
    const mae=a.reduce((n,v,j)=>n+Math.abs(v-b[j]),0)/(a.length*.75);
    console.log({at:f.at,ms:f.ms,previous:ref.ms,mae});
    assert.ok(mae<15);
    if(f.at===1.125)assert.equal(mae,0);
  }
}
