<script lang="ts">
  // The editor owns the conversation. This window displays its state and
  // sends chat actions back while it is open.
  import { onMount } from 'svelte';
  import Celine from './lib/Celine.svelte';
  import { openPoppedConversation } from './lib/celineConversation';
  import { emitAll, listenAll, preferences, windowAction, type Prefs } from './lib/api';
  const conversation = openPoppedConversation();
  let prefs = $state<Prefs | null>(null);
  let settingsRequest = $state(0);
  $effect(() => {
    const root = document.documentElement;
    root.style.zoom = String(prefs?.ui_scale ?? 1);
    root.dataset.accent = String(prefs?.accent ?? 0);
    root.classList.toggle('reduce-motion', prefs?.reduce_motion ?? false);
  });
  onMount(() => {
    let live = true;
    const disconnect = conversation.connect();
    const settings = listenAll<Prefs>('studio-preferences', (next) => (prefs = next));
    const showSettings = listenAll('celine-show-ai-settings', () => settingsRequest++);
    void preferences().then((saved) => { if (live && !prefs) prefs = saved.prefs; }).catch(() => {});
    void settings.then(() => emitAll('celine-hello')).catch(() => {});
    return () => {
      live = false;
      disconnect();
      void settings.then((stop) => stop()).catch(() => {});
      void showSettings.then((stop) => stop()).catch(() => {});
    };
  });
</script>

<div class="solo">
  <Celine {conversation} {settingsRequest} popped ambient={(prefs?.ambient_motion ?? true) && !prefs?.reduce_motion} onclose={() => windowAction('close')} />
</div>

<style>
  .solo { height: 100%; display: flex; padding: 6px; background: #0a0a0b; }
  .solo :global(.celine) { width: auto; flex: 1; }
</style>
