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
  const exact = "document.querySelector('button.mode')?.textContent.trim() === 'Exact'";
  const initiallyExact = await evaluate(exact);
  if (initiallyExact) await click('button.mode');
  const frame = "document.querySelector('.monitor .frame')";
  const width = () => evaluate(frame + '?.clientWidth');
  const initialWidth = await width();
  assert.ok(initialWidth > 100);
  await click('button[aria-label="Preview settings"]');
  await wait("document.querySelector('#preview-settings').matches(':popover-open')", 60);
  const bounds = await evaluate("document.querySelector('#preview-settings').getBoundingClientRect().toJSON()");
  const button = await evaluate("document.querySelector('.preview-settings').getBoundingClientRect().toJSON()");
  assert.ok(bounds.bottom <= button.top + 1 && Math.abs(bounds.left - button.left) <= 4);
  await adjust('Preview scale',60);
  await wait(`Math.abs(${frame}.clientWidth - ${initialWidth * 0.6}) <= 2`);
  await click('#preview-settings button');
  await wait(`${frame}.clientWidth === ${initialWidth}`);
  await evaluate(`(() => {
    const NativeAudio = window.Audio;
    window.previewVoices = [];
    window.Audio = class extends NativeAudio {
      constructor(...args) { super(...args); window.previewVoices.push(this); }
    };
  })()`);
  const song = "window.previewVoices.find(voice => decodeURIComponent(voice.src).endsWith('song.wav') && !voice.paused)";
  await adjust('Preview volume',50);
  await click('button[aria-label="Preview settings"]');
  await click('button.play');
  const half = await wait(song + '?.volume', 80);
  await click('button[aria-label="Preview settings"]');
  await adjust('Preview volume',100);
  const full = await wait(`${song}?.volume > ${half * 1.8} && ${song}.volume`, 60);
  assert.ok(Math.abs(full - half * 2) < 0.03, JSON.stringify({ half, full }));
  await click('button[aria-label="Preview settings"]');
  await click('button[aria-label="Mute preview"]');
  await wait(`${song}?.volume === 0`);
  await click('button[aria-label="Unmute preview"]');
  await wait(`Math.abs(${song}?.volume - ${full}) < 0.03`);
  await click('button.play');
  await click('button.mode');
  await click('button.play');
  await wait("!!document.querySelector('button[aria-label=Pause]')", 40);
  await click('button[aria-label="Preview settings"]');
  await adjust('Preview volume',25);
  await wait("document.querySelector('.monitor .tc').value !== '00:00:00:00'");
  await click('button[aria-label="Preview settings"]');
  await click('button[aria-label=Pause]');

  if (!initiallyExact) {
    await wait("!document.querySelector('button.mode').disabled");
    await click('button.mode');
  }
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
  return { half, full, checks: 'preview scale and reset, live gain, mute, Exact controls, and six-page Back and Next' };
}
