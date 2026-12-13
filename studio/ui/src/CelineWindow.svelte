<script lang="ts">
  // The editor owns the conversation. This window displays its state and
  // sends chat actions back while it is open.
  import { highlightStudioControl, waitForStudioControl } from './lib/spotlight';
  import { onMount } from 'svelte';
  import Celine from './lib/Celine.svelte';
  import { openPoppedConversation } from './lib/celineConversation';
  import { celineGlass, emitAll, listenAll, preferences, windowAction, type Prefs } from './lib/api';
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
    // The window is transparent. With the system backdrop on, the desktop shows
    // through a real blur; without it the page paints its own solid colour.
    void celineGlass().then((on) => document.documentElement.classList.add(on ? 'os-glass' : 'os-solid'));
    const disconnect = conversation.connect();
    const settings = listenAll<Prefs>('studio-preferences', (next) => (prefs = next));
    const show = async (title: string) => {
      const control = await waitForStudioControl(document, title);
      if (live && control) highlightStudioControl(control);
    };
    const showSettings = listenAll('celine-show-ai-settings', () => {
      settingsRequest++;
      void show('Model');
    });
    const showComposer = listenAll('celine-show-composer', () => void show('Ask Céline'));
    void preferences().then((saved) => { if (live && !prefs) prefs = saved.prefs; }).catch(() => {});
    void settings.then(() => emitAll('celine-hello')).catch(() => {});
    return () => {
      live = false;
      disconnect();
      void settings.then((stop) => stop()).catch(() => {});
      void showComposer.then(stop => stop()).catch(() => {});
      void showSettings.then((stop) => stop()).catch(() => {});
    };
  });
</script>

<div class="solo">
  <Celine {conversation} {settingsRequest} popped ambient={(prefs?.ambient_motion ?? true) && !prefs?.reduce_motion} onclose={() => windowAction('close')} />
</div>

<style>
  .solo { height: 100%; display: flex; padding: 0; }
  .solo :global(.frost) { margin: 2px; border-radius: 8px; }
  :global(html.os-solid) .solo, :global(html:not(.os-glass)) .solo { background: #0a0a0b; }
  :global(html.os-glass), :global(html.os-glass body), :global(html.os-glass #app) { background: transparent; }
  :global(html.os-glass aside.celine) { background: transparent; }
  :global(html.os-glass aside.celine .frost) {
    background: rgba(24,20,30,.34); backdrop-filter: none !important;
    box-shadow: inset 0 0 0 1px rgba(255,255,255,.1), inset 0 1px 0 rgba(255,255,255,.14);
  }
  :global(html.os-glass aside.celine > :first-child:not(.conversation)) { opacity: .45; }
  .solo :global(.celine) { width: auto; flex: 1; }
</style>
