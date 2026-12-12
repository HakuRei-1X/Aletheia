// node tests/aletheia-icons.mjs <release exe> [setup exe]
import { readFile } from 'node:fs/promises';
import assert from 'node:assert/strict';

const ico=await readFile(new URL('../studio/icons/icon.ico',import.meta.url));
const sizes=new Map();
for(let i=0;i<ico.readUInt16LE(4);i++){
  const entry=6+i*16, start=ico.readUInt32LE(entry+12), length=ico.readUInt32LE(entry+8);
  assert.equal(ico[entry],ico[entry+1]);
  assert.ok(length>0 && start+length<=ico.length);
  sizes.set(ico[entry] || 256,ico.subarray(start,start+length));
}
for(const size of [16,24,32,48,64,256]) assert.ok(sizes.has(size));
assert.ok(process.argv.length>2,'Supply a built executable');
for(const path of process.argv.slice(2)){
  const binary=await readFile(path);
  assert.equal(binary.toString('ascii',0,2),'MZ');
  for(const [size,image] of sizes){
    assert.ok(binary.includes(image),path+' is missing the '+size+'px icon');
  }
  console.log(path, 'contains Aletheia icon resources at', [...sizes.keys()]);
}
