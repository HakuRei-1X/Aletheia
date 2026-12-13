<script lang="ts">
  // Startup: the glass Aletheia mark fades away while swarms of cursors, in
  // random order, click uneven glass cubes of the window. Each cube rises open
  // with bevelled, refracting edges and shows the real interface behind it.
  import { onMount } from 'svelte';
  import { reducedMotion } from './goo';
  const NIGHT = '#0b0b0d'; // neutral: nothing purple or pink in the cubes

  let { ondone }: { ondone: () => void } = $props();
  let back = $state<HTMLCanvasElement>();
  let front = $state<HTMLCanvasElement>();
  let leaving = $state(false);

  const CURSORS = 44, FIRST = 0.3, BUILD = 1.0, SPREAD = 2.2, RISE = 0.5, SETTLE = 0.55;
  const ease = (v: number) => { v = Math.min(1, Math.max(0, v)); return v * v * (3 - 2 * v); };
  const outCubic = (v: number) => 1 - (1 - Math.min(1, Math.max(0, v))) ** 3;
  const phase = (t: number, a: number, b: number) => Math.min(1, Math.max(0, (t - a) / (b - a)));
  let seed = 7;
  const rnd = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };

  type Cube = { x: number; y: number; w: number; h: number; open: number };
  type Hop = { at: number; dur: number; x0: number; y0: number; cx: number; cy: number; x1: number; y1: number };
  type Walker = { hops: Hop[]; start: [number, number]; tint: number; x: number; y: number; t: number };

  // Uneven cuts: split the window at random into cubes of every size, from small to medium.
  function cut(W: number, H: number): Cube[] {
    const MIN = 28, done: Cube[] = [], todo: Cube[] = [{ x: 0, y: 0, w: W, h: H, open: 0 }];
    while (todo.length) {
      const c = todo.pop()!;
      const big = c.w > 190 || c.h > 190, may = Math.max(c.w, c.h) > 64 && rnd() < 0.55;
      const alongX = c.w === c.h ? rnd() < 0.5 : c.w > c.h;
      const side = alongX ? c.w : c.h;
      if (!(big || may) || side < MIN * 2) { done.push(c); continue; }
      const at = Math.round(Math.min(side - MIN, Math.max(MIN, side * (0.22 + rnd() * 0.56))));
      todo.push(alongX ? { ...c, w: at } : { ...c, h: at },
        alongX ? { ...c, x: c.x + at, w: c.w - at } : { ...c, y: c.y + at, h: c.h - at });
    }
    return done;
  }

  onMount(() => {
    if (reducedMotion() || !back || !front) { ondone(); return; }
    const bctx = back.getContext('2d')!, fctx = front.getContext('2d')!;
    const begin = performance.now();
    let skipped: number | null = null, frame = 0, finish = 4.6;
    seed = (Date.now() % 100000) + 7;
    const skip = () => { const t = (performance.now() - begin) / 1000; if (skipped === null && t > 0.25) { skipped = t; leaving = true; } };
    addEventListener('pointerdown', skip); addEventListener('keydown', skip);

    const W = innerWidth, H = innerHeight;
    const cubes = cut(W, H);
    for (let i = cubes.length - 1; i > 0; i--) { const j = (rnd() * (i + 1)) | 0; [cubes[i], cubes[j]] = [cubes[j], cubes[i]]; }
    const edge = (): [number, number] => { const k = (rnd() * 4) | 0, u = rnd();
      return k === 0 ? [u * W, -30] : k === 1 ? [W + 30, u * H] : k === 2 ? [u * W, H + 30] : [-30, u * H]; };
    const hop = (wk: Walker, x1: number, y1: number, dur: number, wait = 0): number => {
      const at = wk.t + wait;
      wk.hops.push({ at, dur, x0: wk.x, y0: wk.y, cx: (wk.x + x1) / 2 + (rnd() - .5) * 220, cy: (wk.y + y1) / 2 + (rnd() - .5) * 220, x1, y1 });
      wk.x = x1; wk.y = y1; wk.t = at + dur; return at + dur;
    };
    // The cursors are their own effect: they roam and click all over the window for the
    // whole build, while the cubes open on a separate random schedule of their own.
    const END = BUILD + SPREAD + 0.3;
    const walkers: Walker[] = [];
    for (let n = 0; n < CURSORS; n++) {
      const start = edge(), wk: Walker = { hops: [], start, tint: rnd(), x: start[0], y: start[1], t: FIRST + rnd() * 0.6 };
      while (wk.t < END - 0.3) hop(wk, rnd() * W, rnd() * H, 0.3 + rnd() * 0.35, rnd() * 0.12);
      walkers.push(wk);
    }
    let last = BUILD;
    for (const c of cubes) { c.open = BUILD + rnd() * SPREAD; last = Math.max(last, c.open); }
    finish = last + RISE + SETTLE + 0.1;

    const cursor = (c: CanvasRenderingContext2D, x: number, y: number, alpha: number, tint: number) => {
      c.save(); c.translate(x, y); c.rotate((tint - .5) * 0.5); c.globalAlpha = alpha;
      c.beginPath(); c.moveTo(0, 0); c.lineTo(0, 16); c.lineTo(4.2, 12.2); c.lineTo(7.2, 18.6); c.lineTo(9.8, 17.4);
      c.lineTo(6.9, 11.2); c.lineTo(12.4, 11.2); c.closePath();
      c.fillStyle = tint < 0.34 ? '#ffffff' : tint < 0.67 ? '#9a979e' : '#f56794'; c.strokeStyle = tint < 0.34 ? 'rgba(20,16,24,.55)' : 'rgba(255,255,255,.85)';
      c.lineWidth = 1.4; c.lineJoin = 'round'; c.stroke(); c.fill(); c.restore();
    };
    const along = (h: Hop, u: number): [number, number] => { const k = ease(u), m = 1 - k;
      return [m * m * h.x0 + 2 * m * k * h.cx + k * k * h.x1, m * m * h.y0 + 2 * m * k * h.cy + k * k * h.y1]; };

    const draw = () => {
      const dpr = devicePixelRatio || 1, w = innerWidth, h = innerHeight;
      for (const c of [back!, front!]) if (c.width !== Math.round(w * dpr)) { c.width = Math.round(w * dpr); c.height = Math.round(h * dpr); }
      let t = (performance.now() - begin) / 1000;
      if (skipped !== null) t = Math.max(t, skipped) + (t - skipped) * 2.5;
      if (t >= finish || (skipped !== null && t > Math.max(BUILD, skipped) + 0.35)) { ondone(); return; }
      bctx.setTransform(1, 0, 0, 1, 0, 0); fctx.setTransform(1, 0, 0, 1, 0, 0);
      bctx.globalCompositeOperation = 'source-over'; bctx.globalAlpha = 1; bctx.fillStyle = NIGHT; bctx.fillRect(0, 0, back!.width, back!.height);
      fctx.clearRect(0, 0, front!.width, front!.height);
      // Cubes rise open from the bottom edge, showing the interface.
      bctx.globalCompositeOperation = 'destination-out';
      for (const c of cubes) {
        const p = outCubic(phase(t, c.open, c.open + RISE));
        if (p <= 0) continue;
        const x0 = Math.floor(c.x * dpr), x1 = Math.ceil((c.x + c.w) * dpr), y1 = Math.ceil((c.y + c.h) * dpr), y0 = Math.floor(c.y * dpr);
        const top = Math.round(y1 - (y1 - y0) * p);
        bctx.fillRect(x0, top, x1 - x0, y1 - top);
      }
      bctx.globalCompositeOperation = 'source-over';
      // Glass edges: bright on the lit sides, dark on the others, brightest at the rising front.
      fctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      for (const c of cubes) {
        const age = t - c.open;
        if (age < 0 || age > RISE + SETTLE) continue;
        const p = outCubic(phase(t, c.open, c.open + RISE)), keep = 1 - ease(phase(t, c.open + RISE * 0.6, c.open + RISE + SETTLE));
        const top = c.y + c.h * (1 - p), ht = c.y + c.h - top;
        fctx.globalAlpha = keep * 0.9;
        fctx.fillStyle = 'rgba(255,255,255,.08)'; fctx.fillRect(c.x, top, c.w, ht);
        const g = fctx.createLinearGradient(0, top, 0, top + Math.min(14, ht));
        g.addColorStop(0, 'rgba(255,255,255,.85)'); g.addColorStop(1, 'rgba(255,255,255,0)');
        fctx.fillStyle = g; fctx.fillRect(c.x, top, c.w, Math.min(14, ht));
        fctx.fillStyle = 'rgba(255,255,255,.6)'; fctx.fillRect(c.x, top, 1.6, ht); fctx.fillRect(c.x, top, c.w, 1.6);
        fctx.fillStyle = 'rgba(0,0,0,.4)'; fctx.fillRect(c.x + c.w - 1.6, top, 1.6, ht); fctx.fillRect(c.x, c.y + c.h - 1.6, c.w, 1.6);
      }
      fctx.globalAlpha = 1;
      for (const wk of walkers) {
        const current = [...wk.hops].reverse().find((q) => t >= q.at), first = wk.hops[0];
        let x: number, y: number, alpha = 1;
        if (!current) {
          const u = phase(t, first.at - 0.4, first.at);
          if (u <= 0) continue;
          x = wk.start[0] + (first.x0 - wk.start[0]) * ease(u); y = wk.start[1] + (first.y0 - wk.start[1]) * ease(u);
        } else {
          [x, y] = along(current, phase(t, current.at, current.at + current.dur));
          if (current === wk.hops[wk.hops.length - 1]) alpha = 1 - phase(t, current.at + current.dur + 0.1, current.at + current.dur + 0.5);
        }
        if (alpha > 0) cursor(fctx, x, y, alpha, wk.tint);
      }
      frame = requestAnimationFrame(draw);
    };
    draw(); // painted with the page, so the interface never shows early
    return () => { cancelAnimationFrame(frame); removeEventListener('pointerdown', skip); removeEventListener('keydown', skip); };
  });
