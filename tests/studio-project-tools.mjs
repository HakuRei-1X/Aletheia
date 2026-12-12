// Desktop smoke tests use only the disposable QA data directory and projects.
import assert from 'node:assert/strict';

export async function checkProjectTools({evaluate,wait,click,undo,legacy}) {
  const one = selector => 'document.querySelector(' + JSON.stringify(selector) + ')';
  const tap = async selector => {
    await wait(one(selector) + ' != null', 50);
    await evaluate(one(selector) + '.click()');
  };
  const menu = async label => {
    await tap('.filemenu > button');
    await wait("!!document.querySelector('.filemenu .menu')");
    await click(label);
  };
  const input = async (selector, value, event='input') => evaluate(`(() => {
    const node = ${one(selector)};
    node.value = ${JSON.stringify(value)};
    node.dispatchEvent(new Event('${event}', { bubbles:true }));
  })()`);
  if (legacy) {
    const report = one('dialog[aria-label="Legacy import report"]');
    const message = await wait(report + '?.textContent');
    assert.match(message,/Beach/);
    assert.match(message,/1 captions?/);
    await tap('dialog .actions button');
    await menu('View import report');
    assert.equal(await wait(report + '?.textContent'), message);
    return 'Legacy warning and caption count survived closing and reopening the report';
  }
  await menu('Rename project…');
  await input('dialog form input','New title');
  await tap('dialog button.primary');
  await wait("document.querySelector('.title').textContent.trim() === 'New title'", 40);
  await undo();
  await wait("document.querySelector('.title').textContent.trim() === 'Audio QA'");
  await menu('Deliver');
  await wait("document.querySelector('.pages [aria-current=step]').textContent.trim() === 'Deliver'", 40);
  await tap('.pages .seg button:nth-of-type(2)');
  await menu('Autosaves…');
  const draft = 'dialog form:has(small[title$="qa-draft.json"])';
  const name = draft + ' input';
  await wait(one(name) + '?.disabled === false', 50);
  await input(name,'Renamed draft');
  await tap(draft + ' button[type=submit]');
  await wait(one(draft+' button[type=submit]') + '?.disabled && !' + one(name) + '.disabled');
  await tap('dialog header button');
  await menu('Autosaves…');
  await wait(one(name) + '?.value === "Renamed draft"', 50);
  await tap(draft + ' button[type=button]');
  await wait("!document.querySelector('dialog[open]')");
  await menu('Autosaves…');
  await wait(one(draft + ' button[title]') + '?.disabled === true', 60);
  await tap('dialog header button');
  await click('Inspector');
  const summary = "[...document.querySelectorAll('summary')].find(s=>s.textContent.trim()==='Timed speed')";
  await wait('!!' + summary, 50);
  await evaluate(summary + '.click()');
  await click('Add range at playhead');
  const speed = 'input[aria-label="Speed range 1 speed"]';
  await wait(one(speed) + '?.value', 50);
  await input(speed,'0.43','change');
  await wait(one(speed) + '?.value === "0.43" && !' + one(speed) + '.matches(":disabled")');
  await input('label.choice select','blend','change');
  await wait(one('label.choice select') + '.value==="blend" && !' + one('label.choice select') + '.disabled');
  await tap('button[aria-label="Remove speed range 1"]');
  await wait('!' + one(speed));
  await undo();
  await wait(one(speed) + '?.value==="0.43"', 40);
  await click('Velocity ramp at playhead');
  await wait(one('input[aria-label="Speed range 2 speed"]')+'?.value', 40);
  return 'Project rename, undo, Deliver, recovery rename/reopen/protection, speed edit, frame blend, remove/undo and velocity ramp';
}

// Seed only a disposable test profile with qa-remove.json.
export async function checkRecoveryQuit({evaluate,wait,click}) {
  const file = "document.querySelector('.filemenu > button').click()";
  await evaluate(file);
  await click('Autosaves…');
  const item = "document.querySelector('dialog form:has(small[title$=\"qa-remove.json\"])')";
  await wait('!!' + item);
  await evaluate(item + ".querySelector('button:last-of-type').click()");
  await wait('!!' + item + ".querySelector('button.primary')", 40);
  await click('Keep');
  assert.ok(await evaluate('!!' + item));
  await evaluate(item + ".querySelector('button:last-of-type').click()");
  await wait('!!' + item + ".querySelector('button.primary')", 40);
  await evaluate(item + ".querySelector('button.primary').click()");
  await wait('!' + item, 40);
  await evaluate("document.querySelector('dialog header button').click()");
  await evaluate(file);
  await wait("!!document.querySelector('.filemenu .menu')");
  await evaluate("setTimeout(() => document.querySelector('.filemenu [role=menuitem]:last-child').click(), 50)");
  return 'Kept and removed an isolated autosave and requested File → Quit';
}
