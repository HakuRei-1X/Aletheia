<script lang="ts">
  import { trackChoice } from './trackChoice';
  import { liquid } from './liquid';
  import { onMount } from 'svelte';
  import { checkUpdate, setUpdateCheck, updateSettings, type Release } from './api';
  import { cancelWhisperDownload, downloadWhisperModel, onWhisperDownload, preferences, restorePreferences, setPreferences, type Prefs, type PrefsView, type WhisperDownload } from './api';

  let { onclose, onchange, onupdate, topbar = $bindable('dark') }: {
    onclose: () => void;
    onupdate?: (release: Release) => void;
    onchange: (prefs: Prefs) => void;
    topbar?: string;
  } = $props();

  let dialog: HTMLDivElement;
  let view = $state<PrefsView | null>(null);
  let pending = $state(0);
  let saved = $state(false);
  let error = $state('');
  let notification: ReturnType<typeof setTimeout> | undefined;
  let sequence = 0;
  let live = true;

  const pages = ['Media', 'Edit', 'Audio', 'Lyrics', 'Look', 'Deliver'];
  const accents = ['Wine', 'Electric blue', 'Jade', 'Amber', 'Coral', 'Violet'];
  const steps = [0.04, 0.1, 0.25, 0.5, 1];
  const autosaves = [15, 30, 60, 120, 300];
  const models: [string, string][] = [['', 'Automatic'], ['tiny', 'Tiny'], ['base', 'Base'], ['small', 'Small'], ['medium', 'Medium'], ['large-v3-turbo', 'Large v3 Turbo'], ['large-v3', 'Large v3']];
  const modes: [string, string, string][] = [['impact', 'Impact', 'Short phrases of 1–3 words'], ['word', 'Word', 'One word at a time'], ['line', 'Line', 'Full lyric lines']];

  let updates = $state<{ check: boolean; current: string } | null>(null);
  let updateNote = $state('');
  let checking = $state(false);
  onMount(() => { void updateSettings().then((next) => { if (live) updates = next; }).catch(() => {}); });
  async function checkNow() {
    checking = true; updateNote = '';
    try {
      const found = await checkUpdate(true);
      if (!live) return;
      if (found) { updateNote = `Aletheia ${found.version} is available.`; onupdate?.(found); }
      else updateNote = 'You have the newest version.';
    } catch (failure) { if (live) updateNote = String(failure); }
    finally { if (live) checking = false; }
  }
  let fetching = $state<WhisperDownload | null>(null);
  let fetchError = $state('');
  const label = (id: string) => models.find(([key]) => key === id)?.[1] ?? id;
  const megabytes = (bytes: number) => `${Math.round(bytes / 1e6)} MB`;
  async function fetchModel(id: string, bytes: number) {
    fetchError = '';
    fetching = { id, done: 0, total: bytes, stage: 'download' };
    try { const next = await downloadWhisperModel(id); if (live) view = next; }
    catch (failure) { if (live) fetchError = String(failure); }
    finally { if (live) fetching = null; }
  }
  onMount(() => onWhisperDownload((progress) => { if (fetching?.id === progress.id) fetching = progress; }));

  onMount(() => {
    const previousFocus = document.activeElement;
    dialog.focus();
    void preferences()
      .then((loaded) => { if (live) view = loaded; })
      .catch((failure) => { if (live) error = String(failure); });
    return () => {
      live = false;
      clearTimeout(notification);
      if (previousFocus instanceof HTMLElement && previousFocus.isConnected) previousFocus.focus();
    };
  });

  type DiscordPrefs = Prefs & { discord_presence?: boolean; discord_reset_timer?: boolean };

  function discordFlag(field: 'discord_presence' | 'discord_reset_timer', fallback: boolean): boolean {
    const current = view?.prefs as DiscordPrefs | undefined;
    return current?.[field] ?? fallback;
  }

  function saveDiscord(field: 'discord_presence' | 'discord_reset_timer', value: boolean) {
    if (!view) return;
    (view.prefs as DiscordPrefs)[field] = value;
    void persist(setPreferences({ [field]: value } as Partial<Prefs>));
  }

  function save<K extends keyof Prefs>(field: K, value: Prefs[K]) {
    if (!view) return;
    view.prefs[field] = value;
    void persist(setPreferences({ [field]: value }));
  }

  async function persist(request: Promise<PrefsView>, reset = false) {
    const order = ++sequence;
    ++pending;
    error = '';
    saved = false;
    clearTimeout(notification);
    try {
      const result = await request;
      onchange(result.prefs);
      if (live && order === sequence) {
        view = result;
        if (reset) topbar = 'dark';
        saved = true;
        notification = setTimeout(() => (saved = false), 1400);
      }
    } catch (failure) {
      if (live && order === sequence) {
        error = String(failure);
        const current = await preferences().catch(() => null);
        if (live && order === sequence && current) view = current;
      }
    } finally {
      if (live) --pending;
    }
  }

  function handleKeys(event: KeyboardEvent) {
    event.stopPropagation();
    if (event.key === 'Escape') {
      event.preventDefault();
      onclose();
    } else if (event.key === 'Tab') {
      const focusable = Array.from(dialog.querySelectorAll<HTMLElement>('button:not(:disabled), select:not(:disabled), input:not(:disabled)'));
      const first = focusable[0];
      const last = focusable.at(-1);
      if (event.shiftKey && (event.target === first || event.target === dialog)) {
        event.preventDefault();
        last?.focus();
      } else if (!event.shiftKey && event.target === last) {
        event.preventDefault();
        first?.focus();
      }
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={onclose}>
  <div class="sheet float-surface centered" use:liquid={{ radius: 12, blur: 7 }} role="dialog" aria-modal="true" aria-label="Preferences" tabindex="-1" bind:this={dialog}
    onclick={(event) => event.stopPropagation()} onkeydown={handleKeys}>
    <div class="head">
      <strong>Preferences</strong>
      {#if pending}<span class="val" role="status">Saving…</span>{:else if saved}<span class="ok" role="status">Saved</span>{/if}
      <button class="ib" onclick={onclose} aria-label="Close preferences">✕</button>
    </div>
    {#if view}
      <h4>Interface</h4>
      <label>Interface scale <span class="val">{Math.round(view.prefs.ui_scale * 100)}%</span>
        <input type="range" min="0.8" max="1.5" step="0.05" value={view.prefs.ui_scale}
          onchange={(event) => save('ui_scale', event.currentTarget.valueAsNumber)} />
      </label>
      <label>Accent colour
        <select value={view.prefs.accent} onchange={(event) => save('accent', Number(event.currentTarget.value))}>
          {#each accents as name, index (name)}<option value={index}>{name}</option>{/each}
        </select>
      </label>
      <label>Open on page
        <select value={view.prefs.start_page} onchange={(event) => save('start_page', Number(event.currentTarget.value))}>
          {#each pages as name, index (name)}<option value={index}>{name}</option>{/each}
        </select>
      </label>
      <label class="check"><input type="checkbox" checked={view.prefs.show_media_pool}
        onchange={(event) => save('show_media_pool', event.currentTarget.checked)} /> Show media pool on the Edit page</label>
      <label class="check"><input type="checkbox" checked={view.prefs.reduce_motion}
        onchange={(event) => save('reduce_motion', event.currentTarget.checked)} /> Reduce interface motion</label>
      <label class="check"><input type="checkbox" checked={view.prefs.ambient_motion}
        onchange={(event) => save('ambient_motion', event.currentTarget.checked)} /> Ambient background animation</label>
      <label class="check"><input type="checkbox" checked={view.prefs.startup_orb}
        onchange={(event) => save('startup_orb', event.currentTarget.checked)} /> Show startup animation</label>
      {#if updates}
        <label class="check"><input type="checkbox" checked={updates.check}
          onchange={async (event) => { const box = event.currentTarget; try { updates = await setUpdateCheck(box.checked); } catch (failure) { box.checked = !box.checked; error = String(failure); } }} /> Check for updates once a day</label>
        <div class="downloads">
          <span class="val">Version {updates.current}</span>
          <button class="ib" onclick={checkNow} disabled={checking}>{checking ? 'Checking…' : 'Check for updates'}</button>
          {#if updateNote}<span class="val" role="status">{updateNote}</span>{/if}
        </div>
      {/if}

      <h4>Playback</h4>
      <label class="check"><input type="checkbox" checked={view.prefs.lite_preview}
        onchange={(event) => save('lite_preview', event.currentTarget.checked)} /> Lite preview</label>
      <label class="check"><input type="checkbox" checked={view.prefs.start_muted}
        onchange={(event) => save('start_muted', event.currentTarget.checked)} /> Start with preview audio muted</label>
      <label>Arrow-key step
        <select value={view.prefs.seek_step} onchange={(event) => save('seek_step', Number(event.currentTarget.value))}>
          {#each steps as step (step)}<option value={step}>{step.toFixed(2)} s</option>{/each}
        </select>
      </label>

      <h4>Timeline</h4>
      <label>Video track height <span class="val">{Math.round(view.prefs.video_lane_height)} px</span>
        <input type="range" min="112" max="280" step="1" value={view.prefs.video_lane_height}
          onchange={(event) => save('video_lane_height', event.currentTarget.valueAsNumber)} />
      </label>
      <label>Audio track height <span class="val">{Math.round(view.prefs.audio_lane_height)} px</span>
        <input type="range" min="40" max="96" step="1" value={view.prefs.audio_lane_height}
          onchange={(event) => save('audio_lane_height', event.currentTarget.valueAsNumber)} />
      </label>

      <h4>Captions (Whisper)</h4>
      <div class="found" class:ok={view.speech}>{view.speech ? `Whisper found · ${view.models.join(', ') || 'no models'}` : 'Whisper not found. Place the speech folder beside Aletheia.exe.'}</div>
      <label>Model
        <select value={view.prefs.whisper_model} onchange={(event) => save('whisper_model', event.currentTarget.value)}>
          {#each models as [id, name]}<option value={id} disabled={!!id && !view.models.includes(name) && !(['medium', 'large-v3'].includes(id) && view.models.includes('Large v3 Turbo'))}>{name}</option>{/each}
        </select>
      </label>
      {#if view.downloads?.length}
        <div class="downloads" role="group" aria-label="Download Whisper models">
          {#each view.downloads as [id, bytes] (id)}
            {#if fetching?.id === id}
              <span class="val">{fetching.stage === 'verify' ? 'Checking…' : `${label(id)}: ${Math.floor(100 * fetching.done / Math.max(1, fetching.total))}%`}</span>
              <button class="ib" onclick={() => cancelWhisperDownload()}>Cancel</button>
            {:else}
              <button class="ib" disabled={!!fetching} onclick={() => fetchModel(id, bytes)}>Download {label(id)} ({megabytes(bytes)})</button>
            {/if}
          {/each}
        </div>
        {#if fetchError}<div class="found">{fetchError}</div>{/if}
      {/if}
      <label>Language <input value={view.prefs.language}
        onchange={(event) => save('language', event.currentTarget.value)} placeholder="auto, en, ja…" /></label>
      <div class="field" role="group" aria-label="Caption style">Caption style
        <div class="seg" use:trackChoice>
          {#each modes as [id, name, hint] (id)}
            <button class:on={view.prefs.caption_mode === id} aria-pressed={view.prefs.caption_mode === id}
              title={hint} onclick={() => save('caption_mode', id)}>{name}</button>
          {/each}
        </div>
      </div>
      <label>Lead-in <span class="val">{view.prefs.lead_in.toFixed(2)} s</span>
        <input type="range" min="0" max="0.5" step="0.01" value={view.prefs.lead_in}
          onchange={(event) => save('lead_in', event.currentTarget.valueAsNumber)} />
      </label>
      <label class="check"><input type="checkbox" checked={view.prefs.word_alignment}
        onchange={(event) => save('word_alignment', event.currentTarget.checked)} /> Word-level alignment</label>

      <h4>Saving &amp; export</h4>
      <label>Autosave every
        <select value={view.prefs.autosave_seconds} onchange={(event) => save('autosave_seconds', Number(event.currentTarget.value))}>
          {#if !autosaves.includes(view.prefs.autosave_seconds)}
            <option value={view.prefs.autosave_seconds}>{view.prefs.autosave_seconds} s</option>
          {/if}
          {#each autosaves as seconds (seconds)}<option value={seconds}>{seconds} s</option>{/each}
        </select>
      </label>
      <label class="check"><input type="checkbox" checked={view.prefs.hardware_export}
        onchange={(event) => save('hardware_export', event.currentTarget.checked)} /> Use hardware encoding when available</label>

      <h4>Discord</h4>
      <label class="check"><input type="checkbox" checked={discordFlag('discord_presence', true)}
        onchange={(event) => saveDiscord('discord_presence', event.currentTarget.checked)} /> Show activity on Discord</label>
      <label class="check"><input type="checkbox" checked={discordFlag('discord_reset_timer', false)}
        disabled={!discordFlag('discord_presence', true)}
        onchange={(event) => saveDiscord('discord_reset_timer', event.currentTarget.checked)} /> Restart Discord timer on activity change</label>

      <h4>Look</h4>
      <div class="field">Title bar
        <div class="seg" use:trackChoice>
          <button class:on={topbar !== 'light'} aria-pressed={topbar !== 'light'} onclick={() => (topbar = 'dark')}>Dark</button>
          <button class:on={topbar === 'light'} aria-pressed={topbar === 'light'} onclick={() => (topbar = 'light')}>Light</button>
        </div>
      </div>
      <button class="ib restore" onclick={() => void persist(restorePreferences(), true)}>Restore defaults</button>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{:else if !view}<p class="val" role="status">Loading preferences…</p>{/if}
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 30; display: grid; place-items: center; background: rgba(8, 7, 10, .5); }
  .sheet { width: min(440px, calc(100vw - 40px)); max-height: 86cqh; overflow-y: auto; padding: 14px 18px 18px; border-radius: 12px; display: flex; flex-direction: column; gap: 8px;
    background: rgba(35,35,40,.84); border: 1px solid rgba(255, 255, 255, .12); box-shadow: 0 24px 70px rgba(0, 0, 0, .6); }
  .head { display: flex; align-items: center; gap: 8px; }
  .head strong { flex: 1; font-size: 15px; }
  .ok { color: #8fd6a8; font-size: 12px; }
  h4 { margin: 10px 0 0; font-size: 11px; text-transform: uppercase; letter-spacing: .06em; color: var(--muted); }
  label, .field { display: flex; flex-direction: column; gap: 5px; font-size: 12px; color: var(--soft); }
  label.check { flex-direction: row; align-items: center; gap: 8px; }
  .val { color: var(--muted); }
  select, input:not([type]) { height: 30px; padding: 0 8px; border-radius: 6px; border: 1px solid rgba(255, 255, 255, .14); background: #1a1a1e; color: var(--text); font: inherit; }
  input:is([type=range],[type=checkbox]) { accent-color: var(--rose); }
  input[type=range] { height: 16px; margin-block: 2px; }
  .sheet:focus { outline: none; }
  .check { transition: color .1s; }
  .check:hover, .check:focus-within { color: var(--text); }
  .found { font-size: 12px; padding: 8px 10px; border-radius: 6px; background: rgba(196, 70, 110, .12); color: #f2c4d3; }
  .found.ok { background: rgba(80, 160, 110, .14); color: #b9e8c9; }
  .restore { align-self: flex-start; margin-top: 6px; }
  .error { color: var(--rose); margin: 4px 0; }
  :is(input, select):focus-visible { outline: 1px solid var(--rose); outline-offset: 2px; }
  .seg { display: flex; gap: 2px; padding: 2px; border-radius: 8px; background: #1a1a1e; }
  .seg button { flex: 1; height: 28px; border: 0; border-radius: 6px; background: transparent; color: var(--soft); }
  .seg button.on { background: var(--wine); color: #fff; }
  .downloads { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
</style>
