<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import type { TrackSettings } from './api';
  let { initial, onapply, onclose }: {
    initial: TrackSettings; onapply: (settings: TrackSettings) => Promise<void>; onclose: () => void;
  } = $props();
  const rows = [
    ['Video', 'show_video', 'mute_video'], ['Audio', 'show_audio', 'mute_audio'],
    ['Lyrics', 'show_lyrics'], ['Images', 'show_images'], ['Adjustments', 'show_adjustments'],
  ] as const;
  const sizes = [['Video',112,280], ['Audio',40,96]] as const;
  let dialog: HTMLDialogElement;
  let draft = $state(untrack(() => ({ ...initial, flags: {...initial.flags}, heights:[...initial.heights] })));
  let pending = $state(false);
  let error = $state('');
  onMount(() => { dialog.showModal(); });
  async function apply() {
    if (pending) return;
    pending = true;
    try {
      await onapply($state.snapshot(draft));
      onclose();
    } catch (failure) { error = String(failure); }
    finally { pending = false; }
  }
</script>

<dialog bind:this={dialog} aria-label="Tracks" oncancel={(event) => { event.preventDefault(); if (!pending) onclose(); }}>
  <strong>Tracks</strong>
  <fieldset disabled={pending}>
    <div class="grid">
      <span>Track</span><span>Show</span><span>Mute</span>
      {#each rows as [name, show, mute]}
        <span>{name}</span>
        <input type="checkbox" aria-label={'Show ' + name} bind:checked={draft.flags[show]} />
        {#if mute}<input type="checkbox" aria-label={'Mute ' + name} bind:checked={draft.flags[mute]} />{:else}<span></span>{/if}
      {/each}
    </div>
    <label class="lock"><input type="checkbox" bind:checked={draft.flags.lock_lyrics} /> Lock lyrics</label>
    {#each sizes as [name,min,max], i}
      <label>{name} track height <span>{draft.heights[i]} px</span>
        <input type="range" aria-label={name + ' track height'} {min} {max} step="1" bind:value={draft.heights[i]} />
      </label>
    {/each}
  </fieldset>
  {#if error}<p role="alert">{error}</p>{/if}
  <div class="actions">
    <button class="ib" disabled={pending} onclick={onclose}>Cancel</button>
    <button class="primary" disabled={pending} onclick={apply}>Apply</button>
  </div>
</dialog>

<style>
  dialog { margin: auto; width: min(340px, 92vw); max-height: 86vh; padding: 16px 18px;
    background: #232328; color: var(--text); border: 1px solid rgba(255,255,255,.12);
    border-radius: 12px; box-shadow: 0 24px 70px rgba(0,0,0,.6); }
  dialog::backdrop { background: rgba(8,7,10,.5); }
  strong { font-size: 15px; }
  fieldset { border: 0; padding: 0; margin: 14px 0; display: grid; gap: 12px; }
  .grid { display: grid; grid-template-columns: 1fr 48px 48px; gap: 10px; align-items: center; }
  .grid > :nth-child(-n+3), label span { color: var(--muted); }
  .grid > :not(:nth-child(3n+1)) { justify-self: center; }
  label { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; }
  label span { margin-left: auto; }
  input { accent-color: #c4466e; }
  input[type=range] { width: 100%; }
  .lock { border-top: 1px solid var(--hair); padding-top: 12px; }
  .actions { display: flex; justify-content: flex-end; align-items: center; gap: 8px; }
  p { color: var(--rose); }
</style>
