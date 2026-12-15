<script lang="ts">
  // Image overlays in the preview: click to select, drag to move, drag the
  // corner to resize. A copy of the picture follows the mouse at once; the
  // rendered frame catches up after the drop.
  import { convertFileSrc } from '@tauri-apps/api/core';
  import type { ImageItem, ImagePlace, ItemId, ProjectView } from './api';
  import { imageAlpha, imagePose } from './imagePose';

  let { project, at, width, height, playing, selected, onselect, onplace }: {
    project: ProjectView; at: number; width: number; height: number; playing: boolean; selected: ItemId | null;
    onselect: (item: ItemId) => void;
    onplace: (item: ItemId, dx: number, dy: number, scale: number) => unknown;
  } = $props();

  type Drag = { pointer: number; item: ItemId; mode: 'move' | 'size'; origin: [number, number]; dx: number; dy: number;
    scale: number; base: number; moved: boolean; project: ProjectView; path: string; rotation: number; aspect: number; seq: number };
  let gestures = 0;
  let drag = $state<Drag | null>(null);
  // Kept after the drop until the edited project arrives, so nothing jumps back.
  let pending = $state<Drag | null>(null);
  $effect(() => { if (pending && pending.project !== project) pending = null; });

  // Only layers you can see take drags, so an invisible layer on top never
  // steals one meant for the picture below. A layer chosen on the timeline
  // stays draggable even while hidden.
  const shown = $derived(project.tracks?.show_images === false ? [] :
    project.images.filter((image): image is ImageItem & { id: ItemId; place: ImagePlace } =>
      !!image.id && !!image.place && image.start <= at && at < image.end
      && (imageAlpha(image.place, image.start, image.end, at) > 0.02
        || (selected?.kind === 'image' && selected.index === image.id.index))));
  const src = (path: string) => { try { return convertFileSrc(path); } catch { return ''; } };

  function start(event: PointerEvent, item: ItemId, mode: Drag['mode'], base: number, path: string, rotation = 0, aspect = 0.5625) {
    if (playing || event.button !== 0 || drag) return;
    event.stopPropagation();
    try { (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId); } catch { return; }
    pending = null;
    drag = { pointer: event.pointerId, item, mode, origin: [event.clientX, event.clientY], dx: 0, dy: 0, scale: 1, base, moved: false, project, path, rotation, aspect, seq: ++gestures };
  }

  function move(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.pointer) return;
    const px = event.clientX - drag.origin[0], py = event.clientY - drag.origin[1];
    if (!drag.moved && Math.hypot(px, py) < 3) return;
    drag.moved = true;
    if (drag.mode === 'move') {
      drag.dx = px * 100 / Math.max(1, width);
      drag.dy = py * 100 / Math.max(1, height);
      // Snap the centre to the middle of the frame.
      const x = drag.base + drag.dx;
      if (Math.abs(x - 50) < 1.2) drag.dx = 50 - drag.base;
    } else {
      // Corner: the size follows the pointer along the centre-to-corner line,
      // turned with the image, so dragging outward always grows it.
      const turn = drag.rotation * Math.PI / 180;
      const hw = drag.base * width / 200, hh = hw * drag.aspect;
      const vx = hw * Math.cos(turn) - hh * Math.sin(turn), vy = hw * Math.sin(turn) + hh * Math.cos(turn);
      const along = (px * vx + py * vy) / Math.max(16, vx * vx + vy * vy);
      // The same limits as the engine: scale 0.05–20, width 1–100 %.
      drag.scale = Math.min(20, 100 / Math.max(0.01, drag.base), Math.max(0.05, 1 / Math.max(0.01, drag.base), 1 + along));
    }
  }

  function end(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.pointer) return;
    const done = drag;
    drag = null;
    if (event.type !== 'pointerup') return;
    if (!done.moved) { onselect(done.item); return; }
    // The project view can refresh mid-drag (selection, autosave); what matters
    // is that the same picture is still in that slot.
    if (playing || project.images.find((image) => image.id?.index === done.item.index)?.place?.path !== done.path) return;
    onselect(done.item);
    // Snapped back where it started: nothing to place, so no copy to hold.
    if (Math.abs(done.dx) < 0.001 && Math.abs(done.dy) < 0.001 && Math.abs(done.scale - 1) < 0.0001) return;
    pending = done;
    // An edit that changes nothing (or fails) sends no new project: let go
    // when it settles. A newer gesture is never cleared by an older one.
    void Promise.resolve(onplace(done.item, done.dx, done.dy, done.scale)).catch(() => {})
      .finally(() => { if (pending?.seq === done.seq) pending = null; });
  }
</script>

<div class="images">
  {#each shown as image (image.id.index)}
    {@const live = drag?.item.index === image.id.index && drag.moved ? drag : pending?.item.index === image.id.index ? pending : null}
    {@const pose = imagePose(image.place, at - image.start)}
    {@const w = pose.width * (live?.scale ?? 1)}
    {@const boxW = w * width / 100}
    {@const boxH = boxW * (image.place.aspect ?? 0.5625)}
    <div class="box" class:chosen={selected?.kind === 'image' && selected.index === image.id.index} class:live={!!live}
      style:left="{pose.x + (live?.dx ?? 0)}%" style:top="{pose.y + (live?.dy ?? 0)}%"
      style:width="{boxW}px" style:height="{boxH}px" style:transform="translate(-50%, -50%) rotate({pose.rotation}deg)"
      role="button" tabindex="-1" aria-label="Image {image.name}" title={playing ? image.name : 'Click to select, drag to move'}
      onpointerdown={(event) => start(event, image.id, 'move', pose.x, image.place.path)} onpointermove={move}
      onpointerup={(event) => { move(event); end(event); }} onpointercancel={end} onlostpointercapture={end}>
      {#if live}<img src={src(image.place.path)} alt="" draggable="false" />{/if}
      {#if !playing}
        <span class="corner" role="presentation" title="Drag to resize"
          onpointerdown={(event) => start(event, image.id, 'size', pose.width, image.place.path, pose.rotation, image.place.aspect ?? 0.5625)} onpointermove={move}
          onpointerup={(event) => { move(event); end(event); }} onpointercancel={end} onlostpointercapture={end}></span>
      {/if}
    </div>
  {/each}
</div>

<style>
  .images { position: absolute; inset: 0; pointer-events: none; }
  .box { position: absolute; pointer-events: auto; cursor: move; touch-action: none; user-select: none; border-radius: 2px; }
  .box:hover, .box.chosen, .box.live { box-shadow: 0 0 0 1px var(--rose); }
  .box img { width: 100%; height: 100%; object-fit: fill; opacity: .9; pointer-events: none; display: block; }
  .corner { position: absolute; right: -5px; bottom: -5px; width: 10px; height: 10px; border-radius: 2px;
    background: var(--rose); cursor: nwse-resize; display: none; }
  .box:hover .corner, .box.chosen .corner, .box.live .corner { display: block; }
</style>
