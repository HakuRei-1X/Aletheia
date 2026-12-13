import test from 'node:test';
import assert from 'node:assert/strict';
import {aspectLabel, frameBox, posterSource, frameRatios} from '../src/lib/framing.ts';

test('size labels reduce to the actual canvas ratio, including custom projects',()=>{
  for (const [w,h,label] of [[1280,720,'16:9'],[1920,1080,'16:9'],[2560,1440,'16:9'],[1080,1920,'9:16'],[1080,1080,'1:1'],[1080,1350,'4:5'],[1440,1080,'4:3'],[0,0,'—']]) {
    assert.equal(aspectLabel(w,h),label);
  }
});

test('fit keeps the whole picture inside portrait and landscape canvases',()=>{
  const wide=frameBox(9/16,16/9,'fit');
  const tall=frameBox(16/9,9/16,'fit');
  assert.equal(wide.width,100);
  assert.equal(wide.height,31.640625);
  assert.equal(tall.height,100);
  assert.equal(tall.width,wide.height);
  assert.ok(tall.gaps && wide.gaps);
  assert.equal(frameBox(16/9,16/9,'fit').gaps,false);
  assert.deepEqual(frameBox(16/9,9/16,'fill'),{width:100,height:100,gaps:false});
});

test('each style retains its own aspect inside any canvas without resizing the canvas',()=>{
  for (const canvas of [16/9,9/16,1,4/5]) for(const [crop,ratio] of frameRatios) {
    const box=frameBox(canvas,16/9,crop);
    assert.ok(Math.abs(canvas*box.width/box.height-ratio)<.00001);
    assert.equal(Math.max(box.width,box.height),100);
    assert.equal(box.gaps,ratio!==canvas);
  }
});

test('posters use a selected video before the first clip, never a sound track',()=>{
  const p={clip_sources:[{path:'one'},{path:'two'}],media:[{kind:'audio',path:'song'},{kind:'video',path:'three'}]};
  assert.equal(posterSource(p,{kind:'clip',index:1}),'two');
  assert.equal(posterSource(p,{kind:'audio',index:1}),'one');
  assert.equal(posterSource(p,{kind:'clip',index:99}),'one');
  assert.equal(posterSource({media:p.media},null),'three');
  assert.equal(posterSource({media:[]},null),'');
});
