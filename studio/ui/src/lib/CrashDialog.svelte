<script lang="ts">
  // Shown when Aletheia hits an error, or on launch after it closed
  // unexpectedly. The report stays on this PC; Copy puts it on the clipboard.
  import { onMount } from 'svelte';
  import { inTauri } from './api';

  type Report = { code: string; summary: string; details: string; file: string };
  let { onrecovery }: { onrecovery: () => void } = $props();
  let report = $state<Report | null>(null);
  let previous = $state(false);
  let copied = $state(false);
  const shown = new Set<string>();

  async function call<T>(command: string, args?: Record<string, unknown>): Promise<T | null> {
    if (!inTauri) return null;
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(command, args);
  }

  // Same idea as the Rust side: a stable code from where and what, without digits.
  function code(text: string) {
    let hash = 0x811c9dc5;
    for (const ch of text.replace(/\d/g, '')) hash = Math.imul(hash ^ ch.charCodeAt(0), 0x01000193) >>> 0;
    return `ALE-${(hash & 0xffffff).toString(16).toUpperCase().padStart(6, '0')}`;
  }

  function open(next: Report, fromLastTime = false) {
    if (shown.has(next.code) && !fromLastTime) return;
    shown.add(next.code);
    previous = fromLastTime;
    copied = false;
    report = next;
    void call('crash_shown').catch(() => {});
    if (!fromLastTime) void call('dismiss_crash', { file: next.file });
  }

  async function caught(error: unknown, kind: string) {
    const message = error instanceof Error ? error.message : String(error);
    // Harmless browser notices, not faults.
    if (/ResizeObserver loop|AbortError|The play\(\) request was interrupted/.test(message)) return;
    const stack = error instanceof Error && error.stack ? error.stack : '';
    const first = stack.split('\n').find((line) => line.includes('at ')) ?? '';
    const next: Report = { code: code(`${message}${first}`), summary: `The window hit an error (${kind}): ${message}`, details: '', file: '' };
    if (shown.has(next.code)) return;
    next.details = `Aletheia window error\nCode: ${next.code}\n\n${next.summary}\n\n${stack}`;
    next.file = (await call<string>('record_crash', { code: next.code, summary: next.summary, details: stack }).catch(() => null)) ?? '';
    open(next);
  }

  onMount(() => {
    const onError = (event: ErrorEvent) => void caught(event.error ?? event.message, 'script');
    const onRejection = (event: PromiseRejectionEvent) => {
      // Rejected app commands already show their own messages.
      if (typeof event.reason === 'string') return;
      void caught(event.reason, 'promise');
    };
    window.addEventListener('error', onError);
    window.addEventListener('unhandledrejection', onRejection);
    let stop: (() => void) | undefined;
    if (inTauri) {
      void import('@tauri-apps/api/event').then(({ listen }) =>
        listen<Report>('crash', ({ payload }) => open(payload)).then((off) => (stop = off)));
      void call<Report | null>('last_crash').then((last) => { if (last) open(last, true); }).catch(() => {});
    }
    // The freeze watchdog: a heartbeat while visible, paused while hidden.
    const beat = () => void call('heartbeat', { visible: !document.hidden }).catch(() => {});
    beat();
    const timer = setInterval(beat, 2000);
    document.addEventListener('visibilitychange', beat);
    return () => {
      window.removeEventListener('error', onError);
      window.removeEventListener('unhandledrejection', onRejection);
      document.removeEventListener('visibilitychange', beat);
      clearInterval(timer);
      stop?.();
    };
  });

  async function copy() {
    if (!report) return;
    try { await navigator.clipboard.writeText(report.details || `${report.code}\n${report.summary}`); copied = true; }
    catch { copied = false; }
  }

  function close() {
    if (report && previous) void call('dismiss_crash', { file: report.file });
    report = null;
  }
</script>

{#if report}
  <div class="scrim" role="presentation">
    <div class="crash glass" role="alertdialog" aria-modal="true" aria-labelledby="crash-title" aria-describedby="crash-summary">
      <strong id="crash-title">{previous ? 'Aletheia closed unexpectedly last time' : 'Aletheia hit a problem'}</strong>
      <p id="crash-summary">{report.summary}</p>
      <p class="code">Error code <code>{report.code}</code></p>
      <p class="note">{previous
        ? 'Your latest autosave can be reopened from Recovery.'
        : 'You can keep working, but save soon. If things look wrong, Force close saves a recovery copy first.'}
        The details stay on this PC unless you copy them.</p>
      <div class="actions">
        <button class="primary" onclick={copy}>{copied ? 'Copied' : 'Copy error details'}</button>
        {#if previous}
          <button class="ib" onclick={() => { close(); onrecovery(); }}>Open Recovery</button>
          <button class="ib" onclick={close}>Dismiss</button>
        {:else}
          <button class="ib danger" onclick={() => call('force_close')}>Force close</button>
          <button class="ib" onclick={close}>Keep working</button>
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .scrim { position: fixed; inset: 0; z-index: 90; display: grid; place-items: center; background: rgba(0, 0, 0, .45); }
  .crash { width: min(440px, calc(100vw - 40px)); padding: 18px; border-radius: 12px; display: grid; gap: 10px;
    box-shadow: 0 14px 40px rgba(0, 0, 0, .5); animation: enter .16s var(--ease-out); }
  strong { font-size: 15px; }
  p { margin: 0; color: var(--soft); line-height: 1.45; overflow-wrap: anywhere; }
  .code code { font-family: Consolas, monospace; color: #fff; padding: 1px 6px; border-radius: 4px; background: rgba(255, 255, 255, .08); user-select: all; }
  .note { font-size: 12px; opacity: .85; }
  .actions { display: flex; flex-wrap: wrap; gap: 6px; }
  .primary { height: 30px; padding: 0 14px; border: 0; border-radius: 7px; background: var(--wine); color: #fff; font-weight: 600; }
  .danger { color: var(--rose); }
</style>
