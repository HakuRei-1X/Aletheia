<script lang="ts">
  // Céline popped out into her own window. Edits she keeps go to the main
  // window through app events; the main window sends the playhead back.
  import { onMount } from 'svelte';
  import Celine from './lib/Celine.svelte';
  import { emitAll, listenAll, preferences, windowAction, type Prefs } from './lib/api';
  let playhead = $state(0);
  let prefs = $state<Prefs | null>(null);
  $effect(() => {
    const root = document.documentElement;
    root.style.zoom = String(prefs?.ui_scale ?? 1);
    root.dataset.accent = String(prefs?.accent ?? 0);
    root.classList.toggle('reduce-motion', prefs?.reduce_motion ?? false);
  });
  onMount(() => {
    let live = true;
    const clock = listenAll<number>('playhead', (t) => (playhead = t));
    const settings = listenAll<Prefs>('studio-preferences', (next) => (prefs = next));
    void preferences().then((saved) => { if (live && !prefs) prefs = saved.prefs; }).catch(() => {});
    void Promise.all([clock, settings]).then(() => emitAll('celine-hello'));
    return () => { live = false; void Promise.all([clock, settings]).then((stops) => stops.forEach((stop) => stop())); };
  });
</script>

<div class="solo">
  <Celine {playhead} popped ambient={(prefs?.ambient_motion ?? true) && !prefs?.reduce_motion} onkept={(u) => emitAll('celine-kept', u)} onundo={() => emitAll('celine-undo')} onredo={() => emitAll('celine-redo')} onaction={(n) => emitAll('celine-action', n)} onpreview={() => emitAll('celine-preview')}
    onclose={() => windowAction('close')} />
</div>

<style>
  .solo { height: 100%; display: flex; padding: 6px; background: #0a0a0b; }
  .solo :global(.celine) { width: auto; flex: 1; }
</style>
