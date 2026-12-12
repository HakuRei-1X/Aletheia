<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { inTauri } from './api';
  import type { Lookup, Source } from './references';

  let { initial, onallow, onclose }: {
    initial: Lookup; onallow: (lookup: Lookup) => void; onclose: () => void;
  } = $props();
  let dialog: HTMLDialogElement;
  let input = $state(untrack(() => initial.input));
  let source = $state<Source>(untrack(() => initial.source === 'link' ? 'link' : 'wiki'));
  let web = $state(false);
  let touched = false;
  let checked = $state(!inTauri);
  const address = $derived.by(() => {
    if (source === 'wiki') return 'en.wikipedia.org';
    if (source === 'web') return 'api.search.brave.com';
    try {
      const url = new URL(input.trim());
      return url.protocol === 'https:' && !url.username && !url.password && !url.port ? url.hostname : '';
    } catch { return ''; }
  });
  const valid = $derived(inTauri && checked && input.trim() && address && (source === 'link' ? input.trim().startsWith('https://') && input.length <= 2048 : !input.includes('://') && input.length <= 180));
  onMount(() => {
    dialog.showModal();
    dialog.querySelector('textarea')?.focus();
    if (inTauri) void invoke<boolean>('has_web_search').then(available => {
      web = available;
      if (available && initial.source === 'web' && !touched) source = 'web';
    }).catch(() => {}).finally(() => checked = true);
  });
</script>

<dialog bind:this={dialog} aria-labelledby="reference-title" onkeydown={(e) => e.stopPropagation()}
  oncancel={(e) => { e.preventDefault(); onclose(); }}>
  <strong id="reference-title">Check a reference</strong>
  <label>Source
    <select bind:value={source} onchange={() => touched = true}>
      <option value="wiki">Wikipedia</option>
      {#if web}<option value="web">Brave Web Search</option>{/if}
      <option value="link">Public HTTPS link</option>
    </select>
  </label>
  <label>{source === 'link' ? 'Page URL' : 'Search terms'}
    <textarea bind:value={input} maxlength={source === 'link' ? 2048 : 180} rows="3" spellcheck="false"
      oninput={() => { touched = true; if (/^https:\/\//i.test(input.trim())) source = 'link'; }}
      placeholder={source === 'link' ? 'https://…' : 'Film editing, color grading…'}></textarea>
  </label>
  {#if !inTauri}
    <p>Open Aletheia on your desktop to check references.</p>
  {:else if address}
    <p>Allow one request to <b>{address}</b> using only the {source === 'link' ? 'URL' : 'search terms'} above? The site sees your IP address. Leave out private details and access tokens.</p>
    <p>Chat history and project files stay here. Results are text excerpts. No edits will run.</p>
  {:else}
    <p>Enter a public HTTPS page without sign-in details.</p>
  {/if}
  {#if !web && source !== 'link' && inTauri}
    <p>Web search needs a Brave Search API key. Wikipedia works without one.</p>
  {/if}
  <div class="actions">
    <button class="ib" onclick={onclose}>Cancel</button>
    <button class="primary" disabled={!valid} onclick={() => onallow({source, input:input.trim()})}>Allow once</button>
  </div>
</dialog>

<style>
  dialog { margin: auto; width: min(430px, 92vw); max-height: 90vh; overflow: auto; padding: 16px 18px; background: #232328; color: var(--text); border: 1px solid var(--hair); border-radius: 12px; box-shadow: 0 24px 70px rgba(0,0,0,.6); }
  dialog::backdrop { background: rgba(8,7,10,.5); }
  strong { font-size: 15px; }
  label { display: grid; gap: 5px; margin: 12px 0; }
  select, textarea { width: 100%; resize: vertical; font: inherit; background: #17171b; color: var(--text); border: 1px solid var(--hair); padding: 7px 8px; border-radius: 6px; }
  p { color: var(--soft); line-height: 1.45; overflow-wrap: anywhere; }
  .actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; margin-top: 12px; }
</style>
