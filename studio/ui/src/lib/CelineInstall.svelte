<script lang="ts">
  // Shown in place of Céline's AI while her model is not downloaded. The
  // installer leaves it out; it downloads once and is checked by SHA-256.
  import { onMount } from 'svelte';
  import { cancelWhisperDownload, downloadCelineModel, onCelineDownload, type AiStatus, type WhisperDownload } from './api';

  let { bytes, ondone, compact = false }: { bytes: number; ondone: (status: AiStatus) => void; compact?: boolean } = $props();
  let fetching = $state<WhisperDownload | null>(null);
  let error = $state('');
  const size = (n: number) => n >= 1e9 ? `${(n / 1e9).toFixed(1)} GB` : `${Math.round(n / 1e6)} MB`;

  onMount(() => onCelineDownload((progress) => {
    if (progress.id !== 'celine') return;
    if (progress.stage === 'download' || progress.stage === 'verify') {
      error = '';
      fetching = progress;
    } else {
      fetching = null;
      if (progress.stage === 'error' || progress.stage === 'cancelled') {
        error = progress.error ?? (progress.stage === 'cancelled' ? 'Download cancelled.' : 'The download failed.');
      } else {
        error = '';
      }
    }
  }));

  async function start() {
    error = '';
    fetching = { id: 'celine', done: 0, total: bytes, stage: 'download' };
    try {
      ondone(await downloadCelineModel());
      fetching = null;
    } catch (e) {
      fetching = null;
      error = String(e);
    }
  }
</script>

<div class="install" class:compact role="status">
  <strong>Céline AI isn't installed</strong>
  {#if !compact}<p>Download her model once ({size(bytes)}) so Céline can plan edits for you. Direct edits like “split at 2s” or “make captions bold” still work without it.</p>{/if}
  {#if fetching}
    <div class="bar" aria-label="Download progress"><i style:width="{Math.min(100, fetching.done / Math.max(1, fetching.total) * 100)}%"></i></div>
    <div class="row">
      <span>{fetching.stage === 'verify' ? 'Checking the file…' : `${size(fetching.done)} of ${size(fetching.total)}`}</span>
      {#if fetching.stage === 'download'}<button class="ib" onclick={() => cancelWhisperDownload()}>Cancel</button>{/if}
    </div>
  {:else}
    <button class="get" onclick={start}>Download Céline AI ({size(bytes)})</button>
  {/if}
  {#if error}<small class="error">{error}</small>{/if}
</div>

<style>
  .install { display: flex; flex-direction: column; gap: 8px; padding: 12px; border-radius: 10px; font-size: 12px;
    background: rgba(233,162,187,.08); border: 1px solid rgba(233,162,187,.25); }
  .install strong { font-size: 13px; }
  .install p { margin: 0; line-height: 1.5; opacity: .85; }
  .get { align-self: flex-start; height: 28px; padding: 0 12px; border-radius: 8px; border: 0; color: #fff; background: var(--wine); font-weight: 600; }
  .bar { height: 4px; border-radius: 2px; background: rgba(255,255,255,.1); overflow: hidden; }
  .bar i { display: block; height: 100%; background: var(--wine); transition: width .25s; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 8px; opacity: .85; }
  .error { color: var(--rose); line-height: 1.4; }
</style>
