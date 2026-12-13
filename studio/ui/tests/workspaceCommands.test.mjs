import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {workspaceCommand,confirmJob,permitsJobAction} from '../src/lib/workspaceCommands.ts';
const labels=JSON.parse(readFileSync(new URL('../src/lib/workspaceCommands.json',import.meta.url),'utf8'));

test('Only known file and Deliver commands with valid positions reach the panel',()=>{
  for(const name of Object.keys(labels)) {
    const numbered=name.endsWith('#');
    const command=workspaceCommand(numbered?name+'4':name);
    assert.ok(command?.action.kind, name);
    assert.equal(command.index,numbered?3:-1);
  }
  for (const name of ['__proto__','constructor','Open autosave #0','Retry export #','Cancel export #-1','Cancel export #1.5','Quit #2','Open recent project #99999999999999999','Open video c:/x.mp4']) {
    assert.equal(workspaceCommand(name),undefined,name);
  }
});

test('Queue actions have the same availability for manual clicks and chat',()=>{
  const matrix={running:['cancel'],queued:['remove'],done:['reveal'],cancelling:[],failed:['remove','retry'],cancelled:['remove','retry']};
  for (const [status,expected] of Object.entries(matrix)){
    assert.deepEqual(['cancel','remove','retry','reveal'].filter(a=>permitsJobAction({status},a)),expected);
  }
});

test('Confirmation binds queue actions to the visible entry and status',async()=>{
  const job={id:12,path:'chosen.mp4',status:'failed'};
  const refresh=async()=>({jobs:[job]});
  const approved=text=>{assert.match(text,/chosen\.mp4/);return true};
  assert.equal(await confirmJob([job],0,'retry',()=>false,()=>assert.fail()),undefined);
  assert.equal(await confirmJob([job],0,'retry',approved,refresh),job);
  for(const change of [{id:13},{status:'queued'},{path:'different.mp4'}]){
    await assert.rejects(confirmJob([job],0,'retry',approved,async()=>({jobs:[{...job,...change}]})),/queue changed/);
  }
  await assert.rejects(confirmJob([job],1,'retry',approved,refresh),/unavailable/);
  await assert.rejects(confirmJob([job],0,'cancel',approved,refresh),/unavailable/);
  const done={...job,status:'done'};
  assert.equal(await confirmJob([done],0,'reveal',()=>assert.fail(),async()=>({jobs:[done]})),done);
});
