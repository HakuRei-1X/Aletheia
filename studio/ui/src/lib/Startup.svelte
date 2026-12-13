<script lang="ts">
  // Startup: a frosted-glass Aletheia mark floats over soft colour, then
  // swarms of cursors sweep across the window and rebuild every panel,
  // button and lane, wiping the dark away behind them.
  import { onMount } from 'svelte';
  import { NIGHT, reducedMotion } from './goo';

  let { ondone }: { ondone: () => void } = $props();
  let canvas = $state<HTMLCanvasElement>();
  let leaving = $state(false);

  const GLASS_OUT = 1.55, REBUILD = 1.75, LIMIT = 60;
  const ease = (v: number) => { v = Math.min(1, Math.max(0, v)); return v * v * (3 - 2 * v); };
  const out = (v: number) => 1 - (1 - Math.min(1, Math.max(0, v))) ** 3;
  const phase = (t: number, a: number, b: number) => Math.min(1, Math.max(0, (t - a) / (b - a)));
  const rand = (seed: number) => { const x = Math.sin(seed * 127.1 + 311.7) * 43758.5453; return x - Math.floor(x); };

  type Band = { x: number; y: number; w: number; h: number; start: number; dur: number; from: [number, number] };

  // Every visible piece of the interface, down to buttons and lanes.
  function pieces(): DOMRect[] {
    const found: DOMRect[] = [];
    const root = document.querySelector('.app');
    if (!root) return [new DOMRect(0, 0, innerWidth, innerHeight)];
    const usable = (el: Element) => {
      const r = el.getBoundingClientRect(), s = getComputedStyle(el);
      return r.width > 18 && r.height > 14 && s.display !== 'none' && s.visibility !== 'hidden' && s.position !== 'fixed'
        && r.right > 0 && r.bottom > 0 && r.left < innerWidth && r.top < innerHeight;
    };
    const visit = (el: Element, depth: number) => {
      const kids = [...el.children].filter(usable);
      const r = el.getBoundingClientRect();
      if (depth >= 5 || kids.length === 0 || (r.width < 170 && r.height < 70)) { found.push(r); return; }
      // Keep the container's own surface too, so panels fill in under their contents.
      if (depth <= 2) found.push(r);
      kids.forEach((kid) => visit(kid, depth + 1));
    };
    visit(root, 0);
    const seen = new Set<string>();
    return found.filter((r) => { const k = [r.x, r.y, r.width, r.height].map(Math.round).join(); return !seen.has(k) && seen.add(k); })
      .slice(0, LIMIT);
  }

  onMount(() => {
    if (reducedMotion() || !canvas) { ondone(); return; }
    const c = canvas, ctx = c.getContext('2d')!;
    const begin = performance.now();
    let skipped: number | null = null, frame = 0, bands: Band[] | null = null, end = 4.6;
    const skip = () => { const t = (performance.now() - begin) / 1000; if (skipped === null && t > 0.25) { skipped = t; leaving = true; } };
    addEventListener('pointerdown', skip); addEventListener('keydown', skip);

    const plan = () => {
      const list: Band[] = [];
      pieces().forEach((r, i) => {
        const rows = Math.max(1, Math.min(5, Math.round(r.height / 44)));
        const stagger = Math.min(i, 44) * 0.045;
        for (let j = 0; j < rows; j++) {
          const side = rand(i * 9 + j) * 4 | 0, along = rand(i * 5 + j * 3 + 1);
          const from: [number, number] = side === 0 ? [along * innerWidth, -30] : side === 1 ? [innerWidth + 30, along * innerHeight]
            : side === 2 ? [along * innerWidth, innerHeight + 30] : [-30, along * innerHeight];
          list.push({ x: r.x, y: r.y + r.height * j / rows, w: r.width, h: r.height / rows + 0.6,
            start: REBUILD + 0.45 + stagger + j * 0.05, dur: 0.38 + Math.min(0.5, r.width / 1900), from });
        }
      });
      end = list.reduce((m, b) => Math.max(m, b.start + b.dur), REBUILD) + 0.55;
      return list;
    };

    const cursor = (x: number, y: number, scale: number, alpha: number) => {
      ctx.save(); ctx.translate(x, y); ctx.scale(scale, scale); ctx.globalAlpha = alpha;
      ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(0, 16); ctx.lineTo(4.2, 12.2); ctx.lineTo(7.2, 18.6); ctx.lineTo(9.8, 17.4);
      ctx.lineTo(6.9, 11.2); ctx.lineTo(12.4, 11.2); ctx.closePath();
      ctx.fillStyle = '#f56794'; ctx.strokeStyle = 'rgba(255,255,255,.92)'; ctx.lineWidth = 1.4; ctx.lineJoin = 'round';
      ctx.stroke(); ctx.fill(); ctx.restore();
    };

    const draw = () => {
      const dpr = devicePixelRatio || 1, w = innerWidth, h = innerHeight;
      if (c.width !== Math.round(w * dpr)) { c.width = Math.round(w * dpr); c.height = Math.round(h * dpr); }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      let t = (performance.now() - begin) / 1000;
      if (skipped !== null) t = Math.max(t, skipped) + (t - skipped) * 2.5;
      if (!bands && t > 1.0) bands = plan();
      const finish = bands ? end : 4.6;
      if (skipped !== null && t > Math.max(REBUILD, skipped) + 0.35) { ondone(); return; }
      if (t >= finish) { ondone(); return; }
      ctx.globalCompositeOperation = 'source-over'; ctx.globalAlpha = 1;
      ctx.clearRect(0, 0, w, h);
      const fade = 1 - ease(phase(t, finish - 0.4, finish));
      ctx.globalAlpha = fade;
      ctx.fillStyle = NIGHT; ctx.fillRect(0, 0, w, h);
      // Colour for the glass to blur.
      const blobs = 1 - ease(phase(t, GLASS_OUT, REBUILD + 0.2));
      if (blobs > 0) {
        ctx.globalAlpha = blobs * fade;
        const palette = [[245, 103, 148], [138, 92, 255], [197, 53, 101], [255, 190, 150]];
        palette.forEach(([r, g, b], i) => {
          const a = t * (0.5 + i * 0.13) + i * 1.7, x = w / 2 + Math.cos(a) * w * 0.17, y = h / 2 + Math.sin(a * 1.3) * h * 0.2;
          const rad = Math.min(w, h) * (0.3 + i * 0.03) * out(phase(t, 0, 0.8));
          const g2 = ctx.createRadialGradient(x, y, 0, x, y, Math.max(1, rad));
          g2.addColorStop(0, `rgba(${r},${g},${b},.75)`); g2.addColorStop(1, `rgba(${r},${g},${b},0)`);
          ctx.fillStyle = g2; ctx.fillRect(0, 0, w, h);
        });
      }
      ctx.globalAlpha = 1;
      if (bands) {
        // Wipe the dark away behind each cursor, band by band.
        ctx.globalCompositeOperation = 'destination-out';
        for (const b of bands) {
          const p = out(phase(t, b.start, b.start + b.dur));
          if (p > 0) ctx.fillRect(b.x, b.y, b.w * p, b.h);
        }
        ctx.globalCompositeOperation = 'source-over';
        for (const b of bands) {
          const lead = phase(t, b.start - 0.5, b.start), p = out(phase(t, b.start, b.start + b.dur));
          const gone = phase(t, b.start + b.dur, b.start + b.dur + 0.3);
          if (lead <= 0 || gone >= 1) continue;
          let x: number, y: number;
          if (t < b.start) { const k = ease(lead); x = b.from[0] + (b.x - b.from[0]) * k; y = b.from[1] + (b.y + b.h / 2 - b.from[1]) * k - Math.sin(k * Math.PI) * 40; }
          else { x = b.x + b.w * p; y = b.y + b.h / 2 + Math.sin(p * Math.PI * 3) * b.h * 0.16; }
          if (p > 0 && p < 1) {
            const glow = ctx.createLinearGradient(x - 26, 0, x, 0);
            glow.addColorStop(0, 'rgba(245,103,148,0)'); glow.addColorStop(1, 'rgba(245,103,148,.55)');
            ctx.fillStyle = glow; ctx.fillRect(x - 26, b.y, 26, b.h);
          }
          cursor(x, y, 0.95, (1 - gone) * Math.min(1, lead * 2));
        }
      }
      frame = requestAnimationFrame(draw);
    };
    frame = requestAnimationFrame(draw);
    return () => { cancelAnimationFrame(frame); removeEventListener('pointerdown', skip); removeEventListener('keydown', skip); };
  });
