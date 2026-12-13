// Follow the selected control even if the group wraps, changes via
// Céline or resizes. The buttons themselves never move during selection.
export function trackChoice(group: HTMLElement) {
  function measure() {
    const selected = group.querySelector<HTMLButtonElement>('button[aria-pressed=true]');
    if (!selected || !selected.offsetWidth) {
      group.classList.remove('track-choice');
      return;
    }
    group.classList.add('track-choice');
    group.style.setProperty('--choice-x', selected.offsetLeft + 'px');
    group.style.setProperty('--choice-y', selected.offsetTop + 'px');
    group.style.setProperty('--choice-width', selected.offsetWidth + 'px');
    group.style.setProperty('--choice-height', selected.offsetHeight + 'px');
  }
  const selection = new MutationObserver(measure);
  selection.observe(group, {subtree:true, childList:true, attributeFilter:['aria-pressed']});
  const size = new ResizeObserver(measure);
  size.observe(group);
  measure();
  return {
    destroy() {
      selection.disconnect();
      size.disconnect();
    }
  };
}
