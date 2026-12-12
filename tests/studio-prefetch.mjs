// Run after the native draft smoke checks on the 24 fps landscape fixture.
import assert from 'node:assert/strict';

export async function checkPrefetch({seek,evaluate,delay}) {
  const sample = async frame => {
    assert.equal(frame.native_draft,true);
    assert.equal(frame.error,null);
    return evaluate(`(async()=>{
      const r=await fetch('http://slenvy.localhost/frame?id='+${frame.id},{cache:'no-store'});
      if(!r.ok)throw Error('frame unavailable');
      const bytes=new Uint8Array(await r.arrayBuffer());
      let binary='';
      for (const b of bytes) binary+=String.fromCharCode(b);
      return btoa(binary);
    })()`);
  };
  const edit = change => evaluate(`window.__TAURI_INTERNALS__.invoke('edit',{edit:${JSON.stringify(change)}})`);
  await edit({op:'output',name:'Adjacent QA'});
  await seek(12/24,true);
  await seek(13/24,true);
  await delay(90);
  const hit=await seek(14/24,true);
  assert.equal(hit.cached,true);
  const predicted=await sample(hit);
  const adjacent=await sample(await seek(13/24,true));
  assert.ok(predicted!==adjacent,'Adjacent video samples should differ');
  await edit({op:'undo'});
  const direct=await seek(14/24,true);
  assert.equal(direct.cached,undefined);
  assert.ok(predicted===await sample(direct),'Predicted JPEG must equal the uncached JPEG at the same tick');
  console.log('Predicted frame equals uncached JPEG, differs from neighbor, and invalidates on Undo.');
}
