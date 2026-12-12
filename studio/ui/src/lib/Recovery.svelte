<script lang="ts">
  import { onMount } from 'svelte';
  import { ago, autosaves, renameAutosave, removeAutosave, type Draft } from './api';

  let { onopen, onclose, onupdate }: {
    onopen: (path: string) => Promise<void>; onclose: () => void; onupdate: (entries: Draft[]) => void;
  } = $props();
  let dialog: HTMLDialogElement;
  let entries = $state<Draft[]>([]);
  let labels = $state<Record<string, string>>({});
  let query = $state('');
  let sort = $state('newest');
  let pending = $state(false);
  let error = $state('');
  let removing = $state('');
  const visible = $derived(entries.filter(entry =>
    (entry.name + ' ' + entry.file_name).toLowerCase().includes(query.trim().toLowerCase())
  ).sort((a, b) => {
    if (sort === 'name') return a.name.localeCompare(b.name);
    return sort === 'oldest' ? a.modified - b.modified : b.modified - a.modified;
  }));

  onMount(() => {
    dialog.showModal();
    void load(autosaves);
  });

  async function load(action: () => Promise<Draft[]>) {
    pending = true;
    error = '';
    try {
      const next = await action();
      entries = next;
      labels = Object.fromEntries(next.map(entry => [entry.path, entry.name]));
      onupdate(next);
    } catch (failure) {
      error = String(failure);
    } finally { pending = false; }
  }

  async function openDraft(path: string) {
    pending = true;
    error = '';
    try {
      await onopen(path);
      onclose();
    } catch (failure) {
      error = String(failure);
    } finally { pending = false; }
  }

  function remove(path: string) {
    removing = '';
    void load(() => removeAutosave(path));
  }
</script>

<dialog bind:this={dialog} aria-label="Autosaves" oncancel={(event) => { event.preventDefault(); if (!pending) onclose(); }}>
  <header><strong>Autosaves</strong><button class="ib" disabled={pending} onclick={onclose}>Close</button></header>
  <div class="controls">
    <input type="search" placeholder="Search drafts" aria-label="Search drafts" bind:value={query} />
    <select aria-label="Sort drafts" bind:value={sort}>
      <option value="newest">Newest first</option><option value="oldest">Oldest first</option><option value="name">Name</option>
    </select>
    <button class="ib" disabled={pending} onclick={() => load(autosaves)}>Refresh</button>
  </div>
  {#if error}<p role="alert">{error}</p>{/if}
  <div class="entries" aria-busy={pending}>
    {#if !visible.length && !error}
      <p class="muted">{pending ? 'Loading drafts…' : query ? 'No matching drafts.' : 'No autosaves yet.'}</p>
    {/if}
    {#each visible as entry (entry.path)}
      <form onsubmit={(event) => { event.preventDefault(); void load(() => renameAutosave(entry.path, labels[entry.path])); }}>
        <input aria-label="Draft label" bind:value={labels[entry.path]} disabled={pending} placeholder="Project name" />
        <small title={entry.path}>{ago(entry.modified)} · {(entry.bytes / 1024).toFixed(1)} KB · {entry.file_name}{entry.active ? ' · Current project' : ''}</small>
        <div class="controls">
          <button class="ib" type="button" disabled={pending} onclick={() => openDraft(entry.path)}>Open</button>
          <button class="ib" type="submit" disabled={pending || labels[entry.path] === entry.name}>Save name</button>
          <button class="ib" type="button" disabled={pending || entry.active}
            title={entry.active ? 'Save or close this project first.' : undefined} onclick={() => removing = entry.path}>Remove…</button>
        </div>
        {#if removing === entry.path}
          <p>Remove this recovery draft?</p>
          <div class="controls">
            <button class="primary" type="button" disabled={pending} onclick={() => remove(entry.path)}>Remove draft</button>
            <button class="ib" type="button" onclick={() => removing = ''}>Keep</button>
          </div>
        {/if}
      </form>
    {/each}
  </div>
</dialog>

<style>
  dialog { margin: auto; width: min(510px, 92vw); max-height: 86vh; padding: 16px 18px; background: #232328; color: var(--text);
    border: 1px solid rgba(255,255,255,.12); border-radius: 12px; box-shadow: 0 24px 70px rgba(0,0,0,.6); }
  dialog::backdrop { background: rgba(8,7,10,.5); }
  header { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; }
  strong { font-size: 15px; }
  .controls { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; }
  input, select { background: #17171b; color: var(--text); border: 1px solid var(--hair); padding: 6px 8px; border-radius: 6px; font: inherit; }
  input[type=search] { flex: 1; min-width: 8ch; }
  .entries { display: grid; gap: 8px; padding-top: 12px; }
  form { display: grid; gap: 6px; padding: 10px; border: 1px solid var(--hair); border-radius: 8px; }
  small, .muted { color: var(--muted); overflow-wrap: anywhere; }
  p { margin: 0; }
  p[role=alert] { color: var(--rose); margin-top: 10px; }
</style>
