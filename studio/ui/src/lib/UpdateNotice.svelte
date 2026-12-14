<script lang="ts">
  // A quiet corner card when a newer Aletheia is on GitHub: Update downloads
  // and checks the installer, then Restart installs it and opens the new version.
  import { onMount } from 'svelte';
  import {
    cancelUpdateDownload, checkUpdate, downloadUpdate, installUpdate, laterUpdate, onUpdateProgress, openReleasePage,
    type Release, type UpdateProgress,
  } from './api';

  let release = $state<Release | null>(null);
  let progress = $state<UpdateProgress | null>(null);
  let ready = $state(false);
  let busy = $state(false);
  let error = $state('');

  export function show(found: Release) { release = found; ready = false; error = ''; progress = null; }

  onMount(() => {
    const stop = onUpdateProgress((next) => { if (busy) progress = next; });
    // Startup work first; the check itself asks GitHub at most once a day.
    const timer = setTimeout(() => { void checkUpdate(false).then((found) => { if (found) show(found); }).catch(() => {}); }, 8000);
    return () => { stop(); clearTimeout(timer); };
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

  function later() {
    if (busy) return;
    if (release) void laterUpdate(release.version);
    release = null;
  }
</script>

{#if release}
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
      {#if !progress}<button class="ib" onclick={later} disabled={busy}>Later</button>{/if}
    </div>
  </div>
{/if}

<style>
  .update { position: fixed; right: 18px; bottom: 18px; z-index: 60; width: 320px; padding: 14px; border-radius: 10px;
    display: grid; gap: 8px; box-shadow: 0 10px 34px rgba(0, 0, 0, .45); animation: enter .16s var(--ease-out); }
  p { margin: 0; color: var(--soft); line-height: 1.45; }
  .error { color: var(--rose); }
  .bar { height: 4px; border-radius: 2px; background: rgba(255, 255, 255, .1); overflow: hidden; }
  .bar i { display: block; height: 100%; background: var(--wine); transition: width .25s linear; }
  .actions { display: flex; flex-wrap: wrap; gap: 6px; }
  .primary { height: 30px; padding: 0 14px; border: 0; border-radius: 7px; background: var(--wine); color: #fff; font-weight: 600; }
  .primary:disabled { opacity: .5; }
</style>
