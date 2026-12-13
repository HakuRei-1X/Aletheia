<script lang="ts">
  // Startup: a frosted-glass Aletheia mark floats over soft colour while
  // swarms of cursors wander at random, then click tiles of the window one
  // by one, in no order, and rebuild the whole interface behind the glass.
  import { onMount } from 'svelte';
  import { NIGHT, reducedMotion } from './goo';

  let { ondone }: { ondone: () => void } = $props();
  let back = $state<HTMLCanvasElement>();
  let front = $state<HTMLCanvasElement>();
  let leaving = $state(false);

  const CURSORS = 70, TS = 24, FIRST = 0.35, BUILD = 1.3, SPREAD = 2.1;
  const ease = (v: number) => { v = Math.min(1, Math.max(0, v)); return v * v * (3 - 2 * v); };
  const out = (v: number) => 1 - (1 - Math.min(1, Math.max(0, v))) ** 3;
  const phase = (t: number, a: number, b: number) => Math.min(1, Math.max(0, (t - a) / (b - a)));
  let seed = 7;
  const rnd = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };

  type Hop = { at: number; dur: number; x0: number; y0: number; cx: number; cy: number; x1: number; y1: number };
  type Walker = { hops: Hop[]; start: [number, number]; tint: number; x: number; y: number; t: number };

  onMount(() => {
    if (reducedMotion() || !back || !front) { ondone(); return; }
    const bctx = back.getContext('2d')!, fctx = front.getContext('2d')!;
    const begin = performance.now();
    let skipped: number | null = null, frame = 0, finish = 5.8, planned = false;
    seed = (Date.now() % 100000) + 7;
    const skip = () => { const t = (performance.now() - begin) / 1000; if (skipped === null && t > 0.25) { skipped = t; leaving = true; } };
    addEventListener('pointerdown', skip); addEventListener('keydown', skip);

    const W = innerWidth, H = innerHeight, cols = Math.ceil(W / TS), rows = Math.ceil(H / TS), total = cols * rows;
    const revealAt = new Float32Array(total).fill(-1);
    const edge = (): [number, number] => { const k = (rnd() * 4) | 0, u = rnd();
      return k === 0 ? [u * W, -30] : k === 1 ? [W + 30, u * H] : k === 2 ? [u * W, H + 30] : [-30, u * H]; };
    const hop = (wk: Walker, x1: number, y1: number, dur: number, wait = 0): number => {
      const at = wk.t + wait;
      wk.hops.push({ at, dur, x0: wk.x, y0: wk.y, cx: (wk.x + x1) / 2 + (rnd() - .5) * 220, cy: (wk.y + y1) / 2 + (rnd() - .5) * 220, x1, y1 });
      wk.x = x1; wk.y = y1; wk.t = at + dur; return at + dur;
    };
    const walkers: Walker[] = [];
    for (let n = 0; n < CURSORS; n++) {
      const start = edge(), wk: Walker = { hops: [], start, tint: rnd(), x: start[0], y: start[1], t: FIRST + rnd() * 0.5 };
      // Wander at random over the logo until the rebuild starts.
      for (let k = 0, more = 1 + ((rnd() * 3) | 0); k < more; k++) hop(wk, rnd() * W, rnd() * H, 0.4 + rnd() * 0.4, rnd() * 0.12);
      walkers.push(wk);
    }

    // The interface under every tile: whichever element is there owns the tile.
    const plan = () => {
      const groups = new Map<Element, number[]>();
      for (let i = 0; i < total; i++) {
        const el = document.elementFromPoint(Math.min(W - 1, ((i % cols) + 0.5) * TS), Math.min(H - 1, (Math.floor(i / cols) + 0.5) * TS));
        const key = el ?? document.documentElement;
        (groups.get(key) ?? groups.set(key, []).get(key)!).push(i);
      }
      // Surfaces tend to appear before the small controls on them, but in no strict order.
      const list = [...groups.values()].map((g) => [g, g.length * (0.4 + rnd() * 1.2)] as const).sort((p, q) => q[1] - p[1]).map((p) => p[0]);
      const crew = Math.min(CURSORS, Math.max(24, Math.ceil(list.length / 3)));
      let last = BUILD;
      list.forEach((tiles, rank) => {
        const wk = walkers[rank % crew];
        const planned = BUILD + (rank / list.length) * SPREAD;
        const dur = 0.45 + Math.min(0.6, tiles.length / 300) + rnd() * 0.2;
        const clicks = Math.min(3, Math.ceil(tiles.length / 8));
        const order = [...tiles].sort(() => rnd() - .5);
        const spot = (i: number): [number, number] => [((i % cols) + 0.3 + rnd() * 0.4) * TS, (Math.floor(i / cols) + 0.3 + rnd() * 0.4) * TS];
        const wait = Math.max(0, planned - wk.t);
        // Arrive, then hop between random tiles of the piece; each click opens that tile.
        const [fx, fy] = spot(order[0]);
        const arrived = hop(wk, fx, fy, 0.35 + rnd() * 0.25, wait);
        revealAt[order[0]] = arrived;
        for (let k = 1; k < clicks; k++) {
          const [nx, ny] = spot(order[k]);
          revealAt[order[k]] = hop(wk, nx, ny, 0.2 + rnd() * 0.18, 0.03 + rnd() * 0.1);
        }
        const from = arrived, to = Math.max(wk.t, arrived + dur);
        for (let k = clicks; k < order.length; k++) revealAt[order[k]] = from + rnd() * (to - from);
        last = Math.max(last, to, wk.t);
      });
      finish = last + 0.9;
      planned = true;
    };

    const cursor = (c: CanvasRenderingContext2D, x: number, y: number, alpha: number, tint: number) => {
      c.save(); c.translate(x, y); c.rotate((tint - .5) * 0.5); c.globalAlpha = alpha;
      c.beginPath(); c.moveTo(0, 0); c.lineTo(0, 16); c.lineTo(4.2, 12.2); c.lineTo(7.2, 18.6); c.lineTo(9.8, 17.4);
      c.lineTo(6.9, 11.2); c.lineTo(12.4, 11.2); c.closePath();
      c.fillStyle = tint < 0.34 ? '#ffffff' : tint < 0.67 ? '#9a979e' : '#f56794'; c.strokeStyle = tint < 0.34 ? 'rgba(20,16,24,.55)' : 'rgba(255,255,255,.85)'; c.lineWidth = 1.4; c.lineJoin = 'round';
      c.stroke(); c.fill(); c.restore();
    };
    const at = (h: Hop, u: number): [number, number] => { const k = ease(u), m = 1 - k;
      return [m * m * h.x0 + 2 * m * k * h.cx + k * k * h.x1, m * m * h.y0 + 2 * m * k * h.cy + k * k * h.y1]; };

    const draw = () => {
      const dpr = devicePixelRatio || 1, w = innerWidth, h = innerHeight;
      for (const c of [back!, front!]) if (c.width !== Math.round(w * dpr)) { c.width = Math.round(w * dpr); c.height = Math.round(h * dpr); }
      let t = (performance.now() - begin) / 1000;
      if (skipped !== null) t = Math.max(t, skipped) + (t - skipped) * 2.5;
      if (!planned && t > 0.9) plan();
      if (t >= finish || (skipped !== null && t > Math.max(BUILD, skipped) + 0.35)) { ondone(); return; }
      bctx.setTransform(dpr, 0, 0, dpr, 0, 0); fctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      bctx.globalCompositeOperation = 'source-over'; bctx.globalAlpha = 1; bctx.clearRect(0, 0, w, h); fctx.clearRect(0, 0, w, h);
      const fade = 1 - ease(phase(t, finish - 0.45, finish));
      bctx.globalAlpha = fade; bctx.fillStyle = NIGHT; bctx.fillRect(0, 0, w, h);
      const palette = [[245, 103, 148], [138, 92, 255], [197, 53, 101], [255, 190, 150]];
      palette.forEach(([r, g, b], i) => {
        const a = t * (0.5 + i * 0.13) + i * 1.7, x = w / 2 + Math.cos(a) * w * 0.17, y = h / 2 + Math.sin(a * 1.3) * h * 0.2;
        const rad = Math.min(w, h) * (0.22 + i * 0.02) * out(phase(t, 0, 0.8));
        const g2 = bctx.createRadialGradient(x, y, 0, x, y, Math.max(1, rad));
        g2.addColorStop(0, `rgba(${r},${g},${b},.3)`); g2.addColorStop(1, `rgba(${r},${g},${b},0)`);
        bctx.fillStyle = g2; bctx.fillRect(0, 0, w, h);
      });
      bctx.globalAlpha = 1;
      // A tile pops open the moment a cursor clicks it.
      bctx.globalCompositeOperation = 'destination-out';
      // Whole device pixels with shared edges, so no seams show between tiles.
      bctx.setTransform(1, 0, 0, 1, 0, 0);
      const cell = TS * dpr;
      for (let i = 0; i < total; i++) {
        const r = revealAt[i];
        if (r < 0 || t < r) continue;
        bctx.globalAlpha = phase(t, r, r + 0.2);
        const x0 = Math.floor((i % cols) * cell), y0 = Math.floor(Math.floor(i / cols) * cell);
        bctx.fillRect(x0, y0, Math.ceil(((i % cols) + 1) * cell) - x0, Math.ceil((Math.floor(i / cols) + 1) * cell) - y0);
      }
      bctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      bctx.globalAlpha = 1;
      bctx.globalCompositeOperation = 'source-over';
      for (const wk of walkers) {
        const hop = [...wk.hops].reverse().find((q) => t >= q.at);
        const first = wk.hops[0];
        let x: number, y: number, alpha = 1;
        if (!hop) {
          const u = phase(t, first.at - 0.4, first.at);
          if (u <= 0) continue;
          x = wk.start[0] + (first.x0 - wk.start[0]) * ease(u); y = wk.start[1] + (first.y0 - wk.start[1]) * ease(u);
        } else {
          const u = phase(t, hop.at, hop.at + hop.dur); [x, y] = at(hop, u);
          if (hop === wk.hops[wk.hops.length - 1]) alpha = 1 - phase(t, hop.at + hop.dur + 0.1, hop.at + hop.dur + 0.5);
        }
        if (alpha > 0) cursor(fctx, x, y, alpha * fade, wk.tint);
      }
      frame = requestAnimationFrame(draw);
    };
    draw(); // first frame is painted with the page, so the interface never shows early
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
    position: relative; overflow: hidden; display: grid; justify-items: center; gap: 12px; padding: 30px 46px 26px;
    border-radius: 38px; background: linear-gradient(145deg, rgba(255,255,255,.2), rgba(255,255,255,.06));
    backdrop-filter: blur(26px) saturate(1.7); -webkit-backdrop-filter: blur(26px) saturate(1.7);
    box-shadow: inset 0 0 0 1px rgba(255,255,255,.3), inset 0 1.5px 0 rgba(255,255,255,.5), inset 0 -12px 30px rgba(255,255,255,.05), 0 30px 80px rgba(0,0,0,.45);
    animation: glass-in .75s cubic-bezier(.2,1.35,.4,1) both, glass-out .5s ease-in 2.6s forwards;
  }
  strong { font: 700 30px/1 'Inter Variable', 'Segoe UI', sans-serif; letter-spacing: -.02em; color: #fff; }
  .leaving .glass { animation: glass-out .2s ease-in forwards; }
  @keyframes glass-in { from { opacity: 0; transform: scale(.78); filter: blur(10px); } }
  @keyframes glass-out { to { opacity: 0; transform: scale(1.08); filter: blur(8px); } }
</style>
