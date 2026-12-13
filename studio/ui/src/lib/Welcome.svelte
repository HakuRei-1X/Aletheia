<script lang="ts">
  // A small glass notification from Céline, top left, once startup ends.
  import { onMount } from 'svelte';
  let { ondone }: { ondone: () => void } = $props();
  let shown = $state(false);
  onMount(() => {
    const enter = setTimeout(() => (shown = true), 60);
    const leave = setTimeout(() => (shown = false), 4600);
    const gone = setTimeout(ondone, 5000);
    return () => { clearTimeout(enter); clearTimeout(leave); clearTimeout(gone); };
  });
</script>

<div class="welcome" class:shown role="status" aria-live="polite">
  <svg viewBox="0 0 18 18" aria-hidden="true"><path d="M3 7v4"/><path d="M7 3v12"/><path d="M11 5v8"/><path d="M15 7.5v3"/></svg>
  <div><strong>Céline</strong><span>Welcome to your sandbox.</span></div>
</div>

<style>
  .welcome {
    position: fixed; top: 14px; left: 14px; z-index: 900; display: flex; align-items: center; gap: 10px; padding: 10px 16px 10px 12px;
    border-radius: 12px; background: rgba(28,22,34,.6); backdrop-filter: blur(18px) saturate(1.5);
    box-shadow: inset 0 0 0 1px rgba(255,255,255,.18), inset 0 1px 0 rgba(255,255,255,.24), 0 12px 32px rgba(0,0,0,.4);
    color: var(--text); pointer-events: none; opacity: 0; transform: translateX(-18px) scale(.96);
    transition: opacity .28s var(--ease-out), transform .36s cubic-bezier(.2,1.3,.4,1);
  }
  .welcome.shown { opacity: 1; transform: none; }
  svg { width: 26px; height: 26px; padding: 4px; border-radius: 8px; background: rgba(245,103,148,.2); fill: none; stroke: var(--rose); stroke-linecap: round; stroke-width: 1.8; }
  div { display: grid; line-height: 1.3; }
  strong { font-size: 13px; }
  span { font-size: 12px; color: var(--muted); }
</style>
