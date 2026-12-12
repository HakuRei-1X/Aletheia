// The interview036 fixture uses one 10 s clip, four transcript lines, no
// other timeline items, a filler from 2 to 2.3, and a later cue starting at 3.
import assert from 'node:assert/strict';
export async function checkInterviewDrafts({ evaluate }) {
  const invoke = (name,args={}) => evaluate("window.__TAURI_INTERNALS__.invoke(" + JSON.stringify(name) + "," + JSON.stringify(args) + ")");
  const cases = [
    ['Remove filler words',9.7,2.7],
    ['Cut 00:01.5–00:02.5',9,2],
    ['Make a 5-second vertical promo from this interview with captions',null,null],
    ['Make a 5-second vertical promo from this interview. Open with the strongest quote, add captions, and lower the music under dialogue.',null,null],
  ];
  const results=[];
  for(const [request,duration,cue] of cases) {
    const answer = await invoke('celine',{request,history:[],playhead:0,selectedClip:null,selectedAudio:null});
    assert.equal(answer.drafts.length,1,JSON.stringify(answer));
    const draft=answer.drafts[0];
    const original=await invoke('inspect',{item:{kind:'clip',index:1}});
    assert.equal(original,null);
    await invoke('preview_draft',{id:draft.id});
    await invoke('preview_draft',{id:null});
    const {project:p}=await invoke('keep_draft',{id:draft.id});
    if (duration!==null) {
      assert.ok(Math.abs(p.duration-duration)<0.002, JSON.stringify([request,p.duration]));
      assert.equal(p.lyrics.length,3);
      assert.ok(Math.abs(p.lyrics[1].start-cue)<0.002);
    } else {
      assert.deepEqual([p.width,p.height],[1080,1920]);
      assert.ok(p.clips.length>1 && p.duration>0 && p.duration<=5.1);
      assert.ok(p.lyrics.length && p.lyrics.every(l=>l.start>=0 && l.end<=p.duration+.001));
      assert.ok(draft.review?.length>=3);
      if(request.includes('lower the music')) {
        assert.equal(p.mixer.ducking_enabled,true);
        assert.ok(p.mixer.ducking_ranges>0);
        assert.equal(p.mixer.ducking_level,0.25);
        assert.ok(p.lyrics.some(line=>/ocean/i.test(line.name)), 'Lost dialogue while ducking music');
      }
      const plan = await invoke('native_plan');
      assert.equal(plan.grade.zoom,3.17);
      // The two five-word lines tie, so the later quote leads, with 100 ms preroll.
      assert.ok(Math.abs(plan.segments[0].source-2.9)<.001,JSON.stringify(plan.segments));
    }
    results.push({request,duration:p.duration,clips:p.clips.length,captions:p.lyrics.length,checks:draft.review?.length});
    const {project:restored}=await invoke('edit',{edit:{op:'undo'}});
    assert.equal(restored.mixer.ducking_enabled,false);
    assert.deepEqual([restored.clips.length,restored.lyrics.length,restored.duration,restored.width],[1,4,10,320]);
  }
  return results;
}
