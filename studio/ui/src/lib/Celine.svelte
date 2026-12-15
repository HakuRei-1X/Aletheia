<script lang="ts">
  // Céline's panel: real chat through the engine's AI core. Drafts are
  // previewed in the viewer and only change the project when kept.
  import { onMount } from 'svelte';
  import type { Conversation } from './conversation';
  import ReferenceDialog from './ReferenceDialog.svelte';
  import { referenceIntent, type Lookup } from './references';
  import SafetyReport from './SafetyReport.svelte';
  import CelineSettings from './CelineSettings.svelte';
  import CelineInstall from './CelineInstall.svelte';
  import { aiSettings, onCelineStatus } from './api';
  import { liquid } from './liquid';
  import LavaLamp from './LavaLamp.svelte';
  import EditorIcon from './EditorIcon.svelte';
  import EmptyScene from './EmptyScene.svelte';
  import { reducedMotion } from './goo';

  let { conversation, popped = false, onpopout, onclose, ambient = true, settingsRequest = 0 }: {
    conversation: Conversation;
    popped?: boolean;
    ambient?: boolean;
    onpopout?: () => void;
    onclose?: () => void;
    settingsRequest?: number;
  } = $props();

  let lookup = $state<Lookup | null>(null);
  let clearComposer = $state(false);
  let lookupSession = $state<number | null>(null);
  function checkReference(request: Lookup, clear = false) {
    lookupSession = $conversation.sessionId;
    clearComposer = clear;
    lookup = request;
  }
  function submit(text: string) {
    if (busy) return;
    suggestions = false;
    const request = referenceIntent(text);
    if (request) checkReference(request, true);
    else void conversation.dispatch({ type:'send', text });
  }
  let reportId = $state<number | null>(null);
  const reported = $derived($conversation.messages.find(m => m.id === reportId && m.from === 'celine'));
  let suggestions = $state(false);
  let toggleSuggestions = $state<HTMLButtonElement>();
  let composer = $state<HTMLDivElement>();
  function dismissSuggestions(event: KeyboardEvent) {
    if (!suggestions || event.key !== 'Escape') return;
    event.preventDefault();
    event.stopImmediatePropagation();
    suggestions = false;
    toggleSuggestions?.focus();
  }
  let settings = $state(false);
  // Bytes to download when Céline's model isn't installed; null when she's ready.
  let missing = $state<number | null>(null);
  onMount(() => {
    void aiSettings().then((s) => (missing = s.download)).catch(() => {});
    return onCelineStatus((s) => (missing = s.download));
  });
  $effect(() => { if (!settings) void aiSettings().then((s) => (missing = s.download)).catch(() => {}); });
  const messages = $derived($conversation.messages);
  const thinking = $derived($conversation.thinking);
  const steps = $derived($conversation.steps);
  const busy = $derived($conversation.busy || !$conversation.ready);
  let body = $state<HTMLElement>();
  const chips = ['Write the lyrics from my music', 'Add captions to the video', 'Cut on the beat', 'Black and white look'];

  $effect(() => { if (settingsRequest > 0) settings = true; });
  $effect(() => { void messages.length; void steps.length; body?.scrollTo({ top: body.scrollHeight, behavior: ambient && !reducedMotion() ? 'smooth' : 'instant' }); });
</script>

<svelte:window onkeydowncapture={dismissSuggestions}
  onpointerdown={event => { if (suggestions && !composer?.contains(event.target as Node)) suggestions = false; }} />
