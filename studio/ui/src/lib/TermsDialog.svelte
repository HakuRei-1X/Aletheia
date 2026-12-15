<script lang="ts">
  // Shown once per version of the terms, before the editor can be used.
  import { onMount } from 'svelte';
  import { inTauri } from './api';

  let { text, onaccept }: { text: string; onaccept: () => void } = $props();
  let agreed = $state(false);
  let failure = $state('');
  let busy = $state(false);
  let dialog = $state<HTMLDialogElement | null>(null);

  async function call(command: string) {
    if (!inTauri) return;
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke(command);
  }
  async function accept() {
    if (!agreed || busy) return;
    busy = true;
    try { await call('accept_terms'); onaccept(); }
    catch (error) { failure = typeof error === 'string' ? error : error instanceof Error ? error.message : String(error); }
    finally { busy = false; }
  }
  const decline = () => void call('decline_terms');

  onMount(() => { dialog?.showModal(); dialog?.querySelector<HTMLElement>('.terms-text')?.focus(); });
</script>

<dialog bind:this={dialog} class="terms" aria-labelledby="terms-title" oncancel={(event) => event.preventDefault()}>
  <h2 id="terms-title">Terms of Use</h2>
  <p class="lead">Please read and accept these terms to use Aletheia.</p>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <pre class="terms-text" tabindex="0" aria-label="Terms of Use text">{text}</pre>
  <label class="agree"><input type="checkbox" bind:checked={agreed} /> I have read and agree to the Terms of Use</label>
  {#if failure}<p class="fail" role="alert">{failure}</p>{/if}
  <div class="row">
    <button class="no" onclick={decline}>Quit</button>
    <button class="yes" disabled={!agreed || busy} onclick={accept}>Accept and continue</button>
  </div>
</dialog>

<style>
  .terms { width: min(680px, 92vw); max-height: 86vh; padding: 22px 24px; border: 1px solid rgba(255,255,255,.12); border-radius: 14px; background: #18181b; color: var(--text); }
  .terms::backdrop { background: rgba(0,0,0,.6); }
  h2 { margin: 0 0 4px; font-size: 18px; font-weight: 600; }
  .lead { margin: 0 0 12px; color: var(--muted); font-size: 13px; }
  .terms-text { height: 46vh; margin: 0 0 14px; padding: 12px 14px; overflow: auto; white-space: pre-wrap; font: 12.5px/1.55 inherit; border-radius: 10px; background: #101013; border: 1px solid rgba(255,255,255,.08); }
  .terms-text:focus-visible, button:focus-visible, input:focus-visible { outline: 2px solid #e9a2bb; outline-offset: 2px; }
  .agree { display: flex; align-items: center; gap: 10px; font-size: 13px; margin: 0 0 14px; }
  .agree input { width: 18px; height: 18px; accent-color: #6e263d; }
  .fail { color: #f08a8a; font-size: 12.5px; margin: 0 0 10px; }
  .row { display: flex; justify-content: flex-end; gap: 10px; }
  button { min-height: 32px; padding: 0 16px; border-radius: 8px; border: 1px solid rgba(255,255,255,.12); background: #1d1d21; color: var(--text); font: inherit; cursor: pointer; }
  button.yes { background: #6e263d; border-color: #8a3550; }
  button:disabled { opacity: .45; cursor: not-allowed; }
</style>
