import test from 'node:test';
import assert from 'node:assert/strict';
import { once } from 'node:events';
import { mkdtemp, readFile, readdir, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { receiver } from './receiver.mjs';

test('receipt follows a private write, with no read API or extra fields', async () => {
  const dir = await mkdtemp(join(tmpdir(),'celine-report-'));
  const server = receiver(dir).listen(0, '127.0.0.1');
  await once(server, 'listening');
  try {
    const url = 'http://127.0.0.1:'+server.address().port+'/v1/celine-reports';
    const send = report => fetch(url, {method:'POST', headers:{'Content-Type':'application/json'}, body:JSON.stringify(report)});
    const report = {version:'0.9.40', category:'Unintended edit', context:'Preview', note:'Synthetic test'};
    const response = await send(report);
    assert.equal(response.status, 201);
    const id = await response.text();
    assert.match(id, /^[a-f0-9]{32}$/);
    assert.deepEqual(JSON.parse(await readFile(join(dir,id+'.json'),'utf8')), report);
    assert.equal((await fetch(url+'/'+id)).status,404);
    assert.equal((await send({...report,chat:'secret'})).status,400);
    assert.equal((await send({...report,note:'a'.repeat(1201)})).status,400);
    assert.deepEqual(await readdir(dir), [id+'.json']);
  } finally { server.close(); await rm(dir,{recursive:true}); }
});
