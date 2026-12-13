import type { ItemId, ProjectView } from './api';

export function aspectLabel(width: number, height: number) {
  if (!Number.isSafeInteger(width) || !Number.isSafeInteger(height) || width <= 0 || height <= 0) return '—';
  let a = width, b = height;
  while (b) [a,b] = [b, a % b];
  return (width / a) + ':' + (height / a);
}

export const frameRatios = [
  ['16:9', 16/9], ['4:3', 4/3], ['1:1', 1], ['4:5', 4/5],
  ['9:16', 9/16], ['2.39:1', 2.39],
] as const;
export type FrameStyle = {
  crop: 'fit' | 'fill' | typeof frameRatios[number][0];
  background: 'black' | 'blur';
  blur: number;
};

export const defaultFrame: FrameStyle = { crop: 'fit', background: 'black', blur: 45 };

export function posterSource(project: Pick<ProjectView, 'clip_sources' | 'media'>, selected: ItemId | null) {
  const sources = project.clip_sources;
  return (selected?.kind === 'clip' && sources?.[selected.index]?.path)
    || sources?.[0]?.path || project.media.find(item => item.kind === 'video')?.path || '';
}

// Foreground percentages are relative to the output rectangle. The cropped
// picture is always centered. Background pixels only show outside this box.
export function frameBox(canvas: number, source: number, crop: FrameStyle['crop']) {
  const ratio = crop === 'fill' ? canvas : frameRatios.find(([key])=>key===crop)?.[1] ?? source;
  if (!(canvas > 0 && ratio > 0)) return { width: 100, height: 100, gaps: false };
  const width = Math.min(1,ratio / canvas), height = Math.min(1,canvas / ratio);
  return {width: width * 100, height: height * 100, gaps: Math.min(width,height) < .999};
}
