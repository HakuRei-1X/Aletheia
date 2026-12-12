import assert from 'node:assert/strict';

// Run against a disposable WebView2 profile, with video.json and no reporting host.
export async function checkReferences({ evaluate, wait, until, listViews, connect }) {
  async function send(text) {
    await evaluate(`(() => {
      const field = document.querySelector('#ask');
      field.value = ${JSON.stringify(text)};
      field.dispatchEvent(new Event('input',{bubbles:true}));
      field.form.requestSubmit();
    })()`);
  }
  const button = name => `[...document.querySelectorAll('dialog[open] button')].find(b=>b.textContent.trim()===${JSON.stringify(name)})`;
  const modal = "document.querySelector('dialog[open]')";
  const allow = button('Allow once');
  const cancel = button('Cancel');
  await wait("!!document.querySelector('#ask:enabled')");
  assert.match(await evaluate("window.__TAURI_INTERNALS__.invoke('lookup_reference', {source:'wiki', input:'film editing',allowOnce:false}).catch(String)"),/Approve this lookup/);
  assert.equal(await evaluate("window.__TAURI_INTERNALS__.invoke('report_host')"),null);
  await send('Show me where AI model for Céline is');
  await wait("document.querySelector('aside.celine label.celine-spotlight')?.innerText.includes('Model')");
  assert.equal(await evaluate('!!'+modal),false);
  await evaluate("document.querySelector('button[aria-label=\"Céline settings\"]').click()");
  await wait("!!document.querySelector('#ask:enabled')");
  await send('Make it black and white');
  await wait("!!document.querySelector('.celine .draft .keep:enabled')");
  await evaluate("document.querySelector('.celine .draft .acts button').click()");
  await wait("!!document.querySelector('.celine .draft.on .keep:enabled')");
  await send('Search Wikipedia for film editing');
  await wait(allow + '?.disabled === false');
  assert.equal(await evaluate(modal + ".querySelector('textarea').value"),'film editing');
  assert.equal(await evaluate("document.querySelectorAll('.reference').length"),0);
  await evaluate(cancel + '.click()');
  await wait('!' + modal);
  assert.equal(await evaluate("document.querySelector('#ask').value"), 'Search Wikipedia for film editing');
  assert.equal(await evaluate("document.querySelectorAll('.reference').length"),0);
  await send('Search Wikipedia for film editing');
  await wait(allow + '?.disabled === false');
  await evaluate(allow + '.click()');
  await wait("document.querySelector('.reference')?.innerText.includes('Film editing')");
  await wait("!!document.querySelector('.draft.on .keep:enabled')");
  await evaluate("document.querySelector('.reference .spoken').click()");
  await wait(allow + '?.disabled === false');
  assert.match(await evaluate(modal + ".querySelector('textarea').value"),/^https:\/\/en.wikipedia.org\/wiki\//);
  await evaluate(cancel + '.click()');
  await evaluate("document.querySelector('.draft.on .keep').click()");
  await wait("!!document.querySelector('.draft .done')");
  await send('Check https://example.org/');
  await wait(allow + '?.disabled === false');
  await evaluate(allow + '.click()');
  await wait("[...document.querySelectorAll('.reference')].some(e=>e.innerText.includes('Example Domain'))");
  assert.equal(await evaluate("document.querySelector('.draft .acts button')?.innerText"),'Undo');
  await evaluate("document.querySelector('.draft .acts button').click()");
  await wait("document.querySelector('.celine .body').textContent.includes('Undone.')");
  await send('https://127.0.0.1/');
  await wait(allow + '?.disabled === false');
  await evaluate(allow + '.click()');
  await wait("document.querySelector('.celine .msg.error')?.innerText.includes('public HTTPS')");
  const report = "document.querySelector('.draft').previousElementSibling.querySelector('button[aria-label=\"Report AI behavior\"]')";
  await evaluate(report + '.click()');
  await wait(button('Copy report') + ' !== undefined');
  assert.equal(await evaluate("!!" + button('Send report')), false);
  assert.equal(await evaluate(modal + ".querySelector('textarea[readonly]').value"),'Sl-Envy Studio 0.9.46 · Céline safety report\nHarmful response · Draft');
  // Avoid changing the tester's real clipboard.
  await evaluate(`(() => {
    Object.defineProperty(navigator,'clipboard',{configurable:true,value:{writeText:async value=>window.checkedReport=value}});
    const note = document.querySelector('dialog[open] textarea:not([readonly])');
    note.value='Synthetic test';
    note.dispatchEvent(new Event('input',{bubbles:true}));
  })()`);
  await evaluate(button('Copy report')+'.click()');
  await wait("window.checkedReport?.endsWith('Synthetic test')");
  assert.equal(await evaluate('window.checkedReport'), await evaluate(modal + ".querySelector('textarea[readonly]').value"));
  await evaluate(button('Close')+'.click()');
  await evaluate("document.querySelector('button[aria-label=\"Open Céline in her own window\"]').click()");
  const popped = await until(async () => (await listViews()).find(view => /[?&]celine\b/.test(view.url)), 'No pop-out');
  const mirror = await connect(popped);
  try {
    await until(()=>mirror.evaluate("document.querySelector('.reference')?.innerText.includes('Film editing')"),'Missing cited source');
    await mirror.evaluate(report + '.click()');
    await until(()=>mirror.evaluate("!!"+button('Copy report')), 'Missing pop-out report');
    await mirror.evaluate(button('Close')+'.click()');
    await mirror.evaluate("document.querySelector('button[aria-label=\"Check a reference\"]').click()");
    await until(()=>mirror.evaluate('!!'+cancel),'Missing pop-out consent');
    await mirror.evaluate(cancel+'.click()');
    assert.equal(await mirror.evaluate("document.querySelector('.celine header').scrollWidth <= document.querySelector('.celine header').clientWidth"),true);
  } finally {mirror.socket.close();}
  console.log('Checked one-shot consent, cancel, live Wikipedia, public link, blocked local link, preview, keep, undo, reviewed report, copy and pop-out.');
}
