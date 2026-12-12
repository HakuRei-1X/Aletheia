<script lang="ts">
  import { onMount } from 'svelte';
  let { count, hasProject, onchoose, onclose }: {
    count: number; hasProject: boolean; onchoose: (replace: boolean) => Promise<void>; onclose: () => void;
  } = $props();
  let dialog: HTMLDialogElement;
  let pending = $state(false);
  let error = $state('');
  onMount(() => dialog.showModal());
  async function choose(replace: boolean) {
    if (pending) return;
    pending = true;
    try { await onchoose(replace); onclose(); }
    catch (reason) { error = String(reason); }
    finally { pending = false; }
  }
</script>
<dialog bind:this={dialog} aria-label="Open video" oncancel={event => { event.preventDefault(); if (!pending) onclose(); }}>
  <strong>Open video</strong>
  <p>{count} video {count === 1 ? 'file' : 'files'} selected</p>
  {#if error}<p role="alert">{error}</p>{/if}
  <div>
    <button class="primary" disabled={pending} onclick={() => choose(true)}>New project from video</button>
    {#if hasProject}<button class="ib" disabled={pending} onclick={() => choose(false)}>Add to current</button>{/if}
    <button class="ib" disabled={pending} onclick={onclose}>Cancel</button>
  </div>
</dialog>
<style>
  dialog { margin: auto; max-width: 92vw; padding: 16px 18px; background: #232328; color: var(--text); border: 1px solid var(--hair); border-radius: 12px; }
  dialog::backdrop { background: rgba(8,7,10,.5); }
  div { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  p { color: var(--muted); overflow-wrap: anywhere; }
  p[role=alert] { color: var(--rose); max-width: 48ch; }
</style>