</script>

<canvas class="startup" bind:this={back} aria-hidden="true"></canvas>
<div class="stage" class:leaving aria-hidden="true">
  <div class="glass">
    <svg viewBox="150 200 724 620" width="132" height="113">
      <defs>
        <linearGradient id="gm-ribbon" x1=".3" y1=".03" x2=".7" y2="1">
          <stop stop-color="#ffd0de" stop-opacity=".95"/><stop offset=".55" stop-color="#f56794" stop-opacity=".85"/><stop offset="1" stop-color="#c53565" stop-opacity=".8"/>
        </linearGradient>
        <linearGradient id="gm-ivory" x2=".56" y2="1"><stop stop-color="#fff" stop-opacity=".92"/><stop offset="1" stop-color="#ffdae1" stop-opacity=".62"/></linearGradient>
      </defs>
      <path fill="url(#gm-ribbon)" d="M424 284Q452 219 512 219Q572 219 600 284L862 789H726Q687 789 667 748L512 411Z"/>
      <path fill="url(#gm-ivory)" d="M162 789L424 284Q452 219 512 219Q546 219 570 241C540 240 526 274 514 301L328 748Q309 789 270 789Z"/>
      <path fill="url(#gm-ivory)" d="M426 578Q426 554 447 566L597 652Q618 665 597 678L447 764Q426 776 426 752Z"/>
    </svg>
    <strong>Aletheia</strong>
  </div>
</div>
<canvas class="startup cursors" bind:this={front} aria-hidden="true"></canvas>

<style>
  .startup { position: fixed; inset: 0; width: 100vw; height: 100vh; z-index: 1000; pointer-events: none; }
  .cursors { z-index: 1002; }
  .stage { position: fixed; inset: 0; z-index: 1001; display: grid; place-items: center; pointer-events: none; }
  .glass {
    display: grid; justify-items: center; gap: 12px; padding: 30px 46px 26px; border-radius: 34px;
    background: rgba(255,255,255,.1); box-shadow: inset 0 0 0 1px rgba(255,255,255,.26), inset 0 1.5px 0 rgba(255,255,255,.4);
    animation: logo-in .5s var(--ease-out) both, logo-out .55s ease-in 1.05s forwards;
  }
  strong { font: 700 30px/1 'Inter Variable', 'Segoe UI', sans-serif; letter-spacing: -.02em; color: #fff; }
  .leaving .glass { animation: logo-out .2s ease-in forwards; }
  @keyframes logo-in { from { opacity: 0; transform: scale(.94); } }
  @keyframes logo-out { to { opacity: 0; transform: scale(1.04); } }
</style>
