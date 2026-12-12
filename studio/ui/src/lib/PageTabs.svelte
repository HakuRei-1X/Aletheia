<script lang="ts">
  import { tick } from 'svelte';
  import { bridge, dockAreas, dropZone, movePage, type Dock, type Page } from './workspace';
  import { reducedMotion } from './goo';

  let { page, order, pick, ondock, onorder, onreset, upper }: {
    page: Page; order: Page[]; pick: (page: Page) => void; ondock: (page: Page, side: Dock) => void;
    onorder: (order: Page[]) => void; onreset: () => void; upper: HTMLElement | undefined;
  } = $props();
  type Pull = {
    name: Page; id: number; from: number; x: number; y: number; centerX: number; centerY: number;
    width: number; scale: number; dx: number; dy: number; moving: boolean; slot: number;
    dock: Dock | null; areas: ReturnType<typeof dockAreas>; still: boolean;
  };
  let pull = $state<Pull | null>(null);
  let menu = $state<Page | null>(null);
  let buttons: Partial<Record<Page, HTMLButtonElement>> = {};
  let popup = $state<HTMLDivElement>();
  let suppress: Page | null = null;
  let description = $state('');
  const active = $derived(order.indexOf(page));
  const drag = $derived(pull?.moving ? pull : null);
  const detached = $derived(drag && Math.abs(drag.dy) > 24);
  const sides = ['left','right'] as const;
  const join = $derived(drag && !drag.still ? bridge(drag.dx, drag.dy, drag.width / drag.scale) : '');

  function adjacent(by: number) {
    const target = order[active + by];
    if (target) pick(target);
  }

  function start(e: PointerEvent, name: Page) {
    if (!e.isPrimary || e.button !== 0 || !upper || pull) return;
    menu = null;
    suppress = null;
    const button = e.currentTarget as HTMLButtonElement;
    const box = button.getBoundingClientRect();
    const scale = box.height / button.offsetHeight;
    try { button.setPointerCapture(e.pointerId); } catch { return; }
    const from = order.indexOf(name);
    const areas = dockAreas(upper.getBoundingClientRect(),
      upper.querySelector('.dock:not(.right) > section')?.getBoundingClientRect(),
      upper.querySelector('.dock.right > section, aside.glass')?.getBoundingClientRect());
    pull = { name, id:e.pointerId, from, x:e.clientX, y:e.clientY, width:box.width, scale,
      centerX:(box.left + box.width / 2) / scale, centerY:(box.top + box.height / 2) / scale,
      dx:0, dy:0, moving:false, slot:from, dock:null, areas,
      still:reducedMotion() || document.documentElement.classList.contains('reduce-motion') };
  }

  function move(e: PointerEvent) {
    if (!pull || e.pointerId !== pull.id) return;
    const dx = e.clientX - pull.x, dy = e.clientY - pull.y;
    if (!pull.moving && Math.hypot(dx, dy) < 6 * pull.scale) return;
    pull.moving = true;
    pull.dx = dx / pull.scale;
    pull.dy = dy / pull.scale;
    pull.slot = Math.abs(pull.dy) <= 24 ? Math.min(order.length - 1, Math.max(0, pull.from + Math.round(dx / pull.width))) : pull.from;
    pull.dock = dropZone(e.clientX, e.clientY, pull.areas);
  }

  function cancel() {
    if (!pull) return;
    const {name,id,moving} = pull;
    pull = null;
    if (moving) { suppress = name; setTimeout(() => { if (suppress === name) suppress = null; }, 300); }
    if (buttons[name]?.hasPointerCapture(id)) buttons[name]?.releasePointerCapture(id);
  }

  function finish(e: PointerEvent) {
    if (pull?.id !== e.pointerId) return;
    move(e);
    const last = pull;
    cancel();
    if (!last.moving) return;
    if (last.dock) dock(last.name,last.dock);
    else if (last.from !== last.slot) reorder(last.name,last.slot);
    else settle(last.name);
  }

  async function settle(name: Page, side?: Dock) {
    await tick();
    const button = buttons[name];
    if (!button || reducedMotion() || document.documentElement.classList.contains('reduce-motion')) return;
    if (side) {
      const panel = upper?.querySelector('.dock[data-page="' + name + '"] > section');
      panel?.animate([
        { transform: 'translateX(' + (side === 'left' ? -6 : 6) + 'px) scale(.986)', opacity:.74 },
        { transform: 'none', opacity:1 }
      ], { duration:220, easing:'cubic-bezier(.18,.78,.22,1)' });
    }
    button.animate([
      {transform:'scale(.94,1.07)', borderRadius:'14px'},
      {transform:'scale(1.035,.96)', offset:.48},
      {transform:'none', borderRadius:'6px'}
    ], {duration:260, easing:'ease-out'});
  }

  function shift(i: number) {
    if (!drag || i === drag.from || detached) return 0;
    if (drag.from < i && i <= drag.slot) return -100;
    if (drag.slot <= i && i < drag.from) return 100;
    return 0;
  }

  function reorder(name: Page, slot: number) {
    onorder(movePage(order, name, slot));
    description = name + ' moved to position ' + (slot + 1);
    void settle(name);
    void tick().then(() => buttons[name]?.focus({preventScroll:true}));
  }

  function dock(name: Page, side: Dock) {
    menu = null;
    ondock(name,side);
    description = name + ' opened in the ' + side + ' panel';
    void settle(name,side);
    buttons[name]?.focus({preventScroll:true});
  }

  async function options(e: Event, name: Page) {
    e.preventDefault();
    e.stopPropagation();
    cancel();
    menu = name;
    await tick();
    popup?.querySelector('button')?.focus();
  }
  function key(e: KeyboardEvent, name: Page) {
    if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) return options(e,name);
    if (e.key === ' ' || e.key === 'Enter') { e.stopPropagation(); return; }
    if (!['ArrowLeft','ArrowRight'].includes(e.key)) return;
    e.preventDefault();
    e.stopPropagation();
    const left = e.key === 'ArrowLeft';
    const slot = order.indexOf(name) + (left ? -1 : 1);
    if (e.altKey) dock(name,left ? 'left' : 'right');
    else if (order[slot] && e.shiftKey) reorder(name,slot);
    else if (order[slot]) buttons[order[slot]]?.focus();
  }

  function escape(e: KeyboardEvent) {
    if (e.key !== 'Escape' || (!menu && !pull)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (menu) buttons[menu]?.focus();
    menu = null;
    cancel();
  }
</script>

<svelte:window onblur={() => { cancel(); menu = null; }} onresize={cancel}
  onkeydowncapture={escape} onpointerdown={(e) => { if (menu && !popup?.contains(e.target as Node)) menu = null; }} />

{#snippet sideIcon(side: Dock)}
  <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
    <rect x="1" y="2" width="14" height="12" rx="2.5" stroke="currentColor"/>
    <rect x={side === 'left' ? 3 : 9} y="4" width="4" height="8" rx="1" fill="currentColor"/>
  </svg>
{/snippet}

<nav class="pages" aria-label="Pages">
  <button class="ib workflow back" disabled={active === 0} onclick={() => adjacent(-1)}
    title={order[active-1]}><span aria-hidden="true">‹</span> Back</button>
  <div class="seg" style:--i={active} style:--n={order.length}>
    <span class="thumb-slide" class:ghost={drag?.name === page} aria-hidden="true"></span>
    {#each order as name, i (name)}
      <button bind:this={buttons[name]} class:on={page === name} class:lifted={drag?.name === name}
        style:--shift={shift(i) + '%'} aria-current={page === name ? 'step' : undefined}
        title="Drag to either panel or sideways to reorder. Right-click for options."
        aria-describedby="page-shortcuts"
        onpointerdown={(e) => start(e,name)} onpointermove={move} onpointerup={finish}
        onlostpointercapture={(e) => { if (pull?.id === e.pointerId) cancel(); }}
        onpointercancel={cancel} oncontextmenu={(e) => options(e,name)} onkeydown={(e) => key(e,name)}
        onclick={(e) => { if (suppress !== name || !e.detail) pick(name); suppress = null; }}>{name}</button>
    {/each}
    {#if menu}
      <div class="options" role="group" aria-label={menu + ' placement'} bind:this={popup}
        style:--slot={order.indexOf(menu)} onfocusout={(e) => { if (!popup?.contains(e.relatedTarget as Node | null)) menu = null; }}>
        {#each sides as side}
          <button onclick={() => dock(menu!, side)}>
            {@render sideIcon(side)} {side === 'left' ? 'Left panel' : 'Right panel'}
            <kbd>Alt {side === 'left' ? '←' : '→'}</kbd>
          </button>
        {/each}
        <button onclick={() => { menu = null; onreset(); }}>Reset page layout</button>
      </div>
    {/if}
  </div>
  <button class="ib workflow next" disabled={active === order.length-1} onclick={() => adjacent(1)}
    title={order[active+1]}>Next <span aria-hidden="true">›</span></button>
  <span class="sr" id="page-shortcuts">Alt and left or right arrow to dock. Shift and arrow to reorder.</span>
  <span class="sr" aria-live="polite">{description}</span>
</nav>

{#if drag}
  <div class="drag-layer" aria-hidden="true">
    {#if detached}
      {#each sides as side}
        {@const box = drag.areas[side]}
        <div class="target" class:hot={drag.dock === side}
          style:top={box.top / drag.scale + 'px'} style:height={(box.bottom-box.top) / drag.scale + 'px'}
          style:left={box.left / drag.scale + 'px'} style:width={(box.right-box.left) / drag.scale + 'px'}>
          <span>{@render sideIcon(side)}{side === 'left' ? 'Left panel' : 'Right panel'}</span>
        </div>
      {/each}
    {/if}
    <div class="origin" style:left={drag.centerX + 'px'} style:top={drag.centerY + 'px'}>
      {#if detached && !join && !drag.still}<div class="ripple"></div>{/if}
      <div class="drop" class:joined={!!join} class:round={detached && !drag.still}
        style:width={drag.width/drag.scale+'px'} style:transform={'translate(-50%,-50%) translate('+drag.dx+'px,'+drag.dy+'px)'}>
        {#if join}
          <svg class="bridge" width="1" height="1">
            <defs>
              <linearGradient id="meniscus" gradientUnits="userSpaceOnUse" x1="0" y1="-18" x2="0" y2={-drag.dy+11}>
                <stop stop-color="#ffffff" stop-opacity=".76"/>
                <stop offset=".06" stop-color="var(--rose)" stop-opacity=".8"/>
                <stop offset=".24" stop-color="var(--wine-deep)" stop-opacity=".96"/>
                <stop offset=".46" stop-color="var(--wine-deep)" stop-opacity=".92"/>
                <stop offset=".8" stop-color="var(--rose)" stop-opacity=".55"/>
                <stop offset="1" stop-color="var(--rose)" stop-opacity=".12"/>
              </linearGradient>
            </defs>
            <path d={join} fill="url(#meniscus)" stroke="#ffffff73" stroke-width=".9"/>
          </svg>
        {/if}
        <span>{drag.name}</span>
      </div>
    </div>
  </div>
{/if}

<style>
  .pages { --page-width: clamp(56px, 9vw, 96px); position: relative; height: 45px; flex: none; display: flex; align-items: center; justify-content: center; background: var(--panel-2); border-top: 1px solid var(--hair); }
  .seg { position: relative; display: grid; grid-template-columns: repeat(var(--n), var(--page-width)); padding: 2px; border-radius: 9px; background: rgba(118,118,128,.22); }
  .thumb-slide { position: absolute; top: 2px; bottom: 2px; left: 2px; width: var(--page-width); border-radius: 7px; background: #636366;
    box-shadow: inset 0 1px rgba(255,255,255,.1), 0 2px 5px rgba(0,0,0,.2); transform: translateX(calc(var(--i) * var(--page-width))); transition: transform .31s cubic-bezier(.3,1.17,.58,1); }
  .thumb-slide.ghost { opacity: .25; }
  .seg > button { position: relative; height: 28px; border: 0; border-radius: 7px; background: transparent; color: #c7c7cc; font-weight: 500; touch-action: none; cursor: grab; }
  .seg > button, .seg > button:active:not(:disabled) { transform: translateX(var(--shift)); transition: transform .16s ease, background .16s ease; }
  .seg > button.on { color: #fff; font-weight: 600; }
  .seg > button:hover { color: #fff; background: var(--hair); }
  .seg > button.lifted { color: transparent; cursor: grabbing; background: transparent; }
  .seg button:focus-visible { outline: 1px solid var(--rose); outline-offset: -2px; }
  .workflow { position: absolute; }
  .workflow.back { left: 12px; }
  .workflow.next { right: 12px; }
  .workflow span { font-size: 15px; }
  @media (max-width: 900px) {
    .pages { position: static; gap: 8px; }
    .workflow { position: static; padding-inline: 6px; }
  }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .options { position: absolute; z-index: 24; bottom: calc(100% + 6px); left: calc(2px + (var(--slot) + .5) * var(--page-width)); transform: translateX(-50%); display: grid; width: 184px; background: #28282e; border-radius: 10px; padding: 4px; border: 1px solid var(--glass-edge); box-shadow: 0 8px 28px #0006; }
  .options kbd { margin-left: auto; font: inherit; color: var(--soft); font-size: 11px; }
  .options button { display: flex; align-items: center; gap: 9px; background: transparent; text-align: left; border: 0; padding: 7px 10px; border-radius: 6px; }
  .options button:hover { background: var(--wine); }
  .options button:last-child { border-top: 1px solid var(--hair); color: var(--soft); }
  .drag-layer { position: fixed; inset: 0; pointer-events: none; z-index: 120; }
  .target { position: absolute; display: flex; justify-content: center; align-items: start; padding-top: min(132px, 19vh);
    box-shadow: inset 0 0 0 1px transparent; border-radius: var(--radius); transition: background .14s, box-shadow .14s; }
  .target span { display: flex; gap: 8px; align-items: center; font-weight: 500; color: #e9e7eb; background: #232328f5;
    padding: 7px 13px; border: 1px solid #ffffff35; border-radius: 22px; box-shadow: 0 4px 16px #0005; transition: transform .22s var(--spring); }
  .target.hot { box-shadow: inset 0 0 0 1px var(--rose), inset 0 0 40px color-mix(in srgb, var(--rose) 13%, transparent);
    background: color-mix(in srgb, var(--wine-deep) 30%, transparent); }
  .target.hot span { background: var(--rose); color: #21191e; transform: scale(1.06); }
  .origin { position: absolute; }
  .bridge { position: absolute; left: 50%; top: 50%; overflow: visible; }
  .drop { position: absolute; height: 28px; color: white; display: grid; place-items: center; font-weight: 600;
    filter: drop-shadow(0 4px 6px #0005); }
  .drop span { position: relative; text-shadow: 0 1px 3px #0006; }
  .drop:not(.joined)::before { content: ''; position: absolute; inset: 0; background: #636366; border-radius: 7px; }
  .drop.round:not(.joined)::before { inset: -4px 0; border-radius: 30px;
    background: radial-gradient(ellipse at 28% -22%, #ffffff60, transparent 57%),
      linear-gradient(165deg, color-mix(in srgb, var(--rose) 50%, #323139), var(--wine-deep) 74%, var(--wine));
    box-shadow: inset 0 1px 1px #ffffffad, inset 0 -1px 2px #ffffff63, inset 0 0 0 1px #ffffff38;
    animation: release .34s ease-out both; }
  .ripple { position: absolute; width: 62px; height: 8px; left: -31px; top: 3px; border-radius: 50%; background: var(--rose); animation: recoil .32s ease-out both; }
  @keyframes release { from { transform: scale(.91,1.16); } 46% { transform: scale(1.04,.94); } to { transform: none; } }
  @keyframes recoil { from { transform: scale(.65,1.2); opacity: .55; } to { transform: scale(1.4,.25); opacity: 0; } }
</style>
