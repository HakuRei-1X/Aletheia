<script lang="ts" module>
  export interface Action { name: string; detail: string; keys?: string; enabled?: boolean; run: () => void }
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import { liquid } from './liquid';
  // Ctrl+K action search, like the current editor's "Search actions".
  let { actions, onclose }: { actions: Action[]; onclose: () => void } = $props();

  let query = $state('');
  let index = $state(0);
  let field = $state<HTMLInputElement>();
  let list = $state<HTMLElement>();

  const matches = $derived.by(() => {
    const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
    return actions.filter((a) => a.enabled !== false)
      .filter((a) => words.every((w) => `${a.name} ${a.detail}`.toLowerCase().includes(w)));
  });

  onMount(() => {
    const opener = document.activeElement;
    const dialog = field?.closest('[role="dialog"]');
    field?.focus();
    return () => {
      if (opener instanceof HTMLElement && opener.isConnected &&
          (document.activeElement === document.body || dialog?.contains(document.activeElement))) {
        opener.focus({ preventScroll: true });
      }
    };
  });
  $effect(() => { void query; index = 0; });
  $effect(() => {
    index = Math.min(index, Math.max(0, matches.length - 1));
    list?.children[index]?.scrollIntoView({ block: 'nearest' });
  });

  function choose(action: Action | undefined) {
    if (!action) return;
    onclose();
    action.run();
  }

  function key(event: KeyboardEvent) {
    event.stopPropagation();
    if (event.isComposing) return;
    if (event.key === 'Escape') { event.preventDefault(); onclose(); }
    else if (event.key === 'Tab') {
      event.preventDefault();
      const result = list?.children[index]?.querySelector('button');
      (event.target === field && result ? result : field)?.focus();
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const move = event.key === 'ArrowDown' ? 1 : -1;
      index = Math.max(0, Math.min(matches.length - 1, index + move));
      if (event.target !== field) list?.children[index]?.querySelector('button')?.focus();
    } else if (event.key === 'Enter' && event.target === field) {
      event.preventDefault();
      choose(matches[index]);
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={onclose}>
  <div class="palette float-surface centered" use:liquid={{ radius: 6, strength: 32, blur: 6 }} role="dialog" aria-modal="true" aria-label="Search actions" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={key}>
    <input bind:this={field} bind:value={query} placeholder="Find a tool or action…" aria-label="Search actions"
      role="combobox" aria-expanded="true" aria-controls="action-results" aria-autocomplete="list"
      aria-activedescendant={matches[index] ? 'action-result-' + index : undefined} />
    <ul bind:this={list} id="action-results" style:--row={index} role="listbox" aria-label="Actions">
      {#each matches as action, i (action.name)}
        <li role="option" id={'action-result-' + i} aria-selected={i === index}>
          <button class:on={i === index} tabindex={i === index ? 0 : -1} onfocus={() => (index = i)}
            onmousemove={() => { if (document.activeElement === field) index = i; }} onclick={() => choose(action)}>
            <span class="name">{action.name}</span>
            <span class="detail">{action.detail}</span>
            {#if action.keys}<kbd>{action.keys}</kbd>{/if}
          </button>
        </li>
      {:else}
        <li class="none">No matching actions</li>
      {/each}
    </ul>
    <div class="hint">↑ ↓ select · Enter run · Esc close</div>
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 20; display: flex; justify-content: center; align-items: flex-start; padding-top: 12vh; background: rgba(8, 7, 10, .45); }
  .palette {
    width: min(560px, calc(100vw - 48px)); border-radius: 6px; overflow: hidden; display: flex; flex-direction: column;
    background: rgba(30, 26, 32, .76); border: 1px solid rgba(255, 255, 255, .14);
    box-shadow: 0 18px 60px rgba(0, 0, 0, .5);
  }
  input { height: 48px; padding: 0 16px; border: 0; border-bottom: 1px solid rgba(255, 255, 255, .08); background: transparent; color: var(--text); font: inherit; font-size: 15px; }
  input:focus { outline: none; }
  input::placeholder { color: var(--muted); }
  ul { position: relative; isolation: isolate; list-style: none; margin: 0; padding: 6px; max-height: min(386px, 50cqh); overflow-y: auto; }
  li button { width: 100%; height: 34px; display: flex; align-items: center; gap: 10px; padding: 0 10px; border: 0; border-radius: 4px; background: transparent; color: var(--soft); text-align: left; }
  ul:has([aria-selected="true"])::before {
    content: ''; pointer-events: none; position: absolute; z-index: -1; inset: 6px 6px auto;
    height: 34px; border-radius: 4px; background: color-mix(in srgb, var(--wine) 76%, transparent);
    transform: translateY(calc(var(--row) * 100%)); transition: transform .108s var(--ease-out);
  }
  ul:hover::before { transition-duration: .055s; }
  li button.on { color: #fff; }
  li button.on :is(.detail,kbd) { color: var(--soft); }
  .name { font-weight: 600; white-space: nowrap; }
  .detail { flex: 1; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  kbd { font: inherit; font-size: 11px; color: var(--muted); padding: 1px 6px; border-radius: 4px; border: 1px solid rgba(255, 255, 255, .12); }
  .none { padding: 12px 10px; color: var(--muted); }
  .hint { padding: 8px 14px; font-size: 11px; color: var(--muted); border-top: 1px solid rgba(255, 255, 255, .06); }
</style>
