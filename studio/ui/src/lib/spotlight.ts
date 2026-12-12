/** Finds a visible Studio control by its native accessible label or text. */
const compact = (text: string) => text.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim();
const choices = 'button, summary, label, h2, h3, h4, strong, [aria-label]';

// Keyboard hints, numeric readouts and option lists are not part of the name.
// Preserve text after a leading checkbox and the separate palette action name.
function names(element: HTMLElement) {
  const ownText = Array.from(element.childNodes)
    .filter(node => node.nodeType === Node.TEXT_NODE).map(node => node.textContent).join(' ');
  const label = element.querySelector(':scope > .name, :scope > span:not(.val, .check, .num, .detail)')?.textContent;
  return [element.getAttribute('aria-label'), ownText, label, element.title, element.textContent]
    .flatMap(value => value ? [compact(value)] : []);
}

export function findStudioControl(root: ParentNode, title: string, selector = choices): HTMLElement | undefined {
  const query = compact(title);
  if (!query) return undefined;
  let exact: HTMLElement | undefined;
  let prefix: HTMLElement | undefined;
  for (const el of root.querySelectorAll<HTMLElement>(selector)) {
    if (!el.getClientRects().length || el.matches('.sr, [aria-hidden=true]')) continue;
    const labels = names(el);
    if (labels.includes(query)) {
      if (el.matches('label, button, summary, input, select, canvas')) return el;
      exact ??= el;
    } else if (!prefix && labels.some(name => name.startsWith(query + ' '))) {
      prefix = el;
    }
  }
  return exact ?? prefix;
}

export function waitForStudioControl(root: ParentNode, title: string, selector?: string): Promise<HTMLElement | undefined> {
  const found = findStudioControl(root, title, selector);
  if (found) return Promise.resolve(found);
  return new Promise((resolve) => {
    const observer = new MutationObserver(() => {
      const control = findStudioControl(root, title, selector);
      if (control) done(control);
    });
    const timeout = setTimeout(() => done(undefined), 900);
    function done(control: HTMLElement | undefined) {
      observer.disconnect();
      clearTimeout(timeout);
      resolve(control);
    }
    observer.observe(root, { childList: true, subtree: true, attributes: true, characterData: true });
  });
}

let outlined: HTMLElement | undefined;
let clear: ReturnType<typeof setTimeout> | undefined;

export function highlightStudioControl(control: HTMLElement) {
  clearTimeout(clear);
  outlined?.classList.remove('celine-spotlight');
  outlined = control;
  control.classList.add('celine-spotlight');
  control.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: 'instant' });
  clear = setTimeout(() => {
    control.classList.remove('celine-spotlight');
    if (outlined === control) outlined = undefined;
  }, 2600);
}
