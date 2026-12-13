import test from 'node:test';
import assert from 'node:assert/strict';
import {bevelRay, lensPixels} from '../src/lib/liquid.ts';

test('normal incidence is neutral and refraction grows toward the rim', () => {
  assert.equal(bevelRay(1),0);
  assert.ok(Math.abs(bevelRay(0) - Math.sqrt(1.5**2 - 1)) < 1e-8);
  for (let i=0; i<100; i++) assert.ok(bevelRay(i/100)>bevelRay((i+1)/100));
});

test('rounded glass has a clear center, symmetric offsets and directional reflection', () => {
  for (const [w,h] of [[200,82],[103,87],[90,213]]) {
    const data = new Uint8ClampedArray(w*h*4);
    lensPixels(data,w,h,10,16);
    const pixel = (x,y) => Array.from(data.slice((w*y+x)*4,(w*y+x+1)*4));
    const cx=w>>1, cy=h>>1;
    assert.deepEqual(pixel(cx,cy),[128,128,0,255]);
    assert.deepEqual(pixel(0,0),[128,128,0,255]);
    const top=pixel(cx,0), bottom=pixel(cx,h-1);
    assert.ok(top[1]>128 && top[2]>bottom[2] && bottom[2]>0);
    assert.equal(top[1]+bottom[1],256);
    assert.ok(pixel(1,cy)[0]>128 && pixel(w-2,cy)[0]<128);
    assert.ok(pixel(4,4)[0]>128 && pixel(4,4)[1]>128);
    assert.ok(pixel(cx,0)[2] > pixel(cx,3)[2]);
    for (let x=0;x<w;x++) for(let y=0;y<h;y++) {
      const a=(w*y+x)*4, opposite=(w*h-1)*4-a;
      assert.equal(data[a]+data[opposite],256);
      assert.equal(data[a+1]+data[opposite+1],256);
      assert.equal(data[a+3],255);
    }
  }
});
