<script lang="ts">
  import { pickLine } from './lyricSelection';
  // The Lyrics page: the lines with their timings, and the online checker.
  // On open it guesses the song, searches, picks the likeliest match and
  // lines it up with the transcript, so usually the user only reviews.
  import { onDestroy, onMount } from 'svelte';
  import {
    cancelCaptions, discardLyricsDraft, lyricCheck, lyricGuess, lyricSearch, transcribeLyrics,
    type Correction, type Edit, type ItemId, type LyricAction, type LyricMatch, type ProjectView,
    type WhisperDraft, type WhisperSource,
  } from './api';
  import { shortTime } from './time';

  let { project, playhead = $bindable(0), selected = $bindable(null), chosenLines = $bindable([]), anchor = $bindable(null), onedit, onaudition, onprefs, onapply, onwrite }: {
    project: ProjectView; playhead: number; selected: ItemId | null; chosenLines: number[]; anchor: number | null; onedit: (edit: Edit) => Promise<boolean>;
    onaudition: (start: number, end: number) => void; onprefs: () => void; onapply: (id: number) => Promise<void>;
    onwrite: (lines: { start: number; end: number; text: string }[]) => Promise<void>;
  } = $props();

  // Write lyrics by hand: paste the words, then tap along or spread them.
  let written = $state('');
  let taps = $state<number[]>([]);
  let tapping = $state(false);
  let timed = $state<{ start: number; end: number; text: string }[] | null>(null);
  let writing = $state(false);
  const writtenLines = $derived(written.split(/\r?\n/).map((line) => line.trim()).filter(Boolean));

  function startTapping() {
    taps = [];
    timed = null;
    tapping = true;
    onaudition(playhead, project.duration);
  }

  function tap() {
    if (!tapping) return;
    taps = [...taps, playhead];
    // One tap starts each line; one more ends the last line.
    if (taps.length > writtenLines.length) {
      tapping = false;
      timed = writtenLines.map((text, i) => ({ text, start: taps[i], end: Math.max(taps[i + 1], taps[i] + 0.05) }));
    }
  }

  function spreadEvenly() {
    tapping = false;
    const n = writtenLines.length;
    const end = project.duration;
    const shortest = 0.05;
    if (!n) return;
    if (end < n * shortest) { message = `The clip is too short for ${n} lines.`; return; }
    // From the playhead, unless the lines can't fit after it.
    let from = playhead < end - 1 ? playhead : 0;
    if (end - from < n * shortest) from = 0;
    const step = (end - from) / n;
    // Prefer 0.2 s between starts, but never more than an even share.
    const gap = Math.min(0.2, step);
    const beats = project.beats.filter((beat) => beat >= from && beat <= end).sort((a, b) => a - b);
    // The beat nearest `even` among those inside lo..hi, by binary search.
    const snap = (even: number, lo: number, hi: number) => {
      const target = Math.min(hi, Math.max(lo, even));
      let a = 0, b = beats.length;
      while (a < b) { const m = (a + b) >> 1; if (beats[m] < target) a = m + 1; else b = m; }
      const after = a < beats.length && beats[a] <= hi ? beats[a] : null;
      const before = a > 0 && beats[a - 1] >= lo ? beats[a - 1] : null;
      if (after === null) return before;
      if (before === null) return after;
      return Math.abs(after - even) < Math.abs(before - even) ? after : before;
    };
    // Snap to beats, but leave room for every line still to come.
    const starts: number[] = [];
    for (let i = 0; i < n; i++) {
      const even = from + i * step;
      const lo = i === 0 ? from : starts[i - 1] + gap;
      const hi = end - (n - i) * gap;
      starts.push(i === 0 ? from : snap(even, lo, hi) ?? Math.min(hi, Math.max(lo, even)));
    }
    timed = writtenLines.map((text, i) => {
      const next = i + 1 < n ? starts[i + 1] : end;
      return { text, start: starts[i], end: Math.min(end, Math.max(next, starts[i] + shortest)) };
    });
  }

  async function applyWritten() {
    if (!timed?.length) return;
    writing = true;
    try { await onwrite(timed); timed = null; taps = []; }
    catch (error) { message = String(error); }
    finally { writing = false; }
  }

  let query = $state('');
  let title = $state('');
  let seconds = $state<number | null>(null);
  let found = $state<LyricMatch[]>([]);
  let chosen = $state<number | null>(null);
  let corrections = $state<(Correction & { on: boolean })[]>([]);
  let ratio = $state<number | null>(null);
  let busy = $state<string | null>(null);
  let message = $state<string | null>(null);
  let source = $state('timeline');
  // Whose words: Whisper's own, or the published lyrics timed to the audio.
  let words = $state<'whisper' | 'published'>('whisper');
  let synced = $state(false);
  let transcribing = $state(false);
  let applying = $state(false);
  let transcript = $state<WhisperDraft | null>(null);
  let whisperMessage = $state('');
  let active = true;
  let filter = $state('all');
  let timingPercent = $state<number | undefined>(100);
  export function revealSelection() { filter = 'all'; }
  let offset = $state<number | undefined>(0);
  let look = $state('');
  let changing = $state(false);
  const timeFields = ['start', 'end'] as const;
  const locked = $derived(!!project.tracks?.lock_lyrics);
  const lines = $derived(project.lyrics.map((cue, index) => ({ cue, index })).filter(({ cue }) =>
    filter === 'all' || (filter === 'unreviewed' && !cue.reviewed) ||
    (filter === 'confidence' && !cue.reviewed && cue.confidence != null && cue.confidence < 70) ||
    (filter === 'estimated' && !cue.reviewed && !!cue.estimated)));
  const activeLine = $derived(selected?.kind === 'lyric' ? project.lyrics[selected.index] : null);
  const indices = $derived(chosenLines.length ? chosenLines : selected?.kind === 'lyric' ? [selected.index] : []);

  const match = $derived(chosen === null ? null : found[chosen]);
  const picked = $derived(corrections.filter((c) => c.on));

  onMount(async () => {
    try {
      const guess = await lyricGuess();
      seconds = guess.seconds;
      title = guess.query.title;
      query = [guess.query.artist, guess.query.title].filter(Boolean).join(' ');
      if (query) await search();
      else message = "I couldn't tell the song's name. Type it above and search.";
    } catch (error) {
      message = String(error);
    }
  });

  onDestroy(() => {
    active = false;
    if (transcribing) void cancelCaptions();
    if (transcript) void discardLyricsDraft(transcript.id);
  });

  let whisperPanel: HTMLDetailsElement;
  export async function generateTrack(index: number) {
    if (locked || !project.mixer.tracks.some((track) => track.index === index)) return;
    source = String(index);
    whisperPanel.open = true;
    await transcribe();
  }

  async function transcribe() {
    if (transcribing || locked) return;
    transcribing = true;
    whisperMessage = '';
    const chosenSource: WhisperSource = source === 'timeline' || source === 'music'
      ? { kind: source } : { kind: 'track', index: Number(source) };
    try {
      if (transcript) await discardLyricsDraft(transcript.id);
      transcript = null;
      const usePublished = words === 'published' && match;
      const draft = await transcribeLyrics(chosenSource, usePublished ? { plain: match.plain, synced: match.synced } : undefined);
      if (active) { transcript = draft; synced = !!usePublished; }
      else await discardLyricsDraft(draft.id);
    } catch (failure) { if (active) whisperMessage = String(failure); }
    finally { if (active) transcribing = false; }
  }

  async function finishDraft(keep: boolean) {
    if (!transcript || applying) return;
    applying = true;
    const id = transcript.id;
    try {
      if (keep) {
        await onapply(id);
        clearSelection();
        corrections = [];
      } else await discardLyricsDraft(id);
      transcript = null;
    } catch (failure) { whisperMessage = String(failure); }
    finally { applying = false; }
  }

  async function search() {
    if (!query.trim() || busy) return;
    busy = 'Searching the lyrics database…';
    message = null;
    corrections = [];
    ratio = null;
    try {
      const result = await lyricSearch(query, title || query, seconds);
      found = result.found;
      chosen = result.best;
      if (!found.length) message = 'No published lyrics found. Try the artist and title, spelled out.';
      else if (project.lyrics.length) await check();
    } catch (error) {
      message = String(error);
    } finally {
      busy = null;
    }
  }

  async function check() {
    if (!match) return;
    busy = 'Lining the words up with your transcript…';
    try {
      const result = await lyricCheck(match);
      ratio = result.check.match_ratio;
      corrections = result.check.corrections.map((c) => ({ ...c, on: true }));
      if (ratio < 0.4) {
        message = "These lyrics don't look like the same song. Pick another match or search again.";
        corrections.forEach((c) => (c.on = false));
      } else if (!corrections.length) message = 'Your lyrics already match the published words.';
      else message = null;
    } finally {
      busy = null;
    }
  }

  async function apply() {
    if (!picked.length || locked) return;
    const entries = picked;
    await onedit({ op: 'texts', changes: entries.map((c) => [c.index, c.after]), expected: entries.map((c) => [c.index, c.before]) });
    corrections = [];
    message = null;
  }

  function jump(index: number) {
    const line = project.lyrics[index];
    if (!line) return;
    playhead = line.start;
    selected = line.id;
  }

  function clearSelection() {
    chosenLines = [];
    anchor = null;
    selected = null;
  }

  function pick(index: number, event: MouseEvent) {
    const next = pickLine(indices, anchor, index, lines.map(line => line.index), event.ctrlKey || event.metaKey, event.shiftKey);
    anchor = next.anchor;
    chosenLines = next.indices;
    if (next.active === index) jump(index);
    else selected = next.active === null ? null : project.lyrics[next.active].id;
  }

  async function editAction(action: LyricAction, reset = false) {
    if (locked || changing) return;
    changing = true;
    try {
      if (!await onedit({ op: 'lyrics', action })) return;
      if (reset) clearSelection();
      if (action.kind === 'add') {
        const index = project.lyrics.reduce((found, line, index) => line.start === action.at && !line.name ? index : found, -1);
        if (index >= 0) { chosenLines = [index]; jump(index); }
      }
    } finally { changing = false; }
  }

  function selectVisible() {
    chosenLines = lines.map((line) => line.index);
    anchor = chosenLines[0] ?? null;
    if (anchor !== null) jump(anchor);
  }

  export function handleKey(event: KeyboardEvent) {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'a') {
      event.preventDefault();
      selectVisible();
      return true;
    }
    if ((event.key === 'Delete' || event.key === 'Backspace') && indices.length) {
      event.preventDefault();
      if (!locked) void editAction({ kind: 'delete', indices }, true);
      return true;
    }
    if (event.key === 'Escape' && indices.length) { clearSelection(); return true; }
    return false;
  }
