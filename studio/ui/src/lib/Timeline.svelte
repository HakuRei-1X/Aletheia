<script lang="ts">
  import { pickLine, shiftGroup } from './lyricSelection';
  import { onDestroy, untrack } from 'svelte';
  import { overviewWindow, followPosition, SourceQueue, decodeStrip, dragFade, fadeHandles, hitFade, paintFades, paintStrip, sourceStart, type Fades } from './timelineMedia';
  import { inTauri, filmstrip, drag as dragTo, waveform, type Edit, type Handle, type Item, type ItemId, type ProjectView } from './api';
  import { shortTime, timecode } from './time';
  import { timelinePointer } from './timelinePointer';
  import { createHold } from './heldEdit';

  let {
    project,
    sessionId,
    playing,
    playhead = $bindable(0),
    selected = $bindable(null),
    chosenLines = $bindable([]),
    lyricAnchor = $bindable(null),
    onselectlyrics,
    scrubbing = $bindable(false),
    tool = 'select',
    snap = true,
    snapBeats = false,
    videoHeight = 176,
    audioHeight = 48,
    onedit,
    ondropfiles,
    oncontext,
  }: {
    project: ProjectView | null;
    sessionId: number;
    playing: boolean;
    playhead: number;
    selected: ItemId | null;
    chosenLines: number[];
    lyricAnchor: number | null;
    onselectlyrics: (open: boolean) => void;
    scrubbing?: boolean;
    tool?: 'select' | 'blade';
    snap?: boolean;
    snapBeats?: boolean;
    videoHeight?: number;
    audioHeight?: number;
    onedit: (edit: Edit) => unknown;
    ondropfiles?: (paths: string[], at: number) => void;
    oncontext?: (info: { x: number; y: number; at: number; item: ItemId | null }) => void;
  } = $props();
  let dropAt = $state<number | null>(null);
  const dragged = (e: DragEvent) => e.dataTransfer?.types.includes('application/x-slenvy-paths');

  const RULER = 24;
  let overview = $state(false);
  let follow = $state(true);
  let holdUntil = 0;
  const holdFollow = () => { holdUntil = performance.now() + 1800; };
  type Placed = { item: Item; row: number };
  type Lane = { id: string; name: string; top: number; height: number; rowHeight: number; placed: Placed[]; fill: string; text: string };

  /// Rows: clips use their track; other items take the first free row.
  function pack(items: Item[], byTrack: boolean, oneBased = false): { placed: Placed[]; rows: number } {
    const at = (item: Item) => oneBased ? Math.max(0, item.track - 1) : item.track;
    if (byTrack) {
      const rows = Math.min(8, Math.max(1, ...items.map((i) => at(i) + 1)));
      return { placed: items.map((item) => ({ item, row: Math.min(at(item), 7) })), rows };
    }
    const ends: number[] = [];
    const placed = [...items].sort((a, b) => a.start - b.start).map((item) => {
      let row = ends.findIndex((end) => end <= item.start + 1e-6);
      if (row < 0) { row = ends.length; ends.push(item.end); } else ends[row] = item.end;
      return { item, row };
    });
    return { placed, rows: Math.max(1, ends.length) };
  }

  const lanes = $derived.by<Lane[]>(() => {
    if (!project) return [];
    type Spec = [string, string, Item[], boolean, number, string, string];
    const clips = project.clips;
    const video = project.clip_order?.map(index => clips[index]) ?? clips;
    const spec: Spec[] = [
      ['V1', 'Video', video, true, Math.round(44 * videoHeight / 176), '#2b5f8f', '#eaf2fa'],
      ...(project.effects.length ? [['FX', 'Effects', project.effects, project.effects.some((i) => i.track > 0), 22, '#8a5a1e', '#fff1dc'] as Spec] : []),
      ...(project.images.length ? [['I1', 'Images', project.images, project.images.some((i) => i.track > 0), 26, '#5a4a86', '#efeaff'] as Spec] : []),
      ['T1', 'Lyrics', project.lyrics, project.lyrics.some((i) => i.track > 0), 28, '#6e263d', '#fbe9ef'],
      ['A1', 'Music', project.audio, project.audio.some((i) => i.track > 0), Math.round(44 * audioHeight / 48), '#2f7a53', '#e6f7ec'],
    ];
    let top = RULER;
    return spec.map(([id, name, items, byTrack, rowHeight, fill, text]) => {
      const { placed, rows } = pack(items, byTrack, id !== 'V1');
      const height = rows * rowHeight + 6;
      const lane = { id, name, top, height, rowHeight, placed, fill, text };
      top += height;
      return lane;
    });
  });
  const gaps = $derived.by(() => {
    if (project?.video_gaps) return project.video_gaps;
    const holes: [number, number][] = [];
    let tail = 0;
    for (const clip of [...(project?.clips ?? [])].sort((a, b) => a.start - b.start)) {
      if (clip.start - tail > 0.02) holes.push([tail, clip.start]);
      tail = Math.max(tail, clip.end);
    }
    return holes;
  });
  const laneHeight = $derived.by(() => {
    const last = lanes.at(-1);
    return last ? last.top + last.height : 0;
  });

  let mediaRevision = $state(0);
  const repaint = () => { mediaRevision++; };
  const strips = new SourceQueue(48, async path => decodeStrip(await filmstrip(path)), repaint);
  const waves = new SourceQueue(128, waveform, repaint);
  $effect(() => {
    const visible = (item: Item) => item.end >= scroll && item.start <= scroll + width / pps;
    const clips = project?.clips.filter(visible) ?? [];
    const video = clips.flatMap(item => {
      const ref = item.id && project?.clip_sources?.[item.id.index];
      return ref && (item.end - item.start) * pps >= 12 ? [ref.path] : [];
    });
    if (overview && project?.clip_sources) {
      for (const source of project.clip_sources) video.push(source.path);
    }
    const audio = [...clips, ...(project?.audio.filter(visible) ?? [])].flatMap(i => i.wave ? [i.wave.path] : []);
    strips.update(sessionId, video);
    waves.update(sessionId, audio);
  });
  onDestroy(() => { strips.update(-1, []); waves.update(-1, []); });

  /// Draws an item's waveform inside its box, like the current editor:
  /// one bar per pixel column, the loudest peak in that column.
  function paintWave(g: CanvasRenderingContext2D, item: Item, start: number, end: number, x0: number, x1: number, top: number, h: number, color: string) {
    const ref = item.wave;
    const wave = ref ? waves.get(ref.path) : null;
    if (!ref || !wave || end <= start) return;
    // A left trim moves the source window with the edge; a move keeps it.
    const from = sourceStart(ref, item, start, end);
    const mid = top + h / 2;
    const span = h * 0.46;
    g.fillStyle = color;
    for (let px = Math.max(Math.floor(x0) + 1, 0); px < Math.min(Math.ceil(x1) - 1, width); px++) {
      const t0 = from + (timeAt(px) - start) * ref.rate;
      const t1 = from + (timeAt(px + 1) - start) * ref.rate;
      const a = Math.max(0, Math.floor(t0 * wave.pps));
      const b = Math.min(wave.peaks.length, Math.max(a + 1, Math.floor(t1 * wave.pps)));
      let peak = 0;
      for (let i = a; i < b; i++) if (wave.peaks[i] > peak) peak = wave.peaks[i];
      const level = Math.max(0.5, Math.sqrt(peak / 100) * span);
      g.fillRect(px, mid - level, 1, level * 2);
    }
  }

  let width = $state(0);
  let height = $state(0);
  let timeline = $state<HTMLDivElement>();
  let canvas: HTMLCanvasElement | undefined = $state();
  let zoom = $state(0); // pixels per second, 0 = fit
  let scroll = $state(0); // seconds at the left edge
  let override = $state<{ id: ItemId; start: number; end: number; snapped: [number, string] | null; rows?: number } | null>(null);
  // After a release, the dragged position (and fade) stays drawn until the
  // edited project arrives; dropping it at once flashed the old place.
  // Reactive, so an Undo right after a drag repaints as soon as the project arrives.
  let heldFor = $state<ProjectView | null>(null);
  // An edit answered as failed or unchanged lets go at once; a timer covers
  // one that is never answered. Only the newest hold is released by either.
  const held = createHold(() => release());
  function hold(answer?: unknown) {
    heldFor = project;
    held.hold(answer);
  }
  function release() {
    held.drop();
    heldFor = null;
    override = null;
    fadePreview = null;
  }
  $effect(() => { if (heldFor && project !== heldFor) release(); });
  let tipX = $state(0);
  let hoverCursor = $state('default');

  const duration = $derived(Math.max(project?.full_duration ?? 0, 1));
  const fitZoom = $derived(width > 16 ? (width - 16) / duration : 10);
  const pps = $derived(zoom > 0 ? zoom : fitZoom);
  const visibleSeconds = $derived(Math.max(0, width - 16) / pps);
  const maxScroll = $derived(Math.max(0, duration - visibleSeconds));
  const overviewAt = (px: number) => Math.max(0, Math.min(duration, px / fitZoom));

  const x = (t: number) => (t - scroll) * pps;
  const timeAt = (px: number) => Math.max(0, px / pps + scroll);
  const same = (a: ItemId | null, b: ItemId | null) => !!a && !!b && a.kind === b.kind && a.index === b.index;

  function tickStep(): number {
    for (const step of [0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300]) if (step * pps >= 70) return step;
    return 600;
  }

  const chosenSet = $derived(new Set(chosenLines));
  let chosenKind = $state<'clip' | 'audio' | null>(null);
  let chosenIndices = $state<number[]>([]);
  let itemAnchor = $state<number | null>(null);
  const chosenItemSet = $derived(new Set(chosenIndices));
  function isMultiItem(id: ItemId | null): boolean {
    return !!id && (id.kind === 'clip' || id.kind === 'audio') && chosenKind === id.kind && chosenItemSet.has(id.index) && chosenIndices.length > 1;
  }
  $effect(() => {
    if (!project || (selected?.kind !== 'clip' && selected?.kind !== 'audio')) {
      if (chosenIndices.length) { chosenKind = null; chosenIndices = []; itemAnchor = null; }
      return;
    }
    const available = new Set(
      (selected.kind === 'clip' ? project.clips : project.audio)
        .flatMap((it) => it.id?.kind === selected!.kind ? [it.id.index] : [])
    );
    if (chosenKind !== selected.kind) {
      chosenKind = selected.kind;
      chosenIndices = available.has(selected.index) ? [selected.index] : [];
      itemAnchor = available.has(selected.index) ? selected.index : null;
      return;
    }
    const valid = chosenIndices.filter((i) => available.has(i));
    if (!valid.includes(selected.index) && available.has(selected.index)) {
      chosenIndices = [selected.index];
      itemAnchor = selected.index;
    } else if (valid.length !== chosenIndices.length) {
      chosenIndices = valid;
      if (itemAnchor !== null && !available.has(itemAnchor)) itemAnchor = valid[0] ?? null;
    }
  });
  let marquee = $state<{ x0:number; x1:number; top:number; bottom:number } | null>(null);
  const groupShift = $derived.by(() => {
    if (!project || override?.id.kind !== 'lyric' || !chosenSet.has(override.id.index) || chosenLines.length < 2) return null;
    const source = project.lyrics[override.id.index];
    if (!source || Math.abs((override.end - override.start) - (source.end - source.start)) > 1e-6) return null;
    return shiftGroup(project.lyrics, chosenLines, override.start - source.start);
  });
  function box(lane: Lane, placed: Placed) {
    const id = placed.item.id;
    const grouped = id?.kind === 'lyric' && chosenSet.has(id.index) && groupShift !== null;
    const groupedItems = !!override && isMultiItem(override.id) && id?.kind === override.id.kind && chosenItemSet.has(id.index);
    const moving = grouped
      ? { start: placed.item.start + groupShift, end: placed.item.end + groupShift }
      : !groupedItems && override && same(override.id, id) ? override : null;
    const start = moving ? moving.start : placed.item.start;
    const end = moving ? moving.end : placed.item.end;
    const lift = override && (grouped || groupedItems || same(override.id, id)) ? override.rows ?? 0 : 0;
    const top = lane.top + 3 + Math.max(0, placed.row + lift) * lane.rowHeight;
    return { x0: x(start), x1: x(end), top, h: lane.rowHeight - 4 };
  }

  $effect(() => {
    if (!canvas || width === 0 || height === 0) return;
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.round(width * dpr);
    canvas.height = Math.round(height * dpr);
    const g = canvas.getContext('2d')!;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, width, height);
    if (!project) return;
    // The playhead is a separate layer, so playback doesn't repaint the lanes.
    void scroll; void pps; void override; void selected; void chosenKind; void chosenIndices; void mediaRevision;

    // The timeline's own floor, then each lane in its colour.
    g.fillStyle = '#121215';
    g.fillRect(0, RULER, width, height - RULER);
    for (const lane of lanes) {
      g.fillStyle = lane.fill + '1f';
      g.fillRect(0, lane.top, width, lane.height);
      g.fillStyle = lane.fill + '66';
      g.fillRect(0, lane.top, width, 1);
      g.fillStyle = 'rgba(0, 0, 0, .45)';
      g.fillRect(0, lane.top + lane.height - 1, width, 1);
    }
    // Gaps between video clips: hatched, so empty space reads as empty.
    const video = lanes.find((l) => l.id === 'V1');
    if (video && project.clips.length) {
      const hole = (a: number, b: number) => {
        const x0 = Math.max(0, x(a)), x1 = Math.min(width, x(b));
        if (x1 - x0 < 2) return;
        g.save();
        g.beginPath(); g.rect(x0, video.top + 2, x1 - x0, video.height - 4); g.clip();
        g.fillStyle = 'rgba(0, 0, 0, .35)'; g.fillRect(x0, video.top + 2, x1 - x0, video.height - 4);
        g.strokeStyle = 'rgba(255, 255, 255, .09)'; g.lineWidth = 1;
        for (let hx = x0 - video.height; hx < x1; hx += 8) { g.beginPath(); g.moveTo(hx, video.top + video.height); g.lineTo(hx + video.height, video.top); g.stroke(); }
        g.restore();
      };
      for (const [a, b] of gaps) hole(a, b);
    }
    const bottom = lanes.length ? lanes[lanes.length - 1].top + lanes[lanes.length - 1].height : RULER;

    // Beat grid: every fourth beat (a bar) is stronger.
    const grid = selected?.kind === 'audio' ? project.mixer.tracks[selected.index]?.beats ?? [] : project.beats;
    grid.forEach((beat, i) => {
      const bx = x(beat);
      if (bx < -1 || bx > width + 1) return;
      g.fillStyle = i % 4 === 0 ? 'rgba(233,162,187,.22)' : 'rgba(233,162,187,.08)';
      g.fillRect(Math.round(bx), RULER, 1, bottom - RULER);
    });

    g.font = '11px "Segoe UI", sans-serif';
    g.textBaseline = 'top';
    for (const lane of lanes) {
      for (const placed of lane.placed) {
        const { x0, x1, top, h } = box(lane, placed);
        if (x1 < 0 || x0 > width) continue;
        const w = Math.max(x1 - x0 - 2, 1);
        g.beginPath();
        g.roundRect(x0 + 1, top, w, h, Math.min(4, w / 2));
        g.fillStyle = placed.item.color ?? lane.fill;
        g.globalAlpha = placed.item.id || placed.item.color ? 1 : 0.75;
        g.fill();
        g.globalAlpha = 1;
        const item = placed.item;
        const bounds = { x0, x1, top, h };
        const moving = override && same(override.id, item.id) ? override : null;
        const start = moving ? moving.start : item.start;
        const end = moving ? moving.end : item.end;
        const source = item.id?.kind === 'clip' && project.clip_sources?.[item.id.index];
        const strip = source && strips.get(source.path);
        const selectedItem = same(selected, item.id)
          || (item.id?.kind === 'lyric' && chosenSet.has(item.id.index))
          || (!!item.id && item.id.kind === chosenKind && chosenItemSet.has(item.id.index));
        // Use a separate path so waveform and fade drawing cannot change the selection outline.
        const outline = new Path2D();
        outline.roundRect(x0 + 1, top, w, h, Math.min(4, w / 2));
        g.save();
        g.clip(outline);
        if (source && strip && w >= 10) {
          g.globalAlpha = selectedItem ? 0.55 : 0.38;
          paintStrip(g, strip, sourceStart(source, item, start, end), (end - start) * source.rate, bounds);
          g.globalAlpha = 1;
        }
        if (item.wave) {
          const music = lane.id === 'A1';
          paintWave(g, item, start, end, x0, x1, music ? top + 2 : top + h * 0.45,
            music ? h - 4 : h * 0.55, music ? 'rgba(143,214,172,.42)' : 'rgba(234,242,250,.32)');
        }
        const fades = itemFades(item);
        const editing = fadePreview && same(fadePreview.id, item.id) ? fadePreview : null;
        if (x1 - x0 > 24 && !editing) {
          g.fillStyle = lane.text;
          g.fillText(item.name, Math.max(x0, 0) + 7, top + (fades ? 10 : 5));
        }
        if (fades) paintFades(g, bounds, end - start, editing?.values ?? fades, editing?.side);
        g.restore();
        if (selectedItem) {
          g.lineWidth = 2;
          g.strokeStyle = '#f2d6e0';
          g.stroke(outline);
        }
      }
    }

    if (marquee) {
      const {x0, x1, top, bottom} = marquee;
      g.fillStyle = 'rgba(255,255,255,.11)';
      g.fillRect(x0, top, x1-x0, bottom-top);
      g.strokeStyle = '#e9a2bb'; g.lineWidth = 1;
      g.strokeRect(x0, top, x1-x0, bottom-top);
    }

    // Snap guide while dragging
    if (override?.snapped) {
      const sx = Math.round(x(override.snapped[0]));
      g.fillStyle = '#f6d36b';
      g.fillRect(sx, RULER, 1, bottom - RULER);
      g.font = '10px "Segoe UI", sans-serif';
      g.textBaseline = 'top';
      const label = override.snapped[1];
      const tw = g.measureText(label).width + 10;
      g.fillStyle = 'rgba(20,20,22,.9)';
      g.fillRect(Math.min(sx + 4, width - tw), RULER + 2, tw, 16);
      g.fillStyle = '#f6d36b';
      g.fillText(label, Math.min(sx + 4, width - tw) + 5, RULER + 5);
    }

    // Ruler
    g.fillStyle = 'rgba(20, 12, 16, .55)';
    g.fillRect(0, 0, width, RULER);
    g.fillStyle = 'rgba(255, 255, 255, .06)';
    g.fillRect(0, RULER - 1, width, 1);
    if (overview) {
      if (project.tracks?.show_video !== false) {
        for (const {item} of lanes[0].placed) {
          const source = item.id && project.clip_sources?.[item.id.index];
          const strip = source && strips.get(source.path);
          const x0 = item.start * fitZoom, x1 = item.end * fitZoom;
          g.fillStyle = lanes[0].fill;
          g.fillRect(x0, 2, x1 - x0, RULER - 6);
          if (source && strip && x1 > x0) {
            g.globalAlpha = 0.7;
            paintStrip(g, strip, source.from, (item.end - item.start) * source.rate, { x0, x1, top: 2, h: RULER - 8 });
            g.globalAlpha = 1;
          }
        }
      }
      if (project.tracks?.show_audio !== false && !project.tracks?.mute_audio) {
        g.fillStyle = lanes[lanes.length - 1].fill;
        for (const audio of project.audio) {
          if (audio.id && project.audio_mutes?.[audio.id.index]) continue;
          g.fillRect(audio.start * fitZoom, RULER - 4, (audio.end - audio.start) * fitZoom, 3);
        }
      }
      const left = scroll * fitZoom, span = Math.min(duration, visibleSeconds) * fitZoom;
      g.fillStyle = 'rgba(255,255,255,.1)';
      g.fillRect(left, 0, span, RULER);
      g.strokeStyle = '#a7a4ab'; g.lineWidth = 1;
      g.strokeRect(left + 0.5, 0.5, Math.max(0, span - 1), RULER - 1);
      return;
    }
    const step = tickStep();
    g.font = '10px "Cascadia Mono", Consolas, monospace';
    g.textBaseline = 'middle';
    for (let t = Math.floor(scroll / step) * step; t <= duration + 10; t += step) {
      const tx = x(t);
      if (tx > width) break;
      g.fillStyle = '#2f2f34';
      g.fillRect(Math.round(tx), 0, 1, RULER);
      g.fillStyle = '#a7a4ab';
      g.fillText(step < 1 ? `${shortTime(t)}.${Math.round((t % 1) * 10)}` : shortTime(t), tx + 4, RULER / 2);
    }

  });

  let fadePreview = $state<{ id: ItemId; values: Fades; side: 0 | 1 } | null>(null);
  let hoverTip = $state('');
  function itemFades(item: Item) {
    const id = item.id;
    return id?.kind === 'clip' ? project?.clip_fades?.[id.index] :
      id?.kind === 'audio' ? project?.audio_fades?.[id.index] : undefined;
  }

  type FadeHit = { values: Fades; side: 0 | 1; scale: number; length: number };
  function hit(px: number, py: number): { item: Item; handle: Handle; fade?: FadeHit } | null {
    if (py < RULER) return null;
    for (const lane of lanes) {
      if (py < lane.top || py >= lane.top + lane.height) continue;
      // Hit the last painted item first, including stacked clips on one track.
      for (let i = lane.placed.length - 1; i >= 0; i--) {
        const placed = lane.placed[i];
        const b = box(lane, placed);
        if (py < b.top || py > b.top + b.h || px < b.x0 || px > b.x1) continue;
        const grip = Math.min(9, (b.x1 - b.x0) / 3);
        const handle: Handle = px <= b.x0 + grip ? 'left' : px >= b.x1 - grip ? 'right' : 'body';
        const values = itemFades(placed.item);
        if (tool === 'select' && values && py <= b.top + 11) {
          const length = placed.item.end - placed.item.start;
          const handles = fadeHandles(b, length, values);
          const side = handles && hitFade(handles, px);
          if (handles && side !== null) return { item: placed.item, handle, fade: { values, side, scale: handles.scale, length } };
        }
        return { item: placed.item, handle };
      }
    }
    return null;
  }

  function laneFor(id: ItemId): Lane | undefined {
    const laneId = id.kind === 'clip' ? 'V1' : id.kind === 'audio' ? 'A1' : id.kind === 'image' ? 'I1' : id.kind === 'lyric' ? 'T1' : 'FX';
    return lanes.find((l) => l.id === laneId);
  }

  // Rows an item may move by: stay inside the 8 rows its lane can hold.
  function clampRows(id: ItemId, raw: number) {
    const minLaneRow = id.kind === 'audio' && project?.audio.some((i) => !i.id) ? 1 : 0;
    if (id.kind === 'lyric' && chosenSet.has(id.index) && chosenLines.length > 1) {
      const lane = lanes.find((l) => l.id === 'T1');
      const rows = lane ? lane.placed.filter((p) => p.item.id && chosenSet.has(p.item.id.index)).map((p) => p.row) : [];
      if (rows.length) return Math.max(-Math.min(...rows), Math.min(7 - Math.max(...rows), raw));
    }
    if (isMultiItem(id)) {
      const lane = laneFor(id);
      const rows = lane ? lane.placed.filter((p) => p.item.id?.kind === id.kind && chosenItemSet.has(p.item.id.index)).map((p) => p.row) : [];
      if (rows.length) {
        const low = Math.min(0, minLaneRow - Math.min(...rows));
        const high = Math.max(0, 7 - Math.max(...rows));
        return Math.max(low, Math.min(high, raw));
      }
    }
    const row = lanes.flatMap((l) => l.placed).find((p) => p.item.id && same(p.item.id, id))?.row ?? minLaneRow;
    const low = Math.min(0, minLaneRow - row);
    const high = Math.max(0, 7 - row);
    return Math.max(low, Math.min(high, raw));
  }

  type Gesture =
    | { kind: 'scrub' }
    | { kind: 'pan'; grab: number }
    | { kind: 'marquee'; x: number; y: number; lane: Lane; project: ProjectView }
    | { kind: 'fade'; id: ItemId; originX: number; hit: FadeHit; project: ProjectView }
    | { kind: 'drag'; id: ItemId; handle: Handle; originX: number; originY: number; rows: number; moved: boolean; seq: number; project: ProjectView };
  let gesture: Gesture | null = null;
  let seq = 0;
  // Each release gets a number so a slow answer from an earlier one cannot overwrite a newer drag.
  let releaseSeq = 0;
  const pointer = timelinePointer();

  function cancelGesture() {
    ++releaseSeq;
    gesture = null;
    scrubbing = false;
    marquee = null;
    release();
  }

  // Undo, New and Open can replace the timeline before the pointer lifts.
  $effect(() => {
    void project;
    void sessionId;
    return () => {
      pointer.reset();
      cancelGesture();
    };
  });

  function local(event: MouseEvent) {
    const rect = canvas!.getBoundingClientRect();
    return { px: (event.clientX - rect.left) * width / rect.width, py: (event.clientY - rect.top) * height / rect.height };
  }

  function inGap(px: number, py: number) {
    const video = lanes[0];
    const at = timeAt(px);
    return inTauri && video && py >= video.top && py < video.top + video.height &&
      gaps.some(([start, end]) => start <= at && at < end);
  }

  function closeGap(event: MouseEvent) {
    const { px, py } = local(event);
    if (inGap(px, py) && !hit(px, py)) onedit({ op: 'closegap', at: timeAt(px), include_layers: event.shiftKey });
  }

  function selectBox(g: Extract<Gesture, {kind: 'marquee'}>, px: number, py: number) {
    const { lane } = g;
    const x0 = Math.max(0, Math.min(g.x, px)), x1 = Math.min(width, Math.max(g.x, px));
    const top = Math.max(lane.top, Math.min(g.y, py)), bottom = Math.min(lane.top + lane.height, Math.max(g.y, py));
    if (Math.abs(px - g.x) < 3 && Math.abs(py - g.y) < 3) { marquee = null; return []; }
    marquee = { x0, x1, top, bottom };
    return lane.placed.flatMap(p => {
      const b = box(lane, p);
      return p.item.id && b.x1 >= x0 && b.x0 <= x1 && b.top + b.h >= top && b.top <= bottom ? [p.item.id.index] : [];
    });
  }

  function down(event: PointerEvent) {
    if (!project || !canvas || !pointer.begin(canvas, event)) return;
    // Even a click without a drag supersedes an outstanding drag result.
    ++releaseSeq;
    release();
    const { px, py } = local(event);
    if (overview && py < RULER && zoom) {
      const at = overviewAt(px);
      const grab = at >= scroll && at <= scroll + visibleSeconds ? at - scroll : visibleSeconds / 2;
      gesture = { kind: 'pan', grab };
      scroll = overviewWindow(at, grab, duration, visibleSeconds);
      holdFollow();
      return;
    }
    const found = hit(px, py);
    if (tool === 'blade' && found?.item.id && ['clip', 'audio', 'cinema'].includes(found.item.id.kind)) {
      if (inTauri) onedit({ op: 'timeline', item: found.item.id, action: { kind: 'cut', at: timeAt(px) } });
      else if (found.item.id.kind === 'clip') onedit({ op: 'split', at: timeAt(px), snap_beats: false });
      return;
    }
    if (found?.item.id) {
      const id = found.item.id;
      if (id.kind === 'lyric') {
        onselectlyrics(false);
        const toggle = event.ctrlKey || event.metaKey;
        if (toggle || event.shiftKey || !chosenSet.has(id.index) || found.handle !== 'body') {
          const next = pickLine(chosenLines, lyricAnchor, id.index, project.lyrics.map((_, i) => i), toggle, event.shiftKey);
          chosenLines = next.indices;
          lyricAnchor = next.anchor;
          selected = next.active === null ? null : project.lyrics[next.active].id;
          if (toggle || event.shiftKey) return;
        } else selected = id;
        if (project.tracks?.lock_lyrics) return;
      } else if (id.kind === 'clip' || id.kind === 'audio') {
        const toggle = event.ctrlKey || event.metaKey;
        const sameKind = chosenKind === id.kind;
        if (toggle || event.shiftKey || !sameKind || !chosenItemSet.has(id.index) || found.handle !== 'body' || found.fade) {
          const pool = id.kind === 'clip' ? project.clips : project.audio;
          const available = pool.flatMap((it) => it.id?.kind === id.kind ? [it.id.index] : []);
          const next = pickLine(sameKind ? chosenIndices : [], sameKind ? itemAnchor : null, id.index, available, toggle, event.shiftKey);
          chosenKind = next.indices.length ? id.kind : null;
          chosenIndices = next.indices;
          itemAnchor = next.anchor;
          selected = next.active === null ? null : { kind: id.kind, index: next.active };
          if (toggle || event.shiftKey) return;
        } else selected = id;
      } else selected = id;
      if (found.fade) {
        gesture = { kind: 'fade', id: found.item.id, originX: px, hit: found.fade, project };
        hoverTip = '';
        return;
      }
      gesture = { kind: 'drag', id: found.item.id, handle: found.handle, originX: px, originY: py, rows: 0, moved: false, seq: 0, project };
      return;
    }
    if (found) return;
    const lane = lanes.find(l => l.id === 'T1' && py >= l.top && py < l.top + l.height);
    if (lane && tool === 'select') { gesture = { kind:'marquee', x:px, y:py, lane, project }; return; }
    selected = null;
    gesture = { kind: 'scrub' };
    scrubbing = true; tipX = px;
    playhead = Math.min(duration, timeAt(px));
  }

  async function move(event: PointerEvent) {
    if (!project || !pointer.acceptsMove(event.pointerId)) return;
    const { px, py } = local(event);
    if (!gesture) {
      const found = hit(px, py);
      hoverTip = '';
      if (overview && py < RULER) {
        hoverTip = zoom ? 'Drag the visible window to pan' : 'Drag to seek across the project';
        hoverCursor = zoom ? 'grab' : 'ew-resize';
      } else if (found?.fade) {
        hoverTip = (found.fade.side ? 'Fade out' : 'Fade in') + ' · drag to adjust ' + found.fade.values[found.fade.side].toFixed(2) + 's';
        hoverCursor = 'ew-resize';
      } else if (!found) hoverCursor = inGap(px, py) ? 'pointer' : 'default';
      else hoverCursor = tool === 'blade' && found.item.id && ['clip', 'audio', 'cinema'].includes(found.item.id.kind)
        ? 'crosshair' : !found.item.id ? 'default' : found.handle === 'body' ? 'grab' : 'ew-resize';
      return;
    }
    if (gesture.kind === 'marquee') {
      selectBox(gesture, px, py);
      return;
    }
    if (gesture.kind === 'pan') {
      scroll = overviewWindow(overviewAt(px), gesture.grab, duration, visibleSeconds);
      holdFollow();
      return;
    }
    if (gesture.kind === 'scrub') { tipX = px; playhead = Math.min(duration, timeAt(px)); return; }
    if (gesture.kind === 'fade') {
      const { values, side, scale, length } = gesture.hit;
      fadePreview = { id: gesture.id, values: dragFade(values, side, (px - gesture.originX) / scale, length), side };
      return;
    }
    if (gesture.handle === 'body') {
      const step = laneFor(gesture.id)?.rowHeight ?? 44;
      gesture.rows = clampRows(gesture.id, Math.round((py - gesture.originY) / step));
    }
    if (gesture.handle === 'body' && isMultiItem(gesture.id)) {
      if (!gesture.moved && !gesture.rows) return;
      gesture.moved = true;
      const id = gesture.id;
      const item = (id.kind === 'clip' ? project.clips : project.audio).find((i) => same(i.id, id));
      if (item) override = { id, start: item.start, end: item.end, snapped: null, rows: gesture.rows };
      return;
    }
    if (!gesture.moved && Math.abs(px - gesture.originX) < 3 && !gesture.rows) return;
    gesture.moved = true;
    const mine = (gesture.seq = ++seq);
    const g = gesture;
    try {
      const result = await dragResult(g, px, event.altKey);
      if (gesture === g && g.seq === mine) override = { id: g.id, start: result.start, end: result.end, snapped: result.snapped, rows: g.rows };
    } catch { /* the item went away; the release ignores it */ }
  }

  function dragResult(g: Extract<Gesture, {kind: 'drag'}>, px: number, bypass: boolean) {
    return dragTo({ item: g.id, handle: g.handle, delta: (px - g.originX) / pps, scale: pps,
      snap, snap_beats: snapBeats, beat_track: selected?.kind === 'audio' ? selected.index : undefined, playhead, bypass });
  }

  async function up(event: PointerEvent) {
    if (!pointer.finish(event.pointerId)) return;
    if (event.type !== 'pointerup') { cancelGesture(); return; }
    const g = gesture;
    const release = ++releaseSeq;
    gesture = null;
    scrubbing = false;
    // The final movement can be coalesced into pointerup.
    if (g?.kind === 'scrub') {
      const target = Math.min(duration, timeAt(local(event).px));
      if (target !== playhead) playhead = target;
      return;
    }
    if (g?.kind === 'pan') {
      scroll = overviewWindow(overviewAt(local(event).px), g.grab, duration, visibleSeconds);
      holdFollow();
      return;
    }
    if (g?.kind !== 'fade') fadePreview = null;
    if (g?.kind === 'marquee') {
      const {px, py} = local(event);
      if (g.project === project) {
        chosenLines = selectBox(g, px, py);
        lyricAnchor = chosenLines[0] ?? null;
        selected = lyricAnchor === null ? null : project.lyrics[lyricAnchor].id;
        if (marquee && chosenLines.length) onselectlyrics(true);
        if (!marquee) playhead = Math.min(duration, timeAt(px));
      }
      marquee = null;
      return;
    }
    if (g?.kind === 'fade' && g.project === project) {
      const delta = local(event).px - g.originX;
      const { values, side, scale, length } = g.hit;
      const seconds = dragFade(values, side, delta / scale, length)[side];
      if (Math.abs(delta) >= 1 && seconds !== values[side]) {
        fadePreview = { id: g.id, values: dragFade(values, side, delta / scale, length), side };
        hold(onedit({ op: 'fade', item: g.id, incoming: !side, seconds }));
      } else fadePreview = null;
    } else if (g?.kind === 'fade') fadePreview = null;
    // Dragging an item up or down moves it to another row in its lane.
    const rowStep = (g?.kind === 'drag' ? laneFor(g.id) : undefined)?.rowHeight ?? 44;
    const trackDelta = g?.kind === 'drag' && g.handle === 'body' ? clampRows(g.id, Math.round((local(event).py - g.originY) / rowStep)) : 0;
    if (g?.kind === 'drag' && g.handle === 'body' && isMultiItem(g.id)) {
      if (g.project === project && trackDelta !== 0) {
        const item = (g.id.kind === 'clip' ? project.clips : project.audio).find((i) => same(i.id, g.id));
        const answer = onedit({ op: 'moverows', items: chosenIndices.map((index) => ({ kind: g.id.kind, index })), delta: trackDelta });
        if (item) {
          override = { id: g.id, start: item.start, end: item.end, snapped: null, rows: trackDelta };
          hold(answer);
        }
      } else override = null;
      return;
    }
    if (g?.kind === 'drag' && g.project === project && (Math.abs(local(event).px - g.originX) >= 3 || trackDelta !== 0)) {
      // The last asynchronous move can arrive after pointerup. Resolve the actual release position.
      try {
        const { start, end, snapped } = await dragResult(g, local(event).px, event.altKey);
        if (release !== releaseSeq || gesture !== null) return;
        if (g.project !== project) { override = null; return; }
        override = { id: g.id, start, end, snapped: null, rows: trackDelta };
        void snapped;
        if (g.id.kind === 'lyric' && g.handle === 'body' && chosenSet.has(g.id.index) && chosenLines.length > 1) {
          hold(onedit({ op: 'lyrics', action: { kind: 'shift', indices: chosenLines, seconds: start - project.lyrics[g.id.index].start, row_delta: trackDelta || undefined } }));
        } else hold(onedit({ op: 'times', item: g.id, start, end, track_delta: trackDelta || undefined }));
      } catch { if (release === releaseSeq && gesture === null) override = null; /* project closed during release */ }
    } else override = null;
  }

  function context(event: MouseEvent) {
    event.preventDefault();
    if (!project) return;
    const { px, py } = local(event);
    const found = hit(px, py);
    if (found?.item.id) selected = found.item.id;
    oncontext?.({ x: event.clientX, y: event.clientY, at: overview && py < RULER ? overviewAt(px) : timeAt(px), item: found?.item.id ?? null });
  }

  function zoomAt(multiplier: number, at: number, px: number) {
    holdFollow();
    const limit = Math.max(400, fitZoom * 60);
    const next = Math.min(limit, Math.max(fitZoom, pps * multiplier));
    zoom = next <= fitZoom * 1.001 ? 0 : next;
    scroll = zoom ? Math.min(Math.max(0, at - px / next), Math.max(0, duration - (width - 16) / next)) : 0;
  }

  export function zoomBy(direction: -1 | 0 | 1) {
    if (!project || width <= 16) return;
    if (!direction) { zoom = 0; scroll = 0; return; }
    const px = x(playhead);
    const anchor = px >= 0 && px <= width - 16 ? px : (width - 16) / 2;
    zoomAt(1.4 ** direction, timeAt(anchor), anchor);
  }

  function wheel(event: WheelEvent) {
    if (!project) return;
    if (!event.ctrlKey && !event.metaKey && !event.shiftKey && Math.abs(event.deltaY) > Math.abs(event.deltaX)
        && timeline && timeline.scrollHeight > timeline.clientHeight) return;
    event.preventDefault();
    if (event.ctrlKey || event.metaKey) {
      const { px } = local(event);
      zoomAt(Math.exp(-event.deltaY * 0.0015), timeAt(px), px);
    } else {
      const delta = (Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.deltaY) / pps;
      holdFollow();
      scroll = Math.min(maxScroll, Math.max(0, scroll + delta));
    }
  }

  // Keep the playhead in view when it moves off screen (arrow keys, edits).
  $effect(() => {
    const at = playhead;
    if (!follow || !project || width <= 16 || gesture || (playing && performance.now() < holdUntil)) return;
    scroll = followPosition(at, untrack(() => scroll), visibleSeconds, maxScroll);
  });
  $effect(() => {
    if (width <= 16) return;
    if (zoom && zoom <= fitZoom) zoom = 0;
    if (scroll > maxScroll) scroll = maxScroll;
  });
