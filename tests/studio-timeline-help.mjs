// Run against a disposable project with video and lyrics and Céline docked.
export async function checkTimelineHelp({ evaluate, wait }) {
  async function ask(feature) {
    await evaluate("if (!document.querySelector('#ask')) document.querySelector('button.celine-toggle').click()");
    await wait("!!document.querySelector('#ask') && !document.querySelector('#ask').disabled", 50);
    await evaluate(`(() => {
      const input = document.querySelector('#ask');
      input.value = ${JSON.stringify('Show me where ' + feature + ' is')};
      input.dispatchEvent(new Event('input', {bubbles:true}));
      input.form.requestSubmit();
    })()`);
  }
  for (const [feature, selector, text] of [
    ['Correct lyric timing', '.lyrics details[open] label.celine-spotlight', 'Shift (s)'],
    ['Select all lyrics', '.lyrics button.celine-spotlight', 'Select visible'],
    ['Follow playhead', '.ruler-tools button.celine-spotlight', 'Follow'],
    ['Tracks', '.toolsmenu button.celine-spotlight', 'Track settings'],
    ['Preview volume', 'button[aria-label="Preview settings"].celine-spotlight', '⌄'],
    ['Timed speed', '.inspector summary.celine-spotlight', 'Timed speed'],
    ['Local slow motion', '.inspector details[open] button.celine-spotlight', 'Add range at playhead'],
    ['Velocity ramp', '.inspector details[open] button.celine-spotlight', 'Velocity ramp at playhead'],
    ['Source range', 'aside[aria-label="Inspector"] label.celine-spotlight', 'Source in'],
  ]) {
    await ask(feature);
    await wait('document.querySelector(' + JSON.stringify(selector) + ')?.textContent.includes(' + JSON.stringify(text) + ')', 50);
    if (feature === 'Tracks') await evaluate("document.body.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))");
  }
  return 'Céline highlighted lyric timing, selection, Follow, track settings, preview volume, timed speed, slow motion, velocity ramp and source range.';
}
