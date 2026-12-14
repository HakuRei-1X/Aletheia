<script lang="ts">
  import { onMount } from 'svelte';

  let { onclose }: { onclose: () => void } = $props();
  let closeButton: HTMLButtonElement;
  const shortcuts = [
    ['Space', 'Play or pause'], ['J / K / L', 'Step back, pause or play'],
    ['← / →', 'Seek by the configured step'], ['Shift+← / →', 'Seek one second'],
    [', / .', 'Previous or next frame'], ['Home / End', 'Go to start or export end'],
    ['Ctrl+C / V', 'Copy clip / paste at playhead'], ['Ctrl+D', 'Duplicate clip, audio or bars'],
    ['Double-click gap', 'Close video gap · Shift includes other layers'],
    ['A / B', 'Select or Blade'], ['S / Ctrl+B', 'Split at the playhead'],
    ['N', 'Toggle snapping'], ['Alt+drag', 'Bypass snapping'],
    ['Ctrl+wheel / + / −', 'Zoom timeline'], ['0', 'Fit timeline'], ['I', 'Show or hide Inspector'],
    ['Delete / Backspace', 'Delete selection'], ['Ctrl+A', 'Select lyrics · visible lines on Lyrics'],
    ['Ctrl+Z / Ctrl+Y', 'Undo or redo'], ['Ctrl+Shift+Z', 'Redo'],
    ['Ctrl+N / O / I', 'New, open or import'], ['Ctrl+S / Ctrl+Shift+S', 'Save or Save As'],
    ['Ctrl+,', 'Preferences'], ['Ctrl+K', 'Search actions'],
    ['Alt+P', 'Focus viewer'], ['F11', 'Fullscreen'], ['Esc', 'Stop playback or dismiss the active panel'], ['?', 'Keyboard shortcuts'],
  ];
  onMount(() => {
    const previous = document.activeElement;
    closeButton.focus();
    return () => { if (previous instanceof HTMLElement && previous.isConnected) previous.focus(); };
  });
</script>

<div class="scrim" role="presentation" onclick={(event) => { if (event.target === event.currentTarget) onclose(); }}>
  <div class="sheet" role="dialog" aria-modal="true" aria-label="Keyboard shortcuts" tabindex="-1"
    onkeydown={(event) => {
      if (event.key === 'Tab') {
        event.preventDefault();
        closeButton.focus({ preventScroll: true });
      }
    }}>
    <div class="head">
      <strong>Keyboard shortcuts</strong>
      <button class="ib" bind:this={closeButton} onclick={onclose} aria-label="Close shortcuts">✕</button>
    </div>
    <dl>
      {#each shortcuts as [keys, action] (keys)}
        <dt><kbd>{keys}</kbd></dt><dd>{action}</dd>
      {/each}
    </dl>
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 30; display: grid; place-items: center; background: rgba(8, 7, 10, .5); }
  .sheet { width: min(500px, calc(100vw - 40px)); max-height: 85vh; overflow-y: auto; padding: 14px 18px; border-radius: 12px;
    background: #232328; border: 1px solid var(--hair); box-shadow: 0 24px 70px rgba(0, 0, 0, .6); }
  .head { position: sticky; top: 0; display: flex; align-items: center; justify-content: space-between; background: #232328; }
  .head strong { font-size: 15px; }
  dl { display: grid; grid-template-columns: minmax(9rem, 1fr) 2fr; gap: 8px 14px; color: var(--soft); }
  dt, dd { margin: 0; }
  kbd { color: var(--rose); font: inherit; }
</style>
