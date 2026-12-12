<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import type { LegacyImportReport } from './api';

  let { report, name, onrename, onclose }: {
    report?: LegacyImportReport; name?: string; onrename?: (name: string) => Promise<boolean>; onclose: () => void;
  } = $props();
  let dialog: HTMLDialogElement;
  let label = $state(untrack(() => name ?? ''));
  let pending = $state(false);

  onMount(() => {
    dialog.showModal();
    dialog.querySelector('input')?.select();
  });

  async function rename(event: SubmitEvent) {
    event.preventDefault();
    if (!onrename || pending || !label.trim()) return;
    pending = true;
    try { if (await onrename(label.trim())) onclose(); }
    finally { pending = false; }
  }
</script>

<dialog bind:this={dialog} aria-label={report ? 'Legacy import report' : 'Rename project'}
  oncancel={(event) => { event.preventDefault(); if (!pending) onclose(); }}>
  {#if report}
    <strong>Legacy import report</strong>
    <div class="summary"><b>{report.archive}</b><span>{report.clips} video clips · {report.captions} captions</span></div>
    {#if report.notices.length}
      <ul>{#each report.notices as notice}<li>{notice}</li>{/each}</ul>
    {:else}
      <p>No conversion warnings were reported.</p>
    {/if}
    {#if report.media_directory}
      <p>Keep the extracted media here when saving the converted project.</p>
      <p class="path">{report.media_directory}</p>
    {/if}
    <div class="actions"><button class="ib" onclick={onclose}>Close</button></div>
  {:else}
    <strong>Rename project</strong>
    <form onsubmit={rename}>
      <label>Project name <input bind:value={label} maxlength="120" required disabled={pending} /></label>
      <div class="actions">
        <button class="ib" type="button" disabled={pending} onclick={onclose}>Cancel</button>
        <button class="primary" type="submit" disabled={pending || !label.trim() || label.trim() === name}>Apply</button>
      </div>
    </form>
  {/if}
</dialog>

<style>
  dialog { margin: auto; width: min(450px, 92vw); max-height: 86vh; padding: 16px 18px; background: #232328; color: var(--text);
    border: 1px solid rgba(255,255,255,.12); border-radius: 12px; box-shadow: 0 24px 70px rgba(0,0,0,.6); }
  dialog::backdrop { background: rgba(8,7,10,.5); }
  strong { font-size: 15px; }
  .summary, label { display: grid; gap: 5px; margin: 12px 0; }
  .summary b, .path { overflow-wrap: anywhere; }
  .summary span, .path { color: var(--muted); }
  ul { padding-left: 20px; }
  p, li { line-height: 1.45; }
  input { background: #17171b; color: var(--text); border: 1px solid var(--hair); padding: 7px 8px; border-radius: 6px; font: inherit; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; }
</style>