</script>

<canvas class="startup" bind:this={canvas} aria-hidden="true"></canvas>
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

<style>
  .startup { position: fixed; inset: 0; width: 100vw; height: 100vh; z-index: 1000; pointer-events: none; }
  .stage { position: fixed; inset: 0; z-index: 1001; display: grid; place-items: center; pointer-events: none; }
  .glass {
    position: relative; overflow: hidden; display: grid; justify-items: center; gap: 12px; padding: 30px 46px 26px;
    border-radius: 38px; background: linear-gradient(145deg, rgba(255,255,255,.2), rgba(255,255,255,.06));
    backdrop-filter: blur(26px) saturate(1.7); -webkit-backdrop-filter: blur(26px) saturate(1.7);
    box-shadow: inset 0 0 0 1px rgba(255,255,255,.3), inset 0 1.5px 0 rgba(255,255,255,.5), inset 0 -12px 30px rgba(255,255,255,.05), 0 30px 80px rgba(0,0,0,.45);
    animation: glass-in .75s cubic-bezier(.2,1.35,.4,1) both, glass-out .45s ease-in 1.55s forwards;
  }
  .glass::after {
    content: ''; position: absolute; inset: -20% auto -20% -60%; width: 45%;
    background: linear-gradient(100deg, transparent, rgba(255,255,255,.4), transparent); transform: skewX(-18deg);
    animation: sheen 1s ease-in-out .6s both;
  }
  strong { font: 700 30px/1 'Inter Variable', 'Segoe UI', sans-serif; letter-spacing: -.02em; color: #fff; text-shadow: 0 1px 12px rgba(197,53,101,.5); }
  .leaving .glass { animation: glass-out .2s ease-in forwards; }
  @keyframes glass-in { from { opacity: 0; transform: scale(.78); filter: blur(10px); } }
  @keyframes glass-out { to { opacity: 0; transform: scale(1.08); filter: blur(8px); } }
  @keyframes sheen { from { left: -60%; } to { left: 140%; } }
</style>
