import test from 'node:test';
import assert from 'node:assert/strict';
import {watchInspection,inspectionFor} from '../src/lib/inspection.ts';

test('An Inspector read failure never exposes the previous selection or fields',async()=>{
  const first={kind:'clip',index:0}, second={kind:'lyric',index:0};
  let result=null;
  const publish=x=>{result=x};
  const cancel=watchInspection(first,async()=>({title:'Clip'}),publish);
  await Promise.resolve();
  assert.equal(inspectionFor(result,first).shown.title,'Clip');
  assert.equal(inspectionFor(result,second),null);
  assert.equal(inspectionFor(result,{...first}),null);
  assert.equal(inspectionFor(result,null),null);
  cancel();
  watchInspection(second,async()=>{throw Error('Gone')},publish);
  await Promise.resolve();
  assert.equal(inspectionFor(result,second).shown,null);
  assert.match(inspectionFor(result,second).error,/Gone/);
  watchInspection(second,async()=>({title:'Line'}),publish);
  await Promise.resolve();
  assert.equal(inspectionFor(result,second).error,null);
  assert.equal(inspectionFor(result,second).shown.title,'Line');
});

test('Late Inspector replies cannot replace a newer read for the same item',async()=>{
  const item={kind:'clip',index:0};
  const updates=[];
  const stale=Promise.withResolvers();
  const cancel=watchInspection(item,()=>stale.promise,r=>updates.push(r.shown));
  cancel();
  watchInspection(item,async()=>({title:'New'}),r=>updates.push(r.shown));
  stale.resolve({title:'Stale'});
  await Promise.resolve();
  assert.deepEqual(updates,[{title:'New'}]);
});
