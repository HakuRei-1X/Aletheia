// Desktop fixtures use 30 fps. The transcript project has 'ocean' at 0.5,
// 'blue ocean' at 3 and 'ocean' at 6. The uncued clip has a spoken 'blue bird'.
import assert from 'node:assert/strict';

export async function checkSpeechJumps({evaluate,wait,whisper}) {
  const tc = "document.querySelector('.monitor .tc').value";
  const messages = "document.querySelectorAll('.msg.celine')";
  const hits = "document.querySelectorAll('.msg.celine .spoken')";
  const ask = async text => {
    await wait("!!document.querySelector('#ask') && !document.querySelector('.chips button:disabled')");
    const n = await evaluate(messages + '.length');
    await evaluate(`(() => {
      const input = document.querySelector('#ask');
      input.value = ${JSON.stringify(text)};
      input.dispatchEvent(new Event('input',{bubbles:true}));
      input.form.requestSubmit();
    })()`);
    await wait(messages + '.length > ' + n + " && !document.querySelector('.chips button:disabled')",600);
    return evaluate("Array.from(" + messages + ").at(-1).textContent");
  };
  if (whisper) {
    const result = await ask('Find where they say blue bird');
    assert.match(result,/blue bird/i);
    const cue = await evaluate(hits + '[0]?.textContent');
    assert.match(cue ?? '',/blue bird/i);
    const start = parseFloat(cue);
    const time = (await evaluate(tc)).split(':').map(Number);
    assert.ok(Math.abs(time[2] + time[3]/30 - start) < .06, JSON.stringify({time,start}));
    assert.ok(await evaluate("document.querySelector('button[aria-label=Undo]').disabled"));
    return {whisper:cue, time};
  }
  await ask('Go to 00:04');
  await wait(tc + "==='00:00:04:00'",40);
  await ask('Go to 00:00');
  await wait(tc + "==='00:00:00:00'",40);
  const result = await ask('Show me where they mention blue ocean?');
  assert.match(result,/3 matches/i);
  assert.equal(await evaluate(hits + '.length'),3);
  await wait(tc + "==='00:00:03:00'",40);
  await evaluate(hits + '[1].click()');
  await wait(tc + "==='00:00:00:15'",40);
  await evaluate(hits + '[2].click()');
  await wait(tc + "==='00:00:06:00'",40);
  assert.match(await ask('Find where they say rainfall'), /no spoken match/i);
  assert.equal(await evaluate(tc),'00:00:06:00');
  assert.ok(await evaluate("document.querySelector('button[aria-label=Undo]').disabled"));
  await evaluate("document.body.dispatchEvent(new KeyboardEvent('keydown',{key:'s',bubbles:true}))");
  await wait(hits + '[0].disabled===true',50);
  return 'Timecode jumps, question routing, ranked transcript matches, click to jump, no hits, clean history and stale result guard';
}
