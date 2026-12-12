// Run against a 6 s, 2560 x 1440, 120 fps H.264 fixture. Count presentations
// and canvas submissions separately. Neither measures a physical panel.
import { execFileSync } from 'node:child_process';
import { existsSync,readFileSync } from 'node:fs';
import assert from 'node:assert/strict';

export async function measurePlayback({evaluate,wait},mode) {
  await wait("document.querySelector('.monitor img.live')?.naturalWidth > 0",300);
  const gameplay=mode==='gameplay'||mode==='game-mix';
  if(gameplay || mode==='old-game') {
    await evaluate(`(()=>{
      const AudioImpl=window.Audio;
      window.Audio=class extends AudioImpl { constructor(...args){super(...args);window.testMix=this;this.addEventListener("play",()=>{this.muted=true})} };
      document.addEventListener('play',ev=>{if(ev.target instanceof HTMLMediaElement)ev.target.muted=true},true);
      window.__testGameplay=true;
    })()`);
  }
  if(mode==='warm'||mode==='game-mix'){
    // Separate ongoing playback from work on the first app launch.
    await evaluate("new Promise(resolve=>setTimeout(()=>resolve(true),2000))");
  }
  if(mode==='prepare') {
    await evaluate("document.querySelector('.preview-settings').click()");
    await wait("!!document.querySelector('.prepare-exact:enabled')");
    await evaluate("document.querySelector('.prepare-exact').click()");
    await wait("!!document.querySelector('.cache-ready')",1500);
    await evaluate("document.getElementById('preview-settings').hidePopover()");
  }
  const sample = await evaluate(`(async () => {
    const q = s=>document.querySelector(s);
    const sleep = ms=>new Promise(r=>setTimeout(r,ms));
    let draws=0, ticks=0, presented=0, callbacks=0;
    const proto=CanvasRenderingContext2D.prototype, old=proto.drawImage;
    proto.drawImage=function(...args){
      const ok=old.apply(this,args);
      if(this.canvas.matches('.monitor canvas.playback')) draws++;
      return ok;
    };
    const t=performance.now();
    q('.play').click();
    let video;
    while(performance.now()-t < 18000) {
      video=q('.monitor video');
      if(video?.currentTime>0.1 || draws>=2) break;
      await sleep(20);
    }
    if(!video && draws<2) throw Error('No playback '+q('.notice')?.innerText);
    let active=true;
    const raf=()=>{if(active){ticks++; requestAnimationFrame(raf)}};
    requestAnimationFrame(raf);
    const frame=(_,m)=>{if(active){callbacks++;presented=m.presentedFrames; video.requestVideoFrameCallback(frame)}};
    if(video)video.requestVideoFrameCallback(frame);
    const quality=()=>video?.getVideoPlaybackQuality();
    const atStart=quality(), time=performance.now(), pos=video?.currentTime;
    const drops=[];
    draws=0;
    const drift=[];
    for(let i=1;i<=(window.__testGameplay?30:7);i++){
      await sleep(Math.max(0,time+500*i-performance.now()));
      if(video && window.testMix)drift.push(Math.abs(video.currentTime-window.testMix.currentTime));
      if(video)drops.push(quality().droppedVideoFrames-atStart.droppedVideoFrames);
    }
    const dt=(performance.now()-time)/1000, end=quality();
    active=false;
    const result={startMs:time-t,seconds:dt,refresh:ticks/dt,submissions:draws/dt,callbacks:callbacks/dt,
      width:video?.videoWidth ?? q('.playback')?.width,height:video?.videoHeight ?? q('.playback')?.height,
      videoSeconds:video?.currentTime-pos, total:end?.totalVideoFrames-atStart?.totalVideoFrames,
      dropped:end?.droppedVideoFrames-atStart?.droppedVideoFrames, drops, presented};
    if(video) result.url=video.currentSrc;
    if(drift.length) result.maxAudioSkew=Math.max(...drift);
    proto.drawImage=old;
    if(q('.play.live'))q('.play').click();
    return result;
  })()`);
  const url=sample.url;
  delete sample.url;
  if(mode==='prepare') {
    const file=decodeURIComponent(new URL(url).pathname.slice(1));
    assert.match(file,/studio-exact-[a-zA-Z0-9_-]+[\\/]preview[.]mp4$/);
    const {streams}=JSON.parse(execFileSync('ffprobe',['-v','error','-show_entries','stream=codec_name,width,height,r_frame_rate,bit_rate,nb_frames','-of','json',file],{encoding:'utf8',windowsHide:true}));
    const video=streams.find(s=>s.codec_name==='h264');
    assert.equal(video.r_frame_rate,'120/1');
    assert.equal(video.width,2560);
    assert.equal(video.height,1440);
    assert.equal(+video.nb_frames,720);
    assert.ok(streams.some(s=>s.codec_name==='aac'));
    sample.bitsPerSecond=+video.bit_rate;
    // Compare luma against the source before and during the caption.
    const fixture=JSON.parse(readFileSync(process.env.ENVY_QA_FIXTURE,'utf8').replace(/^\uFEFF/,''));
    const difference=at=>{
      const luma=path=>execFileSync('ffmpeg',['-v','error','-ss',String(at),'-i',path,'-frames:v','1','-vf','scale=640:360','-pix_fmt','gray','-f','rawvideo','-'],{windowsHide:true});
      const raw=luma(fixture.clips[0].path),rendered=luma(file);
      assert.equal(rendered.length,640*360);
      return raw.reduce((count,v,i)=>count+(Math.abs(v-rendered[i])>55),0);
    };
    sample.beforeCaption=difference(0.25);
    sample.duringCaption=difference(2);
    assert.ok(sample.duringCaption>sample.beforeCaption+50,JSON.stringify(sample));
    const click=name=>evaluate(`[...document.querySelectorAll('button')].find(b=>b.textContent.trim()===${JSON.stringify(name)}).click()`);
    await click('Deliver');
    await wait("!!document.querySelector('.high-rate.on')");
    await click('4×');
    await wait("document.body.innerText.includes('240 Mbps')");
    await click('720p');
    await wait("!!document.querySelector('.high-rate:not(.on)')");
    assert.ok(!await evaluate("!!document.querySelector('.cache-ready')"));
    assert.ok(!existsSync(file),'edit must release the temporary movie');
    await evaluate("document.querySelector('.high-rate').click()");
    await wait("!!document.querySelector('.high-rate.on')");
    await evaluate("document.querySelector('header button[aria-label=Undo]').click()");
    await wait("!!document.querySelector('.high-rate:not(.on)')");
  }
  console.log(JSON.stringify(sample));
  await wait("!!document.querySelector('.play:not(.live)') && !document.querySelector('.monitor video')");
  if(gameplay){
    assert.equal(sample.width,1920);
    assert.equal(sample.height,1080);
    assert.ok(sample.videoSeconds>14.5 && sample.videoSeconds<15.5);
    if(mode==='game-mix') {
      assert.ok(sample.maxAudioSkew < .12);
      assert.ok(await evaluate('window.testMix.paused'));
    }
    for(let attempt=0;attempt<3;attempt++){
    const resumeAt=await evaluate("document.querySelector('.monitor .tc').value");
    await evaluate("document.querySelector('.play').click()");
    await new Promise(r=>setTimeout(r,1100));
    console.log(await evaluate("({tc:document.querySelector('.monitor .tc').value,video:document.querySelector('.monitor video')?.currentTime,mix:window.testMix?.currentTime,play:document.querySelector('.play').ariaLabel,notice:document.querySelector('.notice')?.innerText})"));
    await wait(`document.querySelector('.monitor video')?.currentTime>${sample.videoSeconds+.1}`,150);
    await evaluate("document.querySelector('.play').click()");
    await wait("!document.querySelector('.monitor video')");
    assert.notEqual(await evaluate("document.querySelector('.monitor .tc').value"),resumeAt);
    }
  } else if(mode==='old-game'){
    assert.ok(sample.seconds>=14.9 && sample.submissions>0);
  } else if(mode!=='baseline' && mode!=='live') {
    assert.equal(sample.width,2560);
    assert.equal(sample.height,1440);
    assert.ok(sample.videoSeconds>3 && sample.videoSeconds<4);
    assert.ok(sample.total-sample.dropped>360);
    assert.ok(sample.callbacks>100);
  }
  if(mode==='live') assert.ok(sample.submissions>0);
  return sample;
}
