import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';

export async function checkStop({ evaluate, until, listViews, connect, runtime }) {
  const invoke = (cmd, args = {}) => evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)},${JSON.stringify(args)})`);
  const { prefs } = await invoke('ai_settings');
  const settings = await invoke('set_ai_settings', { prefs: { ...prefs, ai_provider: 0, ai_assistant_dir: runtime } });
  assert.equal(settings.found, runtime);
  const before = await invoke('native_plan');
  const send = (view, text) => view(`(() => {
    const field = document.querySelector('#ask');
    field.value = ${JSON.stringify(text)};
    field.dispatchEvent(new Event('input', {bubbles:true}));
    field.form.requestSubmit();
  })()`);
  const processes = () => execFileSync('powershell.exe', ['-NoProfile', '-Command',
    '(Get-Process -Name llama-completion -ErrorAction SilentlyContinue).Id; exit 0'],
    { windowsHide: true, encoding: 'utf8' }).trim().split(/\s+/).filter(Boolean);
  const stop = async (view, count) => {
    const prior = processes();
    await send(view, 'AI: Explain in great detail how every tool in this editor works');
    await until(() => view(`document.querySelector('.celine .step.live')?.textContent.includes('Asking my local model')`), 'No local model progress');
    // A one-shot runtime starts its own process. A resident llama-server stays loaded, so only a Stop acknowledgement is required.
    const pid = await until(() => processes().find(id => !prior.includes(id)), 'No live inference process', 3).catch(() => null);
    const start = Date.now();
    await view(`document.querySelector('button[aria-label="Stop Céline"]').click()`);
    await until(() => view(`document.querySelector('.celine .body').textContent.split('Stopped.').length === ${count+1}
      && !!document.querySelector('button[aria-label="Send"]')`), 'No stop acknowledgement');
    const elapsed = Date.now() - start;
    if (pid) assert.ok(!processes().includes(pid));
    assert.equal(await view("document.querySelectorAll('.celine .draft').length"), 0);
    console.log('Stopped local inference in', elapsed, 'ms');
  };
  await stop(evaluate, 1);
  await evaluate(`document.querySelector('button[aria-label="Open Céline in her own window"]').click()`);
  const popped = await until(async () => (await listViews()).find(view => /[?&]celine\b/.test(view.url)), 'No pop-out');
  const mirror = await connect(popped);
  try {
    await until(() => mirror.evaluate("document.querySelector('.celine .body')?.textContent.includes('Stopped.')"), 'No history');
    await stop(mirror.evaluate, 2);
    await send(mirror.evaluate, 'How long is clip 1?');
    await until(() => mirror.evaluate("document.querySelector('.celine .body')?.textContent.includes('runs 5.00 s')"), 'Restart failed');
    assert.deepEqual(await invoke('native_plan'), before);
  } finally { mirror.socket.close(); }
}
