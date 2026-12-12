export const pages = ['Media', 'Edit', 'Audio', 'Lyrics', 'Look', 'Deliver'] as const;
export type Page = typeof pages[number];
export type Dock = 'left' | 'right';
export type Arrangement = { order: Page[]; placement: Partial<Record<Page, Dock>> };
export type Panels = { left: Page | null; right: Page | null; active: Page };
export const storageKey = 'studio.workspace.v1';

export function arrangement(raw: string | null): Arrangement {
  const result: Arrangement = { order: [...pages], placement: {} };
  try {
    const data = JSON.parse(raw ?? '{}');
    if (Array.isArray(data.order) && data.order.length === pages.length && pages.every(p => data.order.includes(p))) {
      result.order = data.order;
    }
    for (const p of pages) {
      const side = data.placement?.[p];
      if (side === 'left' || side === 'right') result.placement[p] = side;
    }
  } catch { /* A damaged preference must never hide a page. */ }
  return result;
}

export function movePage(order: Page[], page: Page, index: number) {
  const next = order.filter(p => p !== page);
  next.splice(Math.max(0, Math.min(index, next.length)), 0, page);
  return next;
}

export function place(panels: Panels, name: Page, dock: Dock): Panels {
  const next = { ...panels, active: name };
  const other = dock === 'left' ? 'right' : 'left';
  if (next[other] === name) next[other] = null;
  next[dock] = name;
  return next;
}

export function restoreSide(panels: Panels): Panels {
  if (!panels.right) return panels;
  const left = panels.left ?? panels.right;
  return {left, right:null, active:left};
}

// Read the actual panel edges once per gesture, in viewport pixels. Reserve a
// landing area at a closed edge without letting either target cross the viewer.
export type Bounds = Pick<DOMRect,'left'|'right'|'top'|'bottom'>;
export function dockAreas(area: Bounds, left?: Bounds, right?: Bounds) {
  const width = area.right - area.left;
  const edge = (size: number) => Math.min(width * .37, size || width * .26);
  const {top,bottom} = area;
  return {
    left: {top,bottom,left:area.left, right:area.left + edge(left ? left.right - left.left : 0)},
    right: {top,bottom,right:area.right, left:area.right - edge(right ? right.right - right.left : 0)}
  };
}

export function dropZone(x: number, y: number, areas: ReturnType<typeof dockAreas>): Dock | null {
  for (const side of ['left','right'] as const) {
    const box = areas[side];
    if (x >= box.left && x <= box.right && y >= box.top && y <= box.bottom) return side;
  }
  return null;
}

// The liquid is drawn from the rail's top edge. The two curves start flat
// and turn upward under the moving tab, pinching off just before it breaks free.
export function bridge(dx: number, dy: number, width = 96) {
  if (dy >= -14 || Math.abs(dx) > -dy) return '';
  const distance = Math.hypot(dx, dy);
  if (distance >= 60) return '';
  const lift = Math.max(0, -dy - 24);
  const t = Math.max(0, (distance - 26) / 34);
  const base = width * .46;
  const neck = Math.min(width * .28, 22) * (1 - t) + 2;
  const x = dx * .56;
  const y = -lift * .48;
  return [
    'M', -base,0,
    'C', -base * .42,0, x - neck,y * .55, x - neck,y,
    'S', dx - neck * 1.7,-lift, dx,-lift - 3,
    'C', dx + neck * 1.7,-lift, x + neck,y * 1.45, x + neck,y,
    'S', base * .42,0, base,0, 'Z'
  ].join(' ');
}
