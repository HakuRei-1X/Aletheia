// Windows WebView integration test. Run on a disposable open project with
// at least one lyric and Edit active. Pass the function to WebView2 using
// Runtime.evaluate with awaitPromise, or call it from a browser test runner.
export async function checkViewerModes() {
  const query = (selector) => document.querySelector(selector);
  const send = (key, flags = {}) => document.body.dispatchEvent(
    new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...flags })
  );
  const full = () => window.__TAURI_INTERNALS__.invoke('plugin:window|is_fullscreen', { label: 'main' });
  const visible = (selector) => !!query(selector)?.getClientRects().length;
  const wait = async (label, condition) => {
    for (let i = 0; i < 100; i++) {
      if (await condition()) return;
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    throw new Error('Timed out checking ' + label);
  };
  const action = async (name) => {
    send('k', { ctrlKey: true });
    await wait('action search', () => visible('.palette'));
    const button = [...document.querySelectorAll('.palette button')].find(
      (b) => b.querySelector('.name')?.textContent === name
    );
    if (!button) throw new Error('Missing action ' + name);
    button.click();
  };
  const page = (name) => [...document.querySelectorAll('nav.pages button')].find(
    (b) => b.textContent.trim() === name
  ).click();
  if (await full()) throw new Error('Expected a windowed test session');
  await action('Fullscreen viewer');
  await wait('isolated viewer with transport', async () => await full() &&
    visible('.monitor .transport') && !visible('.monitor > .bar') && !visible('.lower') && !visible('.top'));
  send('Escape');
  await wait('windowed editor', async () => !(await full()) && visible('.lower') && visible('.monitor > .bar'));
  send('p', { altKey: true });
  await wait('focus mode', () => visible('.unfocus') && !visible('.lower'));
  await action('Fullscreen viewer');
  await wait('fullscreen inside focus mode', async () => await full() && visible('.previewFull'));
  query('.unfocus').click();
  await wait('restore focus', async () => !(await full()) && visible('.app.focus') && !visible('.previewFull'));
  send('Escape');
  await wait('exit focus', () => visible('.lower'));
  page('Lyrics');
  await wait('lyrics', () => visible('.lyrics .lines li'));
  send('a', { ctrlKey: true });
  await wait('select lyrics', () => !!query('.lyrics li.on'));
  send('F11');
  await wait('whole editor fullscreen', async () => await full() && visible('.lower'));
  send('Escape');
  await wait('fullscreen exit before deselect', async () => !(await full()) && !!query('.lyrics li.on'));
  send('Escape');
  await wait('clear selection', () => !query('.lyrics li.on'));
  page('Edit');
  return 'Viewer fullscreen, focus, F11 and Escape precedence passed';
}
