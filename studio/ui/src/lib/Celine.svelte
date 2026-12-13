<script lang="ts">
  // Céline's panel: real chat through the engine's AI core. Drafts are
  // previewed in the viewer and only change the project when kept.
  import type { Conversation } from './conversation';
  import ReferenceDialog from './ReferenceDialog.svelte';
  import { referenceIntent, type Lookup } from './references';
  import SafetyReport from './SafetyReport.svelte';
  import CelineSettings from './CelineSettings.svelte';
  import { liquid } from './liquid';
  import LavaLamp from './LavaLamp.svelte';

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
  const messages = $derived($conversation.messages);
  const thinking = $derived($conversation.thinking);
  const steps = $derived($conversation.steps);
  const busy = $derived($conversation.busy || !$conversation.ready);
  let body = $state<HTMLElement>();
  const chips = ['Write the lyrics from my music', 'Add captions to the video', 'Cut on the beat', 'Black and white look'];

  $effect(() => { if (settingsRequest > 0) settings = true; });
  $effect(() => { void messages.length; void steps.length; body?.scrollTo({ top: body.scrollHeight, behavior: ambient ? 'smooth' : 'instant' }); });
</script>

<svelte:window onkeydowncapture={dismissSuggestions}
  onpointerdown={event => { if (suggestions && !composer?.contains(event.target as Node)) suggestions = false; }} />
