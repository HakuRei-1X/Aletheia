<script lang="ts">
  // Never installs by itself. A newer Aletheia on GitHub opens this card and
  // lights the download arrow in the title bar, which reopens it after Later.
  // Update downloads and checks the installer; Restart and install runs it.
  import { onMount } from 'svelte';
  import {
    cancelUpdateDownload, checkUpdate, downloadUpdate, installUpdate, onUpdateProgress, openReleasePage,
    type Release, type UpdateProgress,
  } from './api';

  let { onfound }: { onfound?: (release: Release) => void } = $props();
  let release = $state<Release | null>(null);
  let open = $state(false);
  let progress = $state<UpdateProgress | null>(null);
  let ready = $state(false);
  let busy = $state(false);
  let error = $state('');

  /** Opens the card for a release (from the arrow or Check for updates). */
  export function show(found: Release) {
    if (release?.version !== found.version) { ready = false; error = ''; progress = null; }
    release = found; open = true; onfound?.(found);
  }

  // A newer version always opens the card the first time it is seen in this run.
  // Later closes it, and the arrow stays until the update is installed.
  function found(next: Release) {
    const fresh = release?.version !== next.version;
    if (fresh) { ready = false; error = ''; progress = null; open = true; }
    release = next;
    onfound?.(next);
  }
  function look() { void checkUpdate(false).then((next) => { if (next) found(next); }).catch(() => {}); }

  onMount(() => {
    const stop = onUpdateProgress((next) => { if (busy) progress = next; });
    // Startup work first, then every launch, and again every six hours while open.
    const timer = setTimeout(look, 8000);
    const again = setInterval(look, 6 * 60 * 60 * 1000);
    return () => { stop(); clearTimeout(timer); clearInterval(again); };
  });

  const size = (bytes: number) => bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.round(bytes / 1e6)} MB`;

  async function update() {
    if (!release) return;
    if (!release.installable) { void openReleasePage(); return; }
    busy = true; error = ''; progress = { done: 0, total: release.bytes, stage: 'download' };
    try { await downloadUpdate(); ready = true; }
    catch (failure) { error = String(failure); }
    finally { busy = false; progress = null; }
  }

  async function restart() {
    busy = true; error = '';
    try { await installUpdate(); }
    catch (failure) { error = String(failure); busy = false; }
  }

  // Closes the card; the arrow stays until the update is installed.
  function later() { open = false; }
</script>

{#if release && open}
  <div class="update glass" role="dialog" aria-label="Update available">
    <strong>Aletheia {release.version} is available</strong>
    {#if ready}
      <p>Downloaded and checked. Aletheia will save a recovery copy of your project, close, install the update and open again.</p>
    {:else if progress}
      <p>{progress.stage === 'verify' ? 'Checking the download…' : `Downloading… ${Math.floor(100 * progress.done / Math.max(1, progress.total))}% of ${size(progress.total)}`}</p>
      <div class="bar"><i style:width={`${Math.min(100, 100 * progress.done / Math.max(1, progress.total))}%`}></i></div>
    {:else if release.installable}
      <p>Download the update ({size(release.bytes)}). You can keep editing while it downloads.</p>
    {:else}
      <p>This copy runs without the installer, so get the new version from GitHub.</p>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <div class="actions">
      {#if ready}
        <button class="primary" onclick={restart} disabled={busy}>Restart and install</button>
      {:else if progress}
        <button class="ib" onclick={() => cancelUpdateDownload()}>Cancel</button>
      {:else}
        <button class="primary" onclick={update}>{release.installable ? 'Update' : 'Open download page'}</button>
      {/if}
      <button class="ib" onclick={() => openReleasePage()}>What's new</button>
      <button class="ib" onclick={later}>{progress ? 'Hide' : 'Later'}</button>
    </div>
  </div>
{/if}

<style>
  .update { position: fixed; right: 18px; top: 52px; z-index: 60; width: 320px; padding: 14px; border-radius: 10px;
    display: grid; gap: 8px; box-shadow: 0 10px 34px rgba(0, 0, 0, .45); animation: enter .16s var(--ease-out); }
  p { margin: 0; color: var(--soft); line-height: 1.45; }
  .error { color: var(--rose); }
  .bar { height: 4px; border-radius: 2px; background: rgba(255, 255, 255, .1); overflow: hidden; }
  .bar i { display: block; height: 100%; background: var(--wine); transition: width .25s linear; }
  .actions { display: flex; flex-wrap: wrap; gap: 6px; }
  .primary { height: 30px; padding: 0 14px; border: 0; border-radius: 7px; background: var(--wine); color: #fff; font-weight: 600; }
  .primary:disabled { opacity: .5; }
</style>
