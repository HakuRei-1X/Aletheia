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

// Draw the tab, neck and pool with a single outline. Coordinates are local
// to the moving label. At separation the base shrinks back into the tab strip.
export function bridge(dx: number, dy: number, width = 96) {
  const distance = Math.hypot(dx, dy);
  if (dy >= -6 || distance >= 82 || Math.abs(dx) > -dy * 1.45) return '';
  const stretch = distance / 82;
  const h = 14 + 4 * stretch;
  const r = width / 2;
  const shoulder = Math.min(r * .74, r - h + 3);
  const waist = shoulder * (1 - stretch) ** 2;
  const pool = r * (1 - .9 * stretch);
  const y = -dy + 11;
  const gap = y - h;
  const w = -dx * .48;
  const mid = h + gap * .5;
  const depth = Math.min(gap * .28, 9 * (1 - stretch ** 2));
  return [
    'M', shoulder,h,
    'C', r + 3,h, r + 3,-h, r - h,-h,
    'H', h - r,
    'C', -r - 3,-h, -r - 3,h, -shoulder,h,
    'C', -waist,h, w - waist,mid - gap * .17, w - waist,mid,
    'S', -dx - pool,y - depth * .48, -dx - pool,y - depth * .32,
    'Q', -dx - pool,y, -dx,y,
    'T', -dx + pool,y - depth * .32,
    'C', -dx + pool,y - depth * .48, w + waist,mid + gap * .17, w + waist,mid,
    'S', waist,h, shoulder,h, 'Z'
  ].join(' ');
}