<aside class="celine glass enter" class:busy={thinking} aria-label="Céline">
  {#if ambient}<LavaLamp busy={thinking} />{/if}
  <div class="frost" use:liquid={{ radius: 11, strength: 42, blur: 9 }}>
    <header data-tauri-drag-region={popped ? true : undefined}>
      <div class="orb" class:breathe={thinking} aria-hidden="true"><span></span></div>
      <strong>Céline</strong>
      <span class="status">{!$conversation.ready ? 'Connecting' : thinking ? 'Working' : 'Ready'}</span>
      <button class="ib gear" title="Check a reference" aria-label="Check a reference" disabled={busy}
        onclick={() => checkReference(referenceIntent($conversation.composer) ?? {source:'web', input:$conversation.composer}, !!$conversation.composer)}>
        <svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="6.5" /><ellipse cx="8" cy="8" rx="3" ry="6.5" /><path d="M1.5 8h13" /></svg>
      </button>
      <button class="ib gear" class:on={settings} onclick={() => (settings = !settings)} aria-pressed={settings} aria-label="Céline settings" title="Céline settings">⚙</button>
      {#if popped}
        <button class="ib gear" onclick={onclose} aria-label="Close Céline's window" title="Close (Céline goes back into Aletheia)">✕</button>
      {:else if onpopout}
        <button class="ib gear" onclick={onpopout} aria-label="Open Céline in her own window" title="Pop out into her own window"><svg viewBox="0 0 12 12" aria-hidden="true"><path d="M7 1.5h3.5V5M10.5 1.5 6 6M5 2H2v8h8V7" /></svg></button>
      {/if}
    </header>
    {#if settings}
    <CelineSettings onclose={() => (settings = false)} />
    {:else}
    <div class="body" bind:this={body}>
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
        <div class="card">
          <div class="row">Thinking <i class="dot d1"></i><i class="dot d2"></i><i class="dot d3"></i></div>
          {#each steps as text, n (n)}
            <div class="step" class:live={n === steps.length - 1}><i></i>{text}</div>
          {/each}
          <div class="shim" style:width="90%"></div>
          <div class="shim" style:width="64%"></div>
        </div>
      {:else if messages.length === 0}
        <p class="hint">Chat with Céline or ask for an edit in plain words. She shows a draft first, and nothing changes until you keep it.</p>
      {/if}
    </div>
    <div class="composer" bind:this={composer}>
      <div class="chips" id="suggestions" hidden={!suggestions}>
        {#each chips as chip}<button disabled={busy} onclick={() => submit(chip)}>{chip}</button>{/each}
      </div>
      <form class="ask" onsubmit={(e) => { e.preventDefault(); submit($conversation.composer); }}>
        <button class="ideas" type="button" aria-label="Prompt suggestions" aria-controls="suggestions" aria-expanded={suggestions}
          title="Prompt suggestions" bind:this={toggleSuggestions} onclick={() => suggestions = !suggestions}>
          <svg viewBox="0 0 18 18" aria-hidden="true"><path d="M7 3Q7 9 1 10Q7 11 7 17Q8 11 14 10Q8 9 7 3Z M14 1v5M11.5 3.5h5" /></svg>
        </button>
        <label for="ask" class="sr">Ask Céline</label>
        <input id="ask" aria-label="Ask Céline" placeholder="Ask Céline to edit…" title="Start with AI: to ask your configured model directly. Use AI: plan: for a multi-step draft." value={$conversation.composer} autocomplete="off" disabled={!$conversation.ready}
          oninput={(event) => conversation.dispatch({ type: 'compose', text: event.currentTarget.value })} />
        {#if $conversation.turnId !== null}
          <button type="button" aria-label="Stop Céline" title="Stop" onclick={() => {
            const turnId = $conversation.turnId;
            if (turnId !== null) void conversation.dispatch({ type: 'stop', turnId });
          }}>■</button>
        {:else}
          <button type="submit" aria-label="Send" disabled={!$conversation.composer.trim() || busy}>↑</button>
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
  aside.celine { width: 380px; flex: none; position: relative; overflow: hidden; background: #121115; border-radius: var(--radius); border: 1px solid rgba(255, 255, 255, .08); box-shadow: 0 2px 7px rgba(0,0,0,.23); display: flex; flex-direction: column; }
  /* White frosted glass: a milky tint, heavy blur, a bright rim and a sheen
     across the top edge like light catching a pane. */
  .frost {
    position: relative; margin: 6px; flex: 1; min-height: 0; border-radius: 11px; display: flex; flex-direction: column; overflow: hidden;
    background: rgba(255, 255, 255, .1);
    /* Specular rim: bright where light hits the top-left bevel, dim below. */
    box-shadow: inset 1px 1px 0 -0.5px rgba(255, 255, 255, .55), inset -1px -1px 0 -0.5px rgba(255, 255, 255, .2),
      inset 0 0 0 1px rgba(255, 255, 255, .1), 0 10px 28px rgba(0, 0, 0, .35);
    backdrop-filter: blur(28px) saturate(1.6) brightness(1.08); -webkit-backdrop-filter: blur(28px) saturate(1.6) brightness(1.08);
  }
  /* A soft specular highlight that drifts slowly across the top of the pane. */
  .frost::before { content: ''; position: absolute; inset: 0; pointer-events: none; border-radius: inherit;
    background: radial-gradient(120% 50% at 20% -10%, rgba(255, 255, 255, .1), rgba(255, 255, 255, 0) 55%); }
  :global(.liquid-on).frost { background: rgba(255, 255, 255, .1); }
  .frost > :global(*) { position: relative; }
  header strong, .status { text-shadow: 0 1px 3px rgba(0, 0, 0, .6); }
  header { background: rgba(18, 16, 22, .45); height: 46px; flex: none; display: flex; align-items: center; gap: 10px; padding: 0 14px; border-bottom: 1px solid rgba(255, 255, 255, .18); }
  header strong { font-size: 13px; }
  .status { margin-left: auto; color: #cfc6d2; }
  .orb { width: 22px; height: 22px; border-radius: 50%; background: rgba(255, 255, 255, .18); border: 1px solid rgba(255, 255, 255, .35); display: grid; place-items: center; }
  .orb span { width: 8px; height: 8px; border-radius: 50%; background: #f2c3d3; }
  .breathe { animation: breathe 2.4s ease-in-out infinite; }
  @keyframes breathe { 0%, 100% { transform: scale(1) } 50% { transform: scale(1.12) } }
  .body { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: 10px; padding: 14px; overflow-y: auto; }
  .reference { margin-top: 8px; padding-top: 8px; border-top: 1px solid var(--hair); }
  .reference .spoken { color: var(--rose); border: none; }
  .msg { overflow-wrap: anywhere; max-width: 82%; padding: 9px 12px; border-radius: 10px; line-height: 1.45; user-select: text; }
  .spoken { display: block; width: 100%; text-align: left; font: inherit; padding: 6px 0; margin-top: 4px; color: inherit; background: none; border: 0; border-top: 1px solid var(--hair); overflow-wrap: anywhere; }
  .spoken .mono, .spoken:hover:enabled { color: var(--rose); }
  .spoken:disabled { opacity: .6; }
  .flag { float: right; display: grid; place-items: center; margin: -3px -6px 0 5px; width: 24px; height: 24px; border: none; border-radius: 5px; background: transparent; color: var(--soft); }
  .flag:hover, .flag:focus-visible { color: var(--text); background: var(--wine); }
  .flag svg { width: 14px; height: 14px; fill: none; stroke: currentColor; stroke-width: 1.4; stroke-linejoin: round; stroke-linecap: round; }
  .msg.you { align-self: flex-end; background: rgba(110, 38, 61, .85); border: 1px solid rgba(255, 255, 255, .12); }
  .msg.celine { display: block; align-self: flex-start; background: rgba(18, 16, 22, .62); border: 1px solid rgba(255, 255, 255, .16); }
  .card { display: flex; flex-direction: column; gap: 10px; padding: 12px; border-radius: 10px; background: rgba(18, 16, 22, .62); border: 1px solid rgba(255, 255, 255, .12); }
  .row { display: flex; align-items: center; gap: 6px; }
  .dot { width: 4px; height: 4px; border-radius: 50%; background: #fff; animation: dots 1.2s infinite; }
  .d2 { animation-delay: .15s; } .d3 { animation-delay: .3s; }
  @keyframes dots { 0%, 80%, 100% { opacity: .25; transform: translateY(0) } 40% { opacity: 1; transform: translateY(-3px) } }
  .shim { height: 8px; border-radius: 4px; background: linear-gradient(90deg, rgba(255,255,255,.06) 0, rgba(255,255,255,.22) 50%, rgba(255,255,255,.06) 100%); background-size: 160px 100%; background-repeat: no-repeat; animation: shimmer 1.6s linear infinite; }
  @keyframes shimmer { 0% { background-position: -160px 0 } 100% { background-position: 320px 0 } }
  .gear { margin-left: 6px; font-size: 14px; opacity: .7; }
  .gear.on, .gear:hover { opacity: 1; }
  .gear svg { width: 12px; height: 12px; fill: none; stroke: currentColor; stroke-width: 1.2; }
  .gear + .gear { margin-left: 0; }
  .setup { display: block; margin-top: 8px; height: 28px; padding: 0 12px; border-radius: 8px; border: 0; color: #fff; background: var(--wine); font-weight: 600; }
  .msg.error { border-color: rgba(233, 162, 187, .45); color: #f2d6e0; }
  .draft { display: flex; flex-direction: column; gap: 6px; padding: 10px 12px; border-radius: 10px; background: rgba(18, 16, 22, .66); border: 1px solid rgba(255, 255, 255, .14); }
  .draft.on { border-color: var(--rose); box-shadow: 0 0 0 1px rgba(233, 162, 187, .35); }
  .draft ul { margin: 0; padding-left: 16px; color: #d9d2dc; }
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
  .step { display: flex; align-items: center; gap: 8px; color: #d9d2dc; }
  .step i { width: 6px; height: 6px; border-radius: 50%; background: var(--rose); }
  .step.live i { animation: breathe 1.2s ease-in-out infinite; }
  .hint { margin: 0; padding: 10px 12px; border-radius: 10px; background: rgba(18, 16, 22, .62); border: 1px solid rgba(255, 255, 255, .12); color: #ece8ee; line-height: 1.5; }
  .composer { flex: none; margin: 0 12px 12px; }
  .chips[hidden] { display: none; }
  .chips:not([hidden]) { display: flex; flex-wrap: wrap; gap: 6px; position: absolute; bottom: calc(100% + 6px); width: 100%; max-height: 150px; overflow-y: auto; padding: 9px; background: rgba(29,29,33,.96); border-radius: 9px; border: 1px solid var(--glass-edge); box-shadow: 0 6px 24px #0004; transform-origin: bottom left; animation: reveal .14s ease-out; }
  @keyframes reveal { from { transform: translateY(3px) scale(.98); opacity: .25; } }
  .ask:focus-within { box-shadow: inset 0 0 0 1px var(--rose); }
  .ask .ideas { display: grid; place-items: center; flex: none; width: 26px; background: transparent; color: var(--soft); }
  .ask .ideas:hover, .ask .ideas[aria-expanded="true"] { background: var(--hair); color: var(--rose); }
  .ideas svg { width: 17px; height: 17px; fill: none; stroke: currentColor; stroke-width: 1.4; stroke-linejoin: round; stroke-linecap: round; }
  .chips button { height: 28px; padding: 0 10px; border-radius: 4px; border: 1px solid rgba(255, 255, 255, .24); background: rgba(18, 16, 22, .62); font-size: 11px; color: #f2eef4; }
  .chips button:hover { background: rgba(40, 34, 46, .8); }
  .ask { display: flex; align-items: center; gap: 8px; height: 42px; flex: none; padding: 0 6px; border-radius: 8px; background: rgba(14, 12, 18, .7); border: 1px solid rgba(255, 255, 255, .14); }
  .ask input { flex: 1; min-width: 0; min-width: 0; border: 0; background: transparent; color: var(--text); font: inherit; outline: none; }
  .ask button { width: 32px; height: 32px; border: 0; border-radius: 4px; background: var(--wine); color: #fff; }
  .sr { position: absolute; left: -9999px; }
</style>