</script>

<section class="lyrics glass enter" aria-label="Lyrics">
  <div class="bar"><span>Lyrics</span><span>{project.lyrics.length} {project.lyrics.length === 1 ? 'line' : 'lines'}</span></div>
  <details class="transcribe write">
    <summary>Write lyrics yourself</summary>
    <p class="note">One line per caption. No AI: you set the timing.</p>
    <textarea bind:value={written} rows="5" placeholder="Paste or type the lyrics here" aria-label="Lyrics to write" disabled={tapping || locked}></textarea>
    <div class="actions">
      {#if tapping}
        <button class="primary" onclick={tap} onkeydown={(event) => { if (event.key === 'Enter') { event.preventDefault(); event.stopPropagation(); tap(); } }}>
          {taps.length < writtenLines.length ? 'Next line' : 'End last line'}
        </button>
        <button class="ib" onclick={() => { tapping = false; taps = []; }}>Cancel</button>
        <span class="note">{taps.length < writtenLines.length ? `${taps.length + 1}/${writtenLines.length}: ${writtenLines[taps.length]}` : 'Tap when the last line ends.'}</span>
      {:else}
        <button class="ib" disabled={!writtenLines.length || locked || project.duration <= 0} onclick={startTapping}
          title="Plays from the playhead. Press Next line (or Enter) as each line starts.">Tap along</button>
        <button class="ib" disabled={!writtenLines.length || locked || project.duration <= 0} onclick={spreadEvenly}
          title="Spaces the lines evenly from the playhead to the end, on beats when the song has them.">Spread evenly</button>
      {/if}
    </div>
    {#if timed}
      <ol class="draft">
        {#each timed as line}
          <li><span class="at">{shortTime(line.start)}</span> {line.text}</li>
        {/each}
      </ol>
      <div class="actions">
        <button class="primary" onclick={applyWritten} disabled={locked || writing}>Use these lyrics</button>
        <button class="ib" onclick={() => (timed = null)} disabled={writing}>Discard</button>
        <span class="note">Replaces the current lyrics. Undo brings them back.</span>
      </div>
    {/if}
  </details>
  <details class="transcribe" bind:this={whisperPanel}>
    <summary>Generate with Whisper</summary>
    <div class="actions">
      <label>Source
        <select bind:value={source} disabled={transcribing}>
          <option value="timeline">Timeline mix</option>
          {#if project.mixer.song}<option value="music">Main song</option>{/if}
          {#each project.mixer.tracks as track (track.index)}<option value={String(track.index)}>{track.name}</option>{/each}
        </select>
      </label>
      <label>Words
        <select bind:value={words} disabled={transcribing}>
          <option value="whisper">What Whisper hears</option>
          <option value="published">Published lyrics</option>
        </select>
      </label>
      <button class="ib" onclick={onprefs}>Settings…</button>
      {#if transcribing}
        <button class="ib" onclick={() => cancelCaptions()}>Cancel Whisper</button>
      {:else}
        <button class="primary" disabled={locked || project.duration <= 0 || applying || (words === 'published' && !match)} onclick={transcribe}>{words === 'published' ? 'Sync lyrics' : 'Transcribe'}</button>
      {/if}
    </div>
    {#if words === 'published'}
      <p class="note">{match
        ? `Uses the words of “${match.title} · ${match.artist}” and times them to the audio. Change the match below.`
        : 'Search for the song below first. The published words are then timed to the audio.'}</p>
    {/if}
    {#if transcribing}<p class="busy" role="status">Transcribing audio…</p>{/if}
    {#if whisperMessage}<p class="note" role="status">{whisperMessage}</p>{/if}
    {#if transcript}
      <p class="note">{transcript.count} {synced ? 'synced' : 'generated'} {transcript.count === 1 ? 'line' : 'lines'}. Applying replaces the current lyrics.{synced ? ' Lines Whisper could not hear were placed from the published timing; the Estimated and Low confidence filters show them.' : ''}{transcript.skipped ? ` ${transcript.skipped} published ${transcript.skipped === 1 ? 'line falls' : 'lines fall'} outside this audio and ${transcript.skipped === 1 ? 'was' : 'were'} left out.` : ''}</p>
      <ol class="draft">
        {#each transcript.lines as line}
          <li><span class="at">{shortTime(line.start)}</span> {line.text}</li>
        {/each}
      </ol>
      <div class="actions">
        <button class="primary" onclick={() => finishDraft(true)} disabled={locked || applying}>Apply transcript</button>
        <button class="ib" onclick={() => finishDraft(false)} disabled={applying}>Discard transcript</button>
      </div>
    {/if}
  </details>
  <div class="checker">
    <form onsubmit={(e) => { e.preventDefault(); title = query; search(); }}>
      <input bind:value={query} placeholder="Song title and artist" aria-label="Song to check against" />
      <button class="primary" disabled={!!busy || !query.trim()}>Search</button>
    </form>
    {#if found.length}
      <label class="pick">
        <span>Match</span>
        <select value={chosen ?? 0} onchange={(e) => { chosen = Number(e.currentTarget.value); check(); }}>
          {#each found as f, i (f.id)}
            <option value={i}>{f.title} · {f.artist}{f.duration ? ` · ${shortTime(f.duration)}` : ''}</option>
          {/each}
        </select>
        {#if ratio !== null}<span class="ratio" class:low={ratio < 0.4}>{Math.round(ratio * 100)}% match</span>{/if}
      </label>
    {/if}
    {#if busy}<p class="busy"><i></i>{busy}</p>{/if}
    {#if message}<p class="note">{message}</p>{/if}
    {#if corrections.length}
      <ul class="fixes">
        {#each corrections as c (c.index)}
          <li>
            <label>
              <input type="checkbox" bind:checked={c.on} />
              <span class="line">
                <button type="button" class="at" onclick={() => jump(c.index)}>{shortTime(project.lyrics[c.index]?.start ?? 0)}</button>
                <s>{c.before}</s>
                <b>{c.after}</b>
              </span>
            </label>
          </li>
        {/each}
      </ul>
      <button class="primary apply" onclick={apply} disabled={!picked.length || locked}>Apply {picked.length} correction{picked.length === 1 ? '' : 's'}</button>
    {/if}
    <p class="credit">Lyrics from LRCLIB. Only the song name is sent.</p>
  </div>
  <div class="actions editor-actions">
    <label>Filter
      <select bind:value={filter} onchange={clearSelection}>
        <option value="all">All</option><option value="unreviewed">Unreviewed</option><option value="confidence">Low confidence</option><option value="estimated">Estimated</option>
      </select>
    </label>
    <button class="ib" onclick={selectVisible} disabled={!lines.length}>Select visible</button>
    <button class="ib" onclick={() => editAction({ kind: 'add', at: playhead }, true)} disabled={locked || changing}>Add line</button>
    <button class="ib" onclick={() => editAction({ kind: 'merge', indices }, true)} disabled={locked || changing || indices.length < 2}>Merge</button>
    <button class="ib" onclick={() => editAction({ kind: 'delete', indices }, true)} disabled={locked || changing || !indices.length}>Delete</button>
  </div>
  <ol class="lines">
    {#each lines as { cue, index } (index)}
      <li class:on={indices.includes(index)}>
        <button aria-pressed={indices.includes(index)} onclick={(event) => pick(index, event)}>
          <span class="at">{shortTime(cue.start)}</span><span>{cue.name || 'Empty line'}</span>
          {#if cue.reviewed}<span class="review-state">Reviewed</span>
          {:else if cue.estimated}<span class="review-state">Estimated{cue.confidence != null ? ` · ${cue.confidence}%` : ''}</span>
          {:else if cue.confidence != null}<span class="review-state">{cue.confidence}%</span>{/if}
        </button>
      </li>
    {/each}
  </ol>
  {#if activeLine?.id}
    {@const item = activeLine.id}
    <div class="line-edit">
      <label for="cue-text">Line text</label>
      <textarea id="cue-text" value={activeLine.name} rows="2" disabled={locked}
        onchange={(event) => onedit({ op: 'set', item, key: 'text', value: event.currentTarget.value })}></textarea>
      <div class="actions">
        {#each timeFields as bound (bound)}
          <label>{bound === 'start' ? 'Start (s)' : 'End (s)'}
            <input type="number" min="0" max="36000" step="0.01" value={activeLine[bound]} disabled={locked}
              onchange={(event) => {
                const value = event.currentTarget.valueAsNumber;
                if (Number.isFinite(value)) onedit({ op: 'set', item, key: bound, value });
              }} />
          </label>
        {/each}
        <button class="ib" onclick={() => onaudition(activeLine!.start, activeLine!.end)}>Audition</button>
        <button class="ib" onclick={() => editAction({ kind: 'review', indices, reviewed: !activeLine!.reviewed })} disabled={locked || changing}>
          {activeLine.reviewed ? 'Mark unreviewed' : 'Mark reviewed'}
        </button>
      </div>
    </div>
  {/if}
  {#if project.lyrics.length}
    <details class="transcribe">
      <summary>Timing & looks</summary>
      <div class="actions">
        <label>Shift (s) <input type="number" step="0.05" min="-36000" max="36000" bind:value={offset} disabled={locked} /></label>
        <button class="ib" disabled={locked || changing || !offset || !indices.length}
          onclick={() => editAction({ kind: 'shift', indices, seconds: offset ?? 0 })}>Shift selected</button>
        <button class="ib" disabled={locked || changing || !offset}
          onclick={() => editAction({ kind: 'shift', indices: project.lyrics.map((_, index) => index), seconds: offset ?? 0 })}>Shift all</button>
      </div>
      <div class="actions">
        <button class="ib" disabled={locked || changing || !activeLine || !indices.length}
          title="Move the active line to the playhead and keep the spacing of selected lines"
          onclick={() => activeLine && editAction({ kind: 'shift', indices, seconds: playhead - activeLine.start })}>Align start to playhead</button>
        <label>Duration (%) <input type="number" min="0.01" step="0.1" bind:value={timingPercent} disabled={locked} /></label>
        <button class="ib" disabled={locked || changing || !indices.length || !timingPercent || timingPercent <= 0 || timingPercent === 100}
          title="Scale the selected lines and gaps around the earliest selected start"
          onclick={() => editAction({ kind: 'stretch', indices, factor: (timingPercent ?? 100) / 100 })}>Stretch selected</button>
      </div>
      {#if project.text_looks?.length}
        <div class="actions">
          <label>Look <select bind:value={look}><option value="">Main style</option>
            {#each project.text_looks as name, index}<option value={String(index)}>{name}</option>{/each}
          </select></label>
          <button class="ib" disabled={locked || changing || !indices.length}
            onclick={() => editAction({ kind: 'assign_look', indices, look: look === '' ? null : Number(look) })}>Assign to selected</button>
          <button class="ib" disabled={locked || changing || indices.length < 2}
            onclick={() => editAction({ kind: 'mix_looks', indices })}>Mix looks</button>
        </div>
      {/if}
    </details>
  {/if}
</section>

<style>
  .lyrics { overflow-y: auto; width: 460px; flex: none; display: flex; flex-direction: column; min-height: 0; }
  .bar { height: 34px; flex: none; display: flex; align-items: center; justify-content: space-between; padding: 0 12px; border-bottom: 1px solid var(--hair); color: var(--muted); }
  .checker { padding: 12px; display: flex; flex-direction: column; gap: 10px; border-bottom: 1px solid var(--hair); max-height: 60%; overflow-y: auto; }
  .transcribe { flex: none; margin: 6px 12px; padding-bottom: 4px; border-bottom: 1px solid var(--hair); }
  .transcribe summary { cursor: pointer; color: var(--soft); padding: 4px 0; }
  .write { display: grid; gap: 6px; }
  .write textarea { width: 100%; box-sizing: border-box; resize: vertical; border-radius: 6px; border: 1px solid #2c2c31; background: #141416; color: var(--text); font: inherit; padding: 6px 8px; }
  .actions { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .actions label { display: inline-flex; align-items: center; gap: 4px; color: var(--soft); }
  .editor-actions { column-gap: 3px; }
  .editor-actions button { padding-inline: 5px; }
  .actions select { max-width: 190px; }
  .editor-actions { padding: 6px 12px; }
  .draft { margin: 4px 0; padding: 4px 8px; list-style: none; max-height: 86px; overflow: auto; }
  .draft li { padding: 2px 0; }
  .line-edit { display: grid; gap: 4px; padding: 6px 12px; color: var(--soft); }
  .line-edit textarea, .actions input { border-radius: 6px; border: 1px solid #2c2c31; background: #141416; color: var(--text); font: inherit; padding: 4px 6px; }
  .actions input { width: 64px; }
  .review-state { margin-left: auto; color: var(--muted); white-space: nowrap; }
  form { display: flex; gap: 6px; }
  form input, select { flex: 1; min-width: 0; height: 30px; padding: 0 10px; border-radius: 7px; border: 1px solid #2c2c31; background: #141416; color: var(--text); font: inherit; }
  form input:focus { outline: none; border-color: var(--wine); }
  .primary { height: 30px; padding: 0 14px; border: 0; border-radius: 7px; background: var(--wine); color: #fff; font-weight: 600; }
  .primary:disabled { opacity: .5; }
  .pick { display: flex; align-items: center; gap: 8px; color: var(--muted); }
  .ratio { color: #8fd6ac; white-space: nowrap; }
  .ratio.low { color: var(--rose); }
  .busy { margin: 0; display: flex; align-items: center; gap: 8px; color: var(--soft); }
  .busy i { width: 8px; height: 8px; border-radius: 50%; background: var(--rose); animation: pulse 1s ease-in-out infinite; }
  @keyframes pulse { 50% { opacity: .3; transform: scale(.7) } }
  .note { margin: 0; color: var(--soft); line-height: 1.45; }
  .fixes { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .fixes label { display: flex; gap: 8px; align-items: flex-start; }
  .fixes input { margin-top: 3px; accent-color: var(--wine); }
  .line { display: flex; flex-wrap: wrap; gap: 4px 8px; align-items: baseline; }
  s { color: var(--muted); }
  b { color: #f2d6e0; font-weight: 600; }
  .at { border: 0; padding: 0; background: none; color: var(--rose); font: inherit; font-size: 11px; font-variant-numeric: tabular-nums; }
  .apply { align-self: flex-start; }
  .credit { margin: 0; font-size: 11px; color: var(--muted); }
  .lines { min-height: 64px; list-style: none; margin: 0; padding: 6px; overflow-y: auto; flex: 1; }
  .lines button { width: 100%; display: flex; gap: 10px; padding: 6px 8px; border: 0; border-radius: 6px; background: transparent; color: var(--soft); text-align: left; }
  .lines button:hover { background: #26262b; }
  .lines li.on button { background: rgba(110, 38, 61, .45); color: #fff; }
  .lines .at { flex: none; width: 44px; }
</style>
