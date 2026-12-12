// Run inside Studio's WebView on a disposable 6s project with default lane heights,
// one 5s video with sound starting at 1s and one audio track starting at 1s.
export async function checkTimeline() {
  const pause = () => new Promise(resolve => setTimeout(resolve, 60));
  const wait = async (label, condition) => {
    for (let i = 0; i < 90; i++) {
      if (await condition()) { await pause(); return; }
      await pause();
    }
    throw Error('Timed out checking ' + label + '. ' + document.querySelector('.notice')?.textContent);
  };
  const property = async (index, key, kind = 'clip') => {
    const result = await window.__TAURI_INTERNALS__.invoke('inspect', { item: { kind, index } });
    return result?.properties.find(p => p.key === key)?.value;
  };
  const expect = (index, key, value, kind = 'clip') =>
    wait([kind,index,key,value].join(' '), async () => await property(index, key, kind) === value);
  const ctrl = key => document.body.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, ctrlKey: true }));
  const point = (type, at, row = 0, shiftKey = false) => {
    const canvas = document.querySelector('canvas[aria-label^="Timeline"]');
    const rect = canvas.getBoundingClientRect();
    canvas.dispatchEvent(new MouseEvent(type, {
      bubbles: true, cancelable: true, shiftKey,
      clientX: rect.left + (rect.width - 16) * at / 6, clientY: rect.top + 42 + row * 44
    }));
  };
  const menu = async (at, row, label) => {
    point('contextmenu', at, row);
    await wait('open menu', () => document.querySelector('.ctx'));
    const action = [...document.querySelectorAll('.ctx button')].find(b => b.firstChild.textContent.trim() === label);
    if (!action || action.disabled) throw Error('Unavailable menu action ' + label + ' ' + document.querySelector('.ctx').innerText);
    action.click();
    await pause();
  };
  if (await property(0,'timeline_start') !== 1 || await property(0,'source_end') !== 5 ||
      await property(0,'start','audio') !== 1 || await property(1,'track') !== undefined) throw Error('Unexpected fixture');
  point('dblclick', 0.5);
  await expect(0, 'timeline_start', 0);
  await expect(0, 'start', 1, 'audio');
  ctrl('z');
  await expect(0, 'timeline_start', 1);
  point('dblclick', 0.5, 0, true);
  await expect(0, 'start', 0, 'audio');
  ctrl('z');
  await expect(0, 'timeline_start', 1);
  await menu(2, 0, 'Duplicate');
  await expect(1, 'track', 2);
  await menu(2, 1, 'Cut here');
  await expect(2, 'track', 2);
  await expect(0, 'source_end', 5);
  await menu(1.5, 1, 'Join with next clip');
  await expect(2, 'track', undefined);
  await expect(1, 'source_end', 5);
  await menu(2, 1, 'Move to lower video track');
  await expect(1, 'track', 3);
  await menu(2, 2, 'Move to higher video track');
  await expect(1, 'track', 2);
  await menu(2, 1, 'Detach audio');
  await expect(1, 'muted', true);
  await expect(1, 'start', 1, 'audio');
  ctrl('z');
  await expect(1, 'muted', false);
  await expect(1, 'start', undefined, 'audio');
  ctrl('y');
  await expect(1, 'muted', true);
  await menu(2, 1, 'Unmute audio');
  await expect(1, 'muted', false);
  ctrl('c');
  await wait('copy', () => document.body.innerText.includes('Clip copied'));
  ctrl('v');
  await expect(2, 'timeline_start', 0);
  await expect(2, 'track', 2);
  ctrl('d');
  await expect(3, 'track', 3);
  ctrl('z');
  await expect(3, 'track', undefined);
  return 'Passed gap gestures, targeted cut/join, track moves, audio detach, mute, copy, paste, duplicate, undo and redo.';
}
