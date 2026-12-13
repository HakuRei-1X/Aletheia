// Liquid glass: the backdrop is refracted through an SVG displacement map
// shaped like a glass slab with a rounded bezel. Light bends most at the
// edges, the centre stays clear, and a specular rim catches light. Chromium
// (WebView2) runs SVG filters inside backdrop-filter; anywhere that fails the
// element keeps its plain frosted blur.
let counter = 0;

function host(): SVGSVGElement {
  let svg = document.getElementById('liquid-defs') as unknown as SVGSVGElement | null;
  if (!svg) {
    svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.id = 'liquid-defs';
    svg.setAttribute('aria-hidden', 'true');
    svg.style.cssText = 'position:absolute;width:0;height:0;overflow:hidden';
    document.body.appendChild(svg);
  }
  return svg;
}

// A round bevel on an otherwise flat pane. The normal leans away
// from the viewer at the edge. Snell's law gives the ray angle in glass.
// Only the near interface is modeled. Strength sets apparent thickness.
export function bevelRay(depth: number, index = 1.5) {
  const sine = Math.min(1, Math.max(0, 1 - depth));
  const angle = Math.asin(sine);
  return Math.tan(angle - Math.asin(sine / index));
}

// R/G encode a sampling offset, B is reflected light from the upper
// left and a weaker highlight from the opposite side. Foreground text
// never goes through the lens. Mirror the geometry across both axes.
export function lensPixels(data: Uint8ClampedArray, w: number, h: number, radius: number, bezel: number) {
  const r = Math.max(1, Math.min(radius, w / 2, h / 2));
  const band = Math.max(1, Math.min(bezel, w / 2, h / 2));
  const normalizer = 127 / bevelRay(0);
  // Most of the map is flat. Fill it in a single pass, then visit
  // just the edge strips. Canvas ImageData is RGBA.
  const neutral = new Uint8Array([128, 128, 0, 255]);
  new Uint32Array(data.buffer, data.byteOffset, w * h).fill(new Uint32Array(neutral.buffer)[0]);
  for (let y = 0; y < Math.ceil(h / 2); y++) {
    const v = y + .5;
    const limit = v <= Math.max(r,band) ? Math.ceil(w / 2) : Math.ceil(band);
    for (let x = 0; x < limit; x++) {
      const u = x + .5;
      const a = Math.max(0, r - u), b = Math.max(0, r - v);
      const length = Math.sqrt(a*a + b*b);
      const distance = length ? r - length : Math.min(u, v);
      if (distance < 0 || distance >= band) continue;
      const nx = length ? a / length : Number(u < v);
      const ny = length ? b / length : Number(u >= v);
      const magnitude = normalizer * bevelRay(distance / band);
      const dx = Math.round(nx * magnitude), dy = Math.round(ny * magnitude);
      const light = 210 * Math.exp(-distance / 1.65);
      for (let i = 0; i < 4; i++) {
        const sx = i & 1 ? -1 : 1, sy = i & 2 ? -1 : 1;
        const o = 4 * ((sy > 0 ? y : h - y - 1) * w + (sx > 0 ? x : w - x - 1));
        data[o] = 128 + sx * dx;
        data[o+1] = 128 + sy * dy;
        const dot = .6 * sx * nx + .8 * sy * ny;
        data[o+2] = light * dot * dot * (dot > 0 ? 1 : .44);
      }
    }
  }
}

function displacementMap(w: number, h: number, radius: number, bezel: number) {
  // Keep the resize cost and the displaced backdrop texture bounded
  // when a user maximizes a separate Céline window.
  const scale = Math.min(1, 640 / Math.max(w, h));
  const c = document.createElement('canvas');
  c.width = Math.max(2, Math.round(w * scale));
  c.height = Math.max(2, Math.round(h * scale));
  const g = c.getContext('2d')!;
  const img = g.createImageData(c.width, c.height);
  lensPixels(img.data, c.width, c.height, radius * scale, bezel * scale);
  g.putImageData(img, 0, 0);
  return c.toDataURL();
}

export interface LiquidOptions { radius?: number; bezel?: number; strength?: number; blur?: number }

/** Svelte action: `<div use:liquid={{ radius: 14 }}>`. */
export function liquid(node: HTMLElement, options: LiquidOptions = {}) {
  if (!CSS.supports('backdrop-filter', 'url(#glass)') || !('SVGFEDisplacementMapElement' in window)) return;
  const id = `liquid-${++counter}`;
  const ns = 'http://www.w3.org/2000/svg';
  const filter = document.createElementNS(ns, 'filter');
  filter.id = id;
  filter.setAttribute('color-interpolation-filters', 'sRGB');
  filter.setAttribute('x', '0'); filter.setAttribute('y', '0'); filter.setAttribute('width', '100%'); filter.setAttribute('height', '100%');
  filter.setAttribute('filterUnits', 'userSpaceOnUse');
  const image = document.createElementNS(ns, 'feImage');
  image.setAttribute('result', 'map'); image.setAttribute('x', '0'); image.setAttribute('y', '0');
  image.setAttribute('preserveAspectRatio', 'none');
  const blur = document.createElementNS(ns, 'feGaussianBlur');
  blur.setAttribute('in', 'SourceGraphic'); blur.setAttribute('result', 'soft');
  const shift = document.createElementNS(ns, 'feDisplacementMap');
  shift.setAttribute('in', 'soft'); shift.setAttribute('in2', 'map');
  shift.setAttribute('xChannelSelector', 'R'); shift.setAttribute('yChannelSelector', 'G');
  shift.setAttribute('result', 'refracted');
  blur.setAttribute('edgeMode', 'duplicate');
  const glint = document.createElementNS(ns, 'feColorMatrix');
  glint.setAttribute('in', 'map');
  glint.setAttribute('values', '0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  0 0 1 0 0');
  glint.setAttribute('result', 'reflection');
  const finish = document.createElementNS(ns, 'feComposite');
  finish.setAttribute('in', 'reflection');
  finish.setAttribute('in2', 'refracted');
  finish.setAttribute('operator', 'over');
  filter.append(image, blur, shift, glint, finish);
  host().appendChild(filter);

  let opts = options, last = '';
  const draw = () => {
    const w = Math.round(node.offsetWidth), h = Math.round(node.offsetHeight);
    if (w < 4 || h < 4) return;
    const radius = opts.radius ?? 14, bezel = opts.bezel ?? Math.min(22, Math.min(w, h) / 4);
    const key = `${w}x${h}:${radius}:${bezel}`;
    if (key !== last) {
      last = key;
      image.setAttribute('href', displacementMap(w, h, radius, bezel));
      image.setAttribute('width', String(w)); image.setAttribute('height', String(h));
      filter.setAttribute('width', String(w)); filter.setAttribute('height', String(h));
    }
    blur.setAttribute('stdDeviation', String(opts.blur ?? 5));
    shift.setAttribute('scale', String(opts.strength ?? 24));
    node.style.backdropFilter = `url(#${id}) saturate(1.3)`;
    node.classList.add('liquid-on');
  };
  const observer = new ResizeObserver(draw);
  observer.observe(node);
  draw();
  return {
    update(next: LiquidOptions) { opts = next; draw(); },
    destroy() { observer.disconnect(); filter.remove(); node.style.backdropFilter = ''; node.classList.remove('liquid-on'); },
  };
}
