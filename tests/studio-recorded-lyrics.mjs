// Windows QA only. Run in an isolated Studio WebView on a disposable project
// whose main song contains the expected spoken phrase and whose first cue
// contains "First line". This checks the actual chat shortcut and Keep/Undo.
export async function checkRecordedLyrics(expected = 'blue bird') {
  const api = window.__TAURI_INTERNALS__;
  const query = (selector) => document.querySelector(selector);
  const wait = async (label, read) => {
    for (let i = 0; i < 600; i++) {
      if (await read()) return;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
    throw Error('Timed out checking ' + label + ' ' + query('.celine .body')?.textContent);
  };
  const firstCue = async () => {
    const info = await api.invoke('inspect', {item: {kind: 'lyric', index: 0}});
    return info?.properties.find(p => p.key === 'text')?.value;
  };
  if (await firstCue() !== 'First line') throw Error('Expected the disposable transcription fixture');
  const steps = [];
  const callback = api.transformCallback(({payload}) => steps.push(payload));
  const id = await api.invoke('plugin:event|listen', { event:'celine-step', target:{kind:'Any'}, handler:callback });
  try {
    if (!query('.chips')?.hidden) throw Error('Suggestions must start closed');
    query('button[aria-label="Prompt suggestions"]').click();
    await wait('suggestions opened', () => !query('.chips').hidden);
    const chip = [...document.querySelectorAll('.celine .chips button')].find(
      b => b.textContent.trim() === 'Write the lyrics from my music');
    if (!chip) throw Error('Missing music shortcut');
    chip.click();
    await wait('recorded draft', () => query('.celine .draft .keep'));
    if (!query('.chips').hidden) throw Error('Suggestions stayed open');
    const draft = query('.celine .draft').textContent.toLowerCase();
    if (!steps.some(s => /whisper/i.test(s)) || steps.some(s => /asking .*model|asking .*server/i.test(s)) ||
        !draft.includes(expected) || draft.includes('original lyrics') || !/\d+\.\d+s/.test(draft)) {
      throw Error('Draft was not a timed transcription. ' + JSON.stringify({steps,draft}));
    }
    if (await firstCue() !== 'First line') throw Error('Draft changed the timeline before Keep');
    query('.celine .draft .keep').click();
    await wait('Keep', async () => !!query('.celine .done') && await firstCue() !== 'First line');
    const cues = [];
    for (let index = 0; index < 30; index++) {
      const info = await api.invoke('inspect', {item: {kind: 'lyric', index}});
      if (!info) break;
      const values = Object.fromEntries(info.properties.map(p => [p.key,p.value]));
      if (values.start < 0 || values.end <= values.start || values.end > 9.88) throw Error('Invalid timing');
      cues.push(values.text);
    }
    if (!cues.join(' ').toLowerCase().includes(expected)) throw Error('Kept words differ from recording');
    query('header button[aria-label="Undo"]').click();
    await wait('Undo', async () => await firstCue() === 'First line');
    return { steps, cues };
  } finally {
    await api.invoke('plugin:event|unlisten', { event:'celine-step', eventId:id });
  }
}
