<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { version } from '../../../tauri.conf.json';
  import { inTauri } from './api';
  import type { Message } from './conversation';
  import { makeReport, reasons, reportText, type Reason } from './safetyReport';

  let { message, previewing, onclose }: {
    message: Message; previewing: number | null; onclose: () => void;
  } = $props();
  let dialog: HTMLDialogElement;
  let preview: HTMLTextAreaElement;
  let host = $state<string | null>(null);
  let category = $state<Reason>('Harmful response');
  let note = $state('');
  let status = $state('');
  let pending = $state(false);
  let sent = $state(false);
  const report = $derived(makeReport(version, category, message, previewing, note));
  const text = $derived(reportText(report));

  onMount(() => {
    dialog.showModal();
    if (inTauri) void invoke<string | null>('report_host').then(value => host = value).catch(() => {});
  });

  async function copy() {
    const current = text;
    try {
      await navigator.clipboard.writeText(current);
      if (text === current) status = 'Copied. Share it privately with the developer.';
    } catch {
      preview.focus();
      preview.select();
      status = 'Press Ctrl+C to copy the selected report.';
    }
  }

  async function send() {
    if (!host || pending || sent) return;
    pending = true;
    status = 'Sending…';
    try {
      const reference = await invoke<string>('send_safety_report', { report });
      sent = true;
      status = 'Report received. Reference ' + reference;
    } catch {
      status = 'Delivery could not be confirmed. You can copy the report instead.';
    } finally {
      pending = false;
    }
  }
</script>

<dialog bind:this={dialog} aria-labelledby="report-title"
  onkeydown={(e) => e.stopPropagation()}
  oncancel={(e) => { e.preventDefault(); if (!pending) onclose(); }}>
  <strong id="report-title">Report Céline’s behavior</strong>
  <p>Reporting leaves your edit unchanged. Use Stop preview or Undo in chat if needed.</p>
  <label>Concern
    <select bind:value={category} disabled={pending || sent} onchange={() => status = ''}>
      {#each reasons as reason}<option>{reason}</option>{/each}
    </select>
  </label>
  <label>What happened? (optional)
    <textarea bind:value={note} maxlength="1200" rows="3" disabled={pending || sent} oninput={() => status = ''}
      placeholder="Describe the issue without names, links or private details."></textarea>
  </label>
  <label>Report preview
    <textarea readonly bind:this={preview} value={text} rows="4"></textarea>
  </label>
  <p>Only the fields above are included. No chat history, files or screenshots are attached.</p>
  {#if host}
    <p>Send to the developer’s inbox at <b>{host}</b>. The server can see your IP address.</p>
  {:else}
    <p>No inbox is connected. Copy the report to share privately with the developer. Nothing is sent automatically.</p>
  {/if}
  <div role="status">{status}</div>
  <div class="actions">
    <button class="ib" disabled={pending} onclick={onclose}>Close</button>
    <button class={host ? 'ib' : 'primary'} disabled={pending} onclick={copy}>Copy report</button>
    {#if host && !sent}
      <button class="primary" disabled={pending} onclick={send}>Send report</button>
    {/if}
  </div>
</dialog>

<style>
  dialog { margin: auto; width: min(430px, 92vw); max-height: 90vh; overflow: auto; padding: 16px 18px; background: #232328; color: var(--text); border: 1px solid var(--hair); border-radius: 12px; box-shadow: 0 24px 70px rgba(0,0,0,.6); }
  dialog::backdrop { background: rgba(8,7,10,.5); }
  strong { font-size: 15px; }
  label { display: grid; gap: 5px; margin: 12px 0; }
  select, textarea { width: 100%; resize: vertical; font: inherit; background: #17171b; color: var(--text); border: 1px solid var(--hair); padding: 7px 8px; border-radius: 6px; }
  p, [role="status"] { line-height: 1.45; overflow-wrap: anywhere; color: var(--soft); }
  [role="status"] { color: var(--rose); user-select: text; }
  .actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; margin-top: 12px; }
</style>
