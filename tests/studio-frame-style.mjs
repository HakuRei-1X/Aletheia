// Frame style is a project setting: it changes the Exact preview, is one undo
// step, and keeps direct playback off while it is active.
import assert from 'node:assert/strict';

export async function checkFrameStyle({evaluate, wait}) {
  const image = "document.querySelector('.monitor img.live')";
  const ready = image + "?.src.includes('/frame?id=') && " + image + "?.naturalWidth>0";
  const invoke = (command, args) => evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`);
  const edit = body => invoke('edit', { edit: body });
  // Average colour of the leftmost 6% and the centre of the current frame.
  const sample = () => evaluate(`(async () => {
    const img = ${image};
    const c = document.createElement('canvas'); c.width = img.naturalWidth; c.height = img.naturalHeight;
    const g = c.getContext('2d'); g.drawImage(img, 0, 0);
    const avg = (x, w) => { const d = g.getImageData(x, 0, w, c.height).data; let s = [0,0,0];
      for (let i = 0; i < d.length; i += 4) { s[0] += d[i]; s[1] += d[i+1]; s[2] += d[i+2]; }
      const n = d.length / 4; return s.map(v => Math.round(v / n)); };
    return { side: avg(0, Math.max(1, Math.round(c.width * .06))), mid: avg(Math.round(c.width * .47), Math.round(c.width * .06)), w: c.width, h: c.height };
  })()`);
  await wait(ready);
  const lit = pixel => Math.max(...pixel);
  const frameKey = () => evaluate(`${image}.src`);
  await evaluate("[...document.querySelectorAll('.pages .seg > button')].find(b=>b.textContent.trim()==='Look').click()");
  await wait("!!document.querySelector('.look .framing select')");
  await new Promise(r=>setTimeout(r,700));
  await wait(ready);
  const before = await sample();
  const beforeSrc = await frameKey();

  // Choose a 1:1 crop with a blurred background through the Look page.
  await evaluate(`(()=>{const n=document.querySelector('.look .framing select');n.value='1:1';n.dispatchEvent(new Event('change',{bubbles:true}));})()`);
  await wait(`${image}?.src !== ${JSON.stringify(beforeSrc)} && ${ready}`);
  const cropSrc = await frameKey();
  await evaluate("document.querySelector('.look .framing button[aria-label=\"Blurred background\"]').click()");
  await wait(`${image}?.src !== ${JSON.stringify(cropSrc)} && ${ready}`);
  const styled = await sample();
  const styledSrc = await frameKey();
  assert.ok(lit(before.side) <= 8, 'a 4:3 picture in a 16:9 canvas starts with black sides: '+before.side);
  assert.ok(lit(styled.side) > 8, `blurred side should carry picture colour: ${styled.side}`);

  // Direct playback and native drafts are off while a style is active.
  const mode = await evaluate("document.querySelector('.monitor .mode')?.textContent.trim()");
  assert.equal(mode, 'Exact');

  // Rejecting a bad crop leaves the project alone and adds no undo step.
  await assert.rejects(edit({ op: 'frame', crop: 'wide' }));

  // Two undos (blur, then crop) restore the plain frame.
  const undo = () => evaluate("document.body.dispatchEvent(new KeyboardEvent('keydown',{key:'z',ctrlKey:true,bubbles:true}))");
  await undo();
  await wait(`${image}.src !== ${JSON.stringify(styledSrc)} && ${ready}`);
  await undo();
  await wait(`${image}.src !== ${JSON.stringify(cropSrc)} && ${ready}`);
  const restored = await sample();
  // Frame size follows the monitor, so compare what the style changes: the empty sides.
  assert.ok(lit(before.side) <= 8 && lit(restored.side) <= 8, 'plain fit leaves black sides: '+before.side+' / '+restored.side);
  assert.ok(lit(restored.mid) > 40, 'picture is back in the middle');
  console.log('Frame style changed the Exact preview, rejected a bad crop, and undid in two steps.');
}
