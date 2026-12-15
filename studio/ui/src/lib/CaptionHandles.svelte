<script lang="ts">
  import { captionPose, moveCaption, type Point } from './captionPose';
  import type { CaptionLayout, ItemId, ProjectView } from './api';

  let { project, at, width, height, playing, onedit, oncontext, onmove }: {
    project: ProjectView; at: number; width: number; height: number; playing: boolean;
    onedit: (item: ItemId, at: number) => void;
    oncontext: (item: ItemId, at: number, x: number, y: number) => void;
    onmove: (item: ItemId, anchor: Point) => void;
  } = $props();

  type Drag = { pointer: number; item: ItemId; origin: Point; size: Point; anchor: Point; next: Point; project: ProjectView; moved: boolean; text: string };
  let drag = $state<Drag | null>(null);
  // Kept after the drop until the edited project arrives, so the caption
  // doesn't jump back while the frame re-renders.
  let pending = $state<Drag | null>(null);
  let pendingSeq = 0;
  $effect(() => { if (pending && pending.project !== project) pending = null; });
  let layer: HTMLDivElement;
  let suppressClickUntil = 0;
  const captions = $derived(project.lyrics.filter((line) => line.id && line.caption?.text.trim() && line.start <= at && at < line.end));

  function start(event: PointerEvent, item: ItemId, layout: CaptionLayout) {
    if (playing || !layout.movable || event.button !== 0 || drag) return;
    const rect = layer.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    try { (event.currentTarget as HTMLButtonElement).setPointerCapture(event.pointerId); } catch { return; }
    pending = null;
    drag = { pointer: event.pointerId, item, origin: [event.clientX, event.clientY], size: [rect.width, rect.height],
      anchor: layout.anchor, next: layout.anchor, project, moved: false, text: layout.text };
  }

  function move(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.pointer) return;
    const delta: Point = [event.clientX - drag.origin[0], event.clientY - drag.origin[1]];
    if (!drag.moved && Math.hypot(...delta) < 4) return;
    drag.moved = true;
    drag.next = moveCaption(drag.anchor, delta, drag.size);
  }

  function end(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.pointer) return;
    const finished = drag;
    drag = null;
    if (!finished.moved || event.type !== 'pointerup') return;
    suppressClickUntil = performance.now() + 100;
    // The project view can refresh mid-drag; what matters is that the same
    // line is still there.
    const line = project.lyrics.find((l) => l.id?.index === finished.item.index);
    if (line?.caption?.text === finished.text && !playing) {
      pending = finished;
      const mine = ++pendingSeq;
      onmove(finished.item, finished.next);
      // If the move fails or changes nothing, the project never changes; don't leave the ghost stuck.
      setTimeout(() => { if (mine === pendingSeq) pending = null; }, 2500);
    }
  }

  function edit(event: MouseEvent, item: ItemId) {
    if (!event.detail || performance.now() > suppressClickUntil) onedit(item, at);
  }

  function context(event: MouseEvent, item: ItemId) {
    event.preventDefault();
    const bounds = (event.currentTarget as HTMLButtonElement).getBoundingClientRect();
    oncontext(item, at, event.clientX || bounds.left, event.clientY || bounds.bottom);
  }
</script>

<div class="targets" bind:this={layer}>
  {#each captions as line (line.id!.index)}
    {@const layout = line.caption!}
    {@const item = line.id!}
    {@const pose = captionPose(layout, at - line.start, line.end - line.start)}
    {@const next = drag?.item.index === item.index ? drag.next : pending?.item.index === item.index ? pending.next : null}
    {@const tx = { left: 0, center: -50, right: -100 }[layout.horizontal]}
    {@const ty = { top: 0, middle: -50, bottom: -100 }[layout.vertical]}
    <button class:movable={!playing && layout.movable} class:placing={!!next && (!!drag?.moved || !!pending)}
      style:left="{next?.[0] ?? pose.x}%" style:top="{next?.[1] ?? pose.y}%"
      style:max-width="{width * 0.95}px" style:font-family="{layout.font}, Arial, sans-serif"
      style:font-size="{Math.max(6, layout.font_size * height / Math.max(1, project.height) * pose.scale)}px"
      style:font-weight={layout.bold ? '700' : '400'} style:font-style={layout.italic ? 'italic' : 'normal'}
      style:transform="translate({tx}%, {ty}%) rotate({-pose.rotation}deg)"
      style:transform-origin="{-tx}% {-ty}%"
      aria-label="Edit caption {line.name}" title={layout.movable && !playing ? 'Click to edit or drag to move the caption' : 'Edit caption'}
      onpointerdown={(event) => start(event, item, layout)} onpointermove={move}
      onpointerup={(event) => { move(event); end(event); }} onpointercancel={end} onlostpointercapture={end}
      onkeydown={(event) => { if (event.key === ' ' || event.key === 'Enter') event.stopPropagation(); }}
      onclick={(event) => edit(event, item)} oncontextmenu={(event) => context(event, item)}>{layout.text}</button>
  {/each}
</div>

<style>
  .targets { position: absolute; inset: 0; pointer-events: none; }
  button { position: absolute; pointer-events: auto; background: transparent; border: 0; padding: 2px 4px;
    margin: -2px -4px; color: transparent; border-radius: 3px; white-space: pre-wrap; line-height: 1.15;
    text-align: center; cursor: pointer; user-select: none; touch-action: none; }
  button.movable { cursor: move; }
  button:hover, button:focus-visible, button.placing { box-shadow: 0 0 0 1px var(--rose); outline: none; }
  /* While placing, show the words themselves so the move is visible at once. */
  button.placing { color: #fff; text-shadow: 0 0 2px #000, 0 0 2px #000, 0 1px 3px #000; }
</style>