</script>

<div class="timeline" bind:this={timeline}>
  <div class="heads">
    <div class="ruler-tools" style:height="{RULER}px">
      <button aria-pressed={overview} disabled={!project} title="Switch between ruler and project overview"
        onclick={() => overview = !overview}>Overview</button>
      <button aria-pressed={follow} disabled={!project} title="Keep the playhead in view"
        onclick={() => { holdUntil = 0; follow = !follow; }}>Follow</button>
    </div>
    {#each lanes as lane (lane.id)}
      <div class="head" style:height="{lane.height}px" style:--lane={lane.fill}><b>{lane.id}</b><span>{lane.name}</span></div>
    {/each}
  </div>
  <div class="area" role="region" aria-label="Timeline drop area" bind:clientWidth={width} bind:clientHeight={height}
    style:min-height="{laneHeight}px"
    ondragover={(e) => { if (!dragged(e)) return; e.preventDefault(); e.dataTransfer!.dropEffect = 'copy'; dropAt = timeAt(e.offsetX); }}
    ondragleave={() => (dropAt = null)}
    ondrop={(e) => { if (!dragged(e)) return; e.preventDefault(); const paths = JSON.parse(e.dataTransfer!.getData('application/x-slenvy-paths') || '[]'); const at = timeAt(e.offsetX); dropAt = null; if (paths.length) ondropfiles?.(paths, at); }}>
    <canvas
      bind:this={canvas}
      style:cursor={hoverCursor}
      aria-label="Timeline. Drag items to move or trim them, drag empty space to move the playhead, Ctrl and wheel to zoom."
      onpointerdown={down}
      onpointermove={move}
      onpointerup={up}
      onpointercancel={up}
      onlostpointercapture={up}
      onwheel={wheel}
      ondblclick={closeGap}
      title={hoverCursor === 'pointer' ? 'Double-click to close this gap. Hold Shift to move other layers too.' : hoverTip || undefined}
      oncontextmenu={context}
    ></canvas>
    {#if scrubbing && project}<div class="tip mono" style:left="{Math.min(Math.max(tipX, 48), Math.max(48, width - 48))}px">{timecode(playhead, project.fps)}</div>{/if}
    {#if overview && project}<div class="overview-position" style:left="{playhead * fitZoom}px"></div>{/if}
    {#if project}<div class="playhead" class:overview style:transform="translateX({Math.round(x(playhead))}px)"></div>{/if}
    {#if project && project.duration + 0.01 < project.full_duration && x(project.duration) >= 0 && x(project.duration) < width}
      <div class="export-end" style:left="{x(project.duration)}px"><span>Export end</span></div>
    {/if}
    {#if dropAt !== null}<div class="drop" style:left="{(dropAt - scroll) * pps}px"></div>{/if}
    {#if !project}<p class="empty">{dropAt !== null ? 'Drop to start a project with this clip' : 'No project open'}</p>{/if}
  </div>
</div>

<style>
  .tip { position: absolute; top: 2px; transform: translateX(-50%); z-index: 3; padding: 2px 8px; border-radius: 6px; background: #f2d6e0; color: #2a1018; font-size: 11px; font-weight: 600; pointer-events: none; box-shadow: 0 4px 12px rgba(0, 0, 0, .5); }
  .playhead { position: absolute; top: 0; bottom: 0; left: -1px; width: 2px; background: #e9a2bb; box-shadow: 0 0 8px rgba(233, 162, 187, .8); pointer-events: none; will-change: transform; }
  .export-end { position: absolute; top: 0; bottom: 0; border-left: 1px dashed var(--muted); color: var(--muted); pointer-events: none; }
  .export-end span { display: block; margin-left: 4px; padding: 1px 4px; background: #121215; white-space: nowrap; font-size: 10px; }
  .ruler-tools { display: flex; align-items: center; justify-content: space-evenly; }
  .ruler-tools button { background: transparent; border: 0; padding: 2px; font: inherit; font-size: 10px; color: var(--muted); border-radius: 3px; }
  .ruler-tools button[aria-pressed="true"] { color: var(--rose); }
  .ruler-tools button:hover:not(:disabled) { background: var(--wine); color: #fff; }
  .overview-position { position: absolute; top: 0; height: 24px; width: 2px; background: #fff; pointer-events: none; }
  .playhead.overview { top: 24px; }
  .playhead::before { content: ''; position: absolute; top: 0; left: -5px; border: 6px solid transparent; border-top: 8px solid #e9a2bb; border-bottom: 0; }
  .drop { position: absolute; top: 0; bottom: 0; width: 2px; margin-left: -1px; background: var(--rose); box-shadow: 0 0 0 3px rgba(233, 162, 187, .25); pointer-events: none; }
  .timeline { flex: 1; min-height: 0; display: flex; overflow-x: hidden; overflow-y: auto; }
  .heads { width: 110px; flex: none; background: var(--panel-2); border-right: 1px solid var(--hair); }
  .head { display: flex; align-items: center; gap: 8px; padding: 0 10px; border-bottom: 1px solid var(--hair); border-left: 3px solid var(--lane); background: color-mix(in srgb, var(--lane) 16%, #18181b); }
  .head b { font-size: 11px; min-width: 22px; padding: 1px 5px; border-radius: 4px; background: var(--lane); color: #fff; text-align: center; }
  .head span { color: var(--muted); }
  .area { flex: 1; min-width: 0; position: relative; overflow: hidden; background: #121215; }
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; touch-action: none; }
  .empty { position: absolute; inset: 0; display: grid; place-items: center; margin: 0; color: var(--muted); pointer-events: none; }
</style>