<aside class="celine glass enter" class:busy={thinking} aria-label="Céline">
  <LavaLamp busy={thinking} animated={ambient} />
  <div class="conversation frost" use:liquid={{ radius: 9, bezel: 25, strength: 38, blur: 6 }}>
    <header data-tauri-drag-region={popped ? true : undefined}>
      <svg class="signal" class:running={thinking && ambient} viewBox="0 0 18 18" aria-hidden="true">
        <path d="M3 7v4"/><path d="M7 3v12"/><path d="M11 5v8"/><path d="M15 7.5v3"/>
      </svg>
      <strong>Céline</strong>
      <span class="wave" class:run={ambient} class:busy={thinking} aria-hidden="true">
        {#each Array(16) as _, i}<i style:--i={i}></i>{/each}
      </span>
      <span class="status">{!$conversation.ready ? 'Connecting' : thinking ? 'Working' : missing ? 'AI not installed' : 'Ready'}</span>
      <button class="ib gear" title="Check a reference" aria-label="Check a reference" disabled={busy}
        onclick={() => checkReference(referenceIntent($conversation.composer) ?? {source:'web', input:$conversation.composer}, !!$conversation.composer)}>
        <EditorIcon name="web" />
      </button>
      <button class="ib gear" class:on={settings} onclick={() => (settings = !settings)} aria-pressed={settings} aria-label="Céline settings" title="Céline settings"><EditorIcon name="settings" /></button>
      {#if popped}
        <button class="ib gear" onclick={onclose} aria-label="Close Céline's window" title="Close (Céline goes back into Aletheia)"><EditorIcon name="close" /></button>
      {:else if onpopout}
        <button class="ib gear" onclick={onpopout} aria-label="Open Céline in her own window" title="Pop out into her own window"><EditorIcon name="expand" /></button>
      {/if}
    </header>
    {#if settings}
    <CelineSettings onclose={() => (settings = false)} />
    {:else}
    <div class="body" bind:this={body}>
      {#if missing}<CelineInstall bytes={missing} compact={messages.length > 0} ondone={(s) => (missing = s.download)} />{/if}
      {#each messages as message (message.id)}
        <div class="msg {message.from}" class:error={message.error}>
          {#if message.from === 'celine'}
            <button type="button" class="flag" title="Report AI behavior" aria-label="Report AI behavior" onclick={() => reportId = message.id}>
              <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 14V2m0 1c3-3 6 2 10-1v7c-4 3-7-2-10 1" /></svg>
            </button>
          {/if}
          {message.text}
          {#each message.references ?? [] as ref}
            <div class="reference">
              <strong>{ref.title}</strong>
              <div>{ref.excerpt}</div>
              <button class="spoken" title="Check this link with permission" disabled={busy}
                onclick={() => checkReference({ source:'link', input:ref.url })}>{ref.url}</button>
            </div>
          {/each}
          {#each message.matches ?? [] as match, index}
            <button class="spoken" disabled={busy || message.matchRevision !== $conversation.revision || $conversation.previewing !== null}
              title={message.matchRevision === $conversation.revision ? 'Jump to this line' : 'Search again after editing the timeline'}
              onclick={() => conversation.dispatch({ type:'jump', message:message.id, index })}>
              <span class="mono">{match.start.toFixed(2)}–{match.end.toFixed(2)} s</span> {match.text}
            </button>
          {/each}
          {#if message.setup}<button class="setup" onclick={() => (settings = true)}>Set up Céline</button>{/if}</div>
        {#if message.drafts}
          {#each message.drafts as d (d.id)}
            <div class="draft" class:on={$conversation.previewing === d.id && message.kept === undefined}>
              <strong>{d.title} · #{d.id}</strong>
              <ul>{#each d.lines as line, i}<li>{#if (d.step_numbers?.length ?? 0) > 1 && d.step_numbers?.includes(i+1)}#{d.id}.{i+1} · {/if}{line}</li>{/each}</ul>
              {#if d.review?.length}
                <details class="review">
                  <summary>Review checks</summary>
                  <ul>
                    {#each d.review as check, index (index)}
                      <li>
                        <span class="result" class:failed={check.outcome === 'failed'}>{check.outcome === 'passed' ? 'Passed' : 'Failed'}</span>
                        <strong>{check.name}</strong>
                        <div>{check.detail}</div>
                        {#if check.target && (message.kept === undefined || $conversation.undoable === d.id)}
                          <button class="ib" disabled={busy} onclick={() => conversation.dispatch({ type: 'review', id: d.id, check: index })}>
                            Show in Aletheia
                          </button>
                        {/if}
                      </li>
                    {/each}
                  </ul>
                </details>
              {/if}
              {#if message.kept === undefined}
                <div class="acts">
                  <button disabled={busy} onclick={() => conversation.dispatch({ type: 'preview', id: d.id })}>
                    {$conversation.previewing === d.id ? 'Stop preview' : 'Preview'}
                  </button>
                  <button class="keep" disabled={busy} onclick={() => conversation.dispatch({ type: 'keep', id: d.id })}>Keep</button>
                </div>
              {:else if message.kept === d.id}
                <div class="acts">
                  <span class="done">Kept</span>
                  {#if $conversation.undoable === d.id}
                    <button disabled={busy} onclick={() => conversation.dispatch({ type: 'undo', id: d.id })}>Undo</button>
                  {/if}
                </div>
              {/if}
            </div>
          {/each}
        {/if}
      {/each}
      {#if thinking}
        <div class="card" class:motion={ambient} role="status">
          <div class="row">Thinking <i class="dot d1"></i><i class="dot d2"></i><i class="dot d3"></i></div>
          {#each steps as text, n (n)}
            <div class="step" class:live={n === steps.length - 1}>
              {#if n < steps.length - 1}<EditorIcon name="check" size={13} />{:else}<i></i>{/if}
              {text}
            </div>
          {:else}
            <div class="step live"><i></i>Reading your request…</div>
          {/each}
          <div class="loop"><EmptyScene animated={ambient} /></div>
        </div>
      {:else if messages.length === 0}
        <div class="hint" class:motion={ambient}>
          <EmptyScene animated={ambient} />
          <p>Edits start as drafts</p>
          <span>Preview a change, then choose Keep to apply it.</span>
        </div>
      {/if}
    </div>
    <div class="composer" bind:this={composer}>
      <div class="chips" id="suggestions" hidden={!suggestions}>
        {#each chips as chip}<button disabled={busy} onclick={() => submit(chip)}>{chip}</button>{/each}
      </div>
      <form class="ask" onsubmit={(e) => { e.preventDefault(); submit($conversation.composer); }}>
        <button class="ideas" type="button" aria-label="Prompt suggestions" aria-controls="suggestions" aria-expanded={suggestions}
          title="Prompt suggestions" bind:this={toggleSuggestions} onclick={() => suggestions = !suggestions}>
          <EditorIcon name="ideas" size={16} />
        </button>
        <label for="ask" class="sr">Ask Céline</label>
        <input id="ask" aria-label="Ask Céline" placeholder="Describe an edit or ask a question…" title="Start with AI: to ask your configured model directly. Use AI: plan: for a multi-step draft." value={$conversation.composer} autocomplete="off" disabled={!$conversation.ready}
          oninput={(event) => conversation.dispatch({ type: 'compose', text: event.currentTarget.value })} />
        {#if $conversation.turnId !== null}
          <button type="button" aria-label="Stop Céline" title="Stop" onclick={() => {
            const turnId = $conversation.turnId;
            if (turnId !== null) void conversation.dispatch({ type: 'stop', turnId });
          }}><EditorIcon name="stop" /></button>
        {:else}
          <button type="submit" aria-label="Send" disabled={!$conversation.composer.trim() || busy}><EditorIcon name="send" size={17} /></button>
        {/if}
      </form>
    </div>
    {/if}
  </div>
</aside>

{#if lookup && lookupSession === $conversation.sessionId}
    <ReferenceDialog initial={lookup} onclose={() => lookup = null} onallow={(request) => {
      lookup = null;
      if (!busy) void conversation.dispatch({ type:'reference', lookup: request, clear:clearComposer });
    }} />
{/if}

{#if reported}
  <SafetyReport message={reported} previewing={$conversation.previewing} onclose={() => reportId = null} />
{/if}

<style>
  aside.celine { position: relative; background: #121115; width: 380px; min-width: 0; flex: none; display: flex; }
  .conversation { display: flex; flex-direction: column; flex: 1; min-width: 0; min-height: 0; }
  .frost {
    position: relative; margin: 5px; border-radius: 9px; overflow: hidden;
    background: rgba(255,255,255,.085);
    backdrop-filter: blur(12px) saturate(1.3);
    box-shadow: inset 0 0 0 1px rgba(255,255,255,.16), inset 0 1px 0 rgba(255,255,255,.2);
    --muted: #d0c8d3;
  }
  header { background: rgba(18,16,22,.42); display: flex; align-items: center; height: 46px; flex: none; gap: 2px;
    padding: 0 7px 0 12px; border-bottom: 1px solid var(--hair); }
  header strong { margin-left: 5px; font-size: 13px; }
  .wave { flex: 1; min-width: 0; margin: 0 8px 0 10px; height: 100%; display: flex; align-items: center; justify-content: space-between; overflow: hidden; }
  .wave i { flex: none; width: 3px; height: 3px; border-radius: 50%; background: rgba(255,255,255,.34); }
  .wave.run i { animation: wave 1.9s ease-in-out infinite; animation-delay: calc(var(--i) * -.12s); }
  .wave.busy i { background: var(--rose); animation-duration: 1.1s; }
  @keyframes wave { 0%, 100% { transform: translateY(5px); opacity: .35 } 50% { transform: translateY(-5px); opacity: 1 } }
  .status { margin-left: auto; padding-right: 6px; color: var(--muted); font-size: 11px; }
  .signal { width: 17px; height: 17px; flex: none; fill: none; stroke: var(--rose); stroke-linecap: round; stroke-width: 1.8; }
  .signal.running path { transform-origin: center; animation: meter .88s ease-in-out infinite alternate; }
  .signal.running path:nth-child(2) { animation-delay: -.66s; }
  .signal.running path:nth-child(3) { animation-delay: -.4s; }
  .signal.running path:nth-child(4) { animation-delay: -.2s; }
  @keyframes meter { from { transform: scaleY(.45); } to { transform: scaleY(1.2); } }
  .gear { display: grid; place-items: center; padding: 0; width: 27px; height: 26px; }
  .body { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: 12px; padding: 14px; overflow-y: auto; }
  .hint { margin: auto; text-align: center; padding: 16px 12px; width: 100%; color: var(--soft);
    border-radius: 8px; background: rgba(18,16,22,.52); border: 1px solid rgba(255,255,255,.1); line-height: 1.55; }
  .hint :global(svg) { color: color-mix(in srgb, var(--muted) 58%, transparent); }
  .hint p { color: var(--text); margin: 8px 0 3px; font-weight: 600; }
  .hint span { font-size: 12px; text-wrap: balance; }
  .card { display: grid; gap: 5px; }
  .card, .msg.celine { padding: 9px 11px; border-radius: 8px; background: rgba(18,16,22,.64); border: 1px solid rgba(255,255,255,.12); }
  .loop { color: var(--muted); opacity: .85; padding: 6px 4px 2px; }
  .loop :global(svg.scene) { width: 100%; height: auto; display: block; }
  .row { display: flex; align-items: center; gap: 5px; color: var(--soft); }
  .dot { width: 4px; height: 4px; border-radius: 50%; background: #fff; opacity: .5; }
  .card.motion .dot { animation: dots 1.2s infinite; }
  .card.motion .d2 { animation-delay: .15s; } .card.motion .d3 { animation-delay: .3s; }
  @keyframes dots { 0%, 80%, 100% { opacity: .25; transform: translateY(0) } 40% { opacity: 1; transform: translateY(-3px) } }
  .step { display: flex; align-items: center; gap: 8px; color: var(--muted); }
  .step.live { color: var(--soft); }
  .step i { flex: none; margin-inline: 3.5px; width: 6px; height: 6px; border-radius: 50%; background: var(--rose); }
  .msg { line-height: 1.55; overflow-wrap: anywhere; user-select: text; white-space: pre-line; }
  .msg.you { align-self: flex-end; max-width: 90%; padding: 7px 11px; border-radius: 8px 8px 2px 8px;
    background: color-mix(in srgb, var(--wine) 65%, var(--panel)); color: var(--text); }
  .msg.celine { align-self: stretch; display: block; color: var(--soft); }
  .flag { float: right; display: grid; place-items: center; margin: -2px -4px 0 5px; width: 24px; height: 24px; border: 0;
    border-radius: 4px; background: transparent; color: var(--muted); }
  .flag:hover, .flag:focus-visible { color: var(--text); background: var(--hair); }
  .flag svg { width: 13px; height: 13px; fill: none; stroke: currentColor; stroke-width: 1.4; stroke-linejoin: round; stroke-linecap: round; }
  .draft { display: flex; flex-direction: column; gap: 8px; padding: 11px 12px; border-radius: 6px;
    background: rgba(18,16,22,.7); border: 1px solid rgba(255,255,255,.14); overflow-wrap: anywhere; transition: border-color .14s; }
  .draft.on { border-color: var(--rose); }
  .draft ul { margin: 0; padding-left: 16px; color: var(--soft); }
  .draft li::marker { color: var(--muted); }
  .draft .acts { padding-top: 8px; border-top: 1px solid var(--hair); }
  .acts button:enabled:hover { border-color: var(--muted); }
  .msg.error { color: var(--rose); }
  .composer { position: relative; flex: none; margin: 0 12px 12px; }
  .chips[hidden] { display: none; }
  .chips:not([hidden]) { position: absolute; bottom: calc(100% + 6px); left: 0; z-index: 2;
    display: grid; gap: 1px; width: min(100%, 265px); max-height: 148px; overflow-y: auto; padding: 4px;
    background: #28282e; border: 1px solid var(--glass-edge); border-radius: 6px; box-shadow: 0 6px 20px #0004;
    animation: suggest .14s var(--ease-out); }
  @keyframes suggest { from { transform: translateY(4px); opacity: 0; } }
  .chips button { min-height: 30px; padding: 4px 9px; text-align: left; border-radius: 4px; border: 0; color: var(--soft); background: transparent; }
  .chips button:hover { color: var(--text); background: var(--hair); }
  .ask { display: flex; align-items: center; gap: 6px; height: 40px; flex: none; padding: 0 5px; border-radius: 6px;
    background: rgba(14,12,18,.74); border: 1px solid rgba(255,255,255,.16); transition: border-color .14s; }
  .ask:focus-within { border-color: var(--rose); }
  .ask input { flex: 1; min-width: 0; border: 0; background: transparent; color: var(--text); font: inherit; outline: none; }
  .ask input::placeholder { color: var(--muted); }
  .ask button { display: grid; place-items: center; flex: none; width: 28px; height: 28px; padding: 0; border: 0; border-radius: 4px; background: var(--wine); color: #fff; }
  .ask button:disabled, .ask .ideas { opacity: 1; background: transparent; color: var(--muted); }
  .ask .ideas:hover, .ask .ideas[aria-expanded="true"] { color: var(--text); background: var(--hair); }
  .ask button[type="submit"]:enabled:hover { background: color-mix(in srgb,var(--wine),white 12%); }
  .reference { margin-top: 8px; padding-top: 8px; border-top: 1px solid var(--hair); }
  .reference .spoken { color: var(--rose); border: none; }
  .spoken { display: block; width: 100%; text-align: left; font: inherit; padding: 6px 0; margin-top: 4px; color: inherit; background: none; border: 0; border-top: 1px solid var(--hair); overflow-wrap: anywhere; }
  .spoken .mono, .spoken:hover:enabled { color: var(--rose); }
  .spoken:disabled { opacity: .6; }
  .setup { display: block; margin-top: 8px; height: 28px; padding: 0 12px; border-radius: 8px; border: 0; color: #fff; background: var(--wine); font-weight: 600; }
  .review { color: var(--soft); }
  .review > summary { width: max-content; color: var(--text); cursor: pointer; }
  .review ul { list-style: none; padding: 0; }
  .review li { margin-top: 6px; border-top: 1px solid var(--hair); padding: 6px 0 0; }
  .review .result { margin-right: 6px; color: var(--muted); }
  .review .failed { color: var(--rose); }
  .review button { margin-top: 4px; }
  .acts { display: flex; gap: 6px; align-items: center; }
  .acts button { height: 26px; padding: 0 10px; border-radius: 4px; border: 1px solid rgba(255, 255, 255, .18); background: rgba(255, 255, 255, .06); }
  .acts .keep { background: var(--wine); border-color: var(--wine); color: #fff; }
  .done { color: var(--rose); margin-right: auto; }
  .sr { position: absolute; left: -9999px; }
</style>
