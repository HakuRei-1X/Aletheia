// A 720p clip with no captions during its first seconds. Request a new
// scrub position just after an uncached still starts. Include queue time.

export async function measureScrubbing({evaluate,wait}) {
  await wait("document.querySelector('.monitor img.live')?.naturalWidth>0");
  return await evaluate(`(async()=>{
    const api=window.__TAURI_INTERNALS__;
    const seen=[];
    const handler=api.transformCallback(({payload})=>seen.push({...payload,when:performance.now()}));
    await api.invoke('plugin:event|listen',{event:'frame',target:{kind:'Any'},handler});
    const sleep=ms=>new Promise(r=>setTimeout(r,ms));
    const request=(at,draft)=>api.invoke('request_frame',{at,width:640,height:360,draft});
    async function sample(at,draft) {
      const start=performance.now();
      await request(at,draft);
      for(let i=0;i<4000;i++) {
        const frame=seen.find(p=>p.at===at && p.when>=start);
        if(frame) {
          if(frame.error || (draft && !frame.native_draft)) throw Error(JSON.stringify(frame));
          return Math.round((frame.when-start)*10)/10;
        }
        await sleep(3);
      }
      throw Error('Frame timeout '+at);
    }
    await sample(.125,true);
    const waits=[];
    for(let i=0;i<6;i++){
      await request(2.1+i/24,false);
      await sleep(45);
      waits.push(await sample(.25+i/24,true));
    }
    const settled=await sample(1.9,false);
    const cached=await sample(1.9,false);
    return {waits,settled,cached};
  })()`);
}
