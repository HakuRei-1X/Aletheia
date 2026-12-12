// Runs in the Windows desktop test harness on a project with a song and video.
import assert from 'node:assert/strict';

export async function checkPreviewSettings({ evaluate, wait, cdp }) {
  async function click(selector) {
    await wait(`!!document.querySelector(${JSON.stringify(selector)})`, 60);
    await evaluate(`document.querySelector(${JSON.stringify(selector)}).click()`);
  }
  const adjust = (label, value) => evaluate(`(() => {
    const input = document.querySelector('[aria-label="' + ${JSON.stringify(label)} + '"]');
    input.value = ${value};
    input.dispatchEvent(new Event('input', { bubbles: true }));
  })()`);
  assert.equal(await evaluate("document.querySelector('.monitor .mode')?.textContent.trim()"), 'Exact');
  assert.equal(await evaluate("!!document.querySelector('button.mode, .monitor video')"), false);
  const frame = "document.querySelector('.monitor .frame')";
  const width = () => evaluate(frame + '?.clientWidth');
  const initialWidth = await width();
  assert.ok(initialWidth > 100);
  await click('button[aria-label="Preview settings"]');
  await wait("document.querySelector('#preview-settings').matches(':popover-open')", 60);
  const clip = "getComputedStyle(document.querySelector('.play .transport-icon'),'::after').clipPath";
  const triangle = await evaluate(clip);
  assert.match(triangle, /^polygon/);
  await wait("!document.querySelector('#preview-settings').getAnimations().some(a=>a.playState==='running')");
  const bounds = await evaluate("document.querySelector('#preview-settings').getBoundingClientRect().toJSON()");
  const button = await evaluate("document.querySelector('.preview-settings').getBoundingClientRect().toJSON()");
  assert.ok(bounds.bottom <= button.top + 1 && Math.abs(bounds.left - button.left) <= 4);
  await adjust('Preview scale',60);
  await wait(`Math.abs(${frame}.clientWidth - ${initialWidth * 0.6}) <= 2`);
  await click('#preview-settings button');
  await wait(`${frame}.clientWidth === ${initialWidth}`);
  // The Exact mixer runs on Studio's audio thread. Check values, live
  // toggles and uninterrupted transport here and device behavior separately.
  const volume = "document.querySelector('[aria-label=\"Preview volume\"]').value";
  const time = "document.querySelector('.monitor .tc').value";
  await adjust('Preview volume',50);
  await wait(volume+"==='50'");
  await click('button[aria-label="Preview settings"]');
  await click('button.play');
  await wait("document.querySelector('.monitor .tc').value !== '00:00:00:00'");
  await click('button[aria-label="Preview settings"]');
  await wait("document.querySelector('.play.live') && !document.querySelector('.transport-icon').getAnimations({subtree:true}).some(a=>a.playState==='running')");
  assert.notEqual(await evaluate(clip),triangle);
  await adjust('Preview volume',100);
  await wait(volume+"==='100'");
  await click('button[aria-label="Preview settings"]');
  await click('button[aria-label="Mute preview"]');
  await click('button[aria-label="Unmute preview"]');
  await wait("!!document.querySelector('[aria-label=\"Mute preview\"]')");
  const at = await evaluate(time);
  await wait(time+"!=="+JSON.stringify(at),40);
  await click('button[aria-label=Pause]');
  await wait("!!document.querySelector('button[aria-label=Play]')");
  await wait(clip+"==="+JSON.stringify(triangle));
  const page = name => wait("document.querySelector('.pages [aria-current=step]')?.textContent.trim()===" + JSON.stringify(name));
  await click('.workflow.back');
  await page('Media');
  assert.ok(await evaluate("document.querySelector('.workflow.back').disabled"));
  for (const name of ['Edit','Audio','Lyrics','Look','Deliver']) {
    await click('.workflow.next');
    await page(name);
  }
  assert.ok(await evaluate("document.querySelector('.workflow.next').disabled"));
  await cdp('Emulation.setDeviceMetricsOverride',{ width:800,height:680,deviceScaleFactor:1,mobile:false });
  try {
    await wait("window.innerWidth === 800");
    assert.ok(await evaluate(`(() => {
      const tabs = document.querySelector('.pages .seg').getBoundingClientRect();
      const back = document.querySelector('.workflow.back').getBoundingClientRect();
      const next = document.querySelector('.workflow.next').getBoundingClientRect();
      return back.right <= tabs.left && tabs.right <= next.left && next.right <= innerWidth;
    })()`));
    await click('.workflow.back');
    await page('Look');
  } finally { await cdp('Emulation.clearDeviceMetricsOverride'); }
  return { checks: 'preview scale and reset, live volume controls, mute, Exact controls, and six-page Back and Next' };
}
