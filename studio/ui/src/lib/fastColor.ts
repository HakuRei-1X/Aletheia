import type { NativeColorGrade, NativeGrade } from './api';

export const fastColorId = 'studio-fast-color';

export function hasFastColor(color: NativeColorGrade | undefined): boolean {
  return !!(color?.gains || color?.gamma || color?.posterize || color?.duotone);
}

const matrix = (rows: number[][]) => [...rows, [0, 0, 0, 1, 0]].flat().join(' ');
const diagonal = (r: number, g: number, b: number) => matrix([[r,0,0,0,0],[0,g,0,0,0],[0,0,b,0,0]]);
const yScale = 219 / 255, cScale = 224 / 255, black = 16 / 255, center = 128 / 255;

// These matrices keep gamma and chroma controls in video-range Y'CbCr.
// WebView supplies RGB, so use the conventional HD/SD coefficients for the source.
export function videoMatrices(highDefinition: boolean) {
  const [r, b] = highDefinition ? [0.2126, 0.0722] : [0.299, 0.114];
  const g = 1 - r - b;
  const u = 2 * (1 - b), v = 2 * (1 - r);
  const forward = matrix([
    [yScale*r, yScale*g, yScale*b, 0, black],
    [-cScale*r/u, -cScale*g/u, cScale/2, 0, center],
    [cScale/2, -cScale*g/v, -cScale*b/v, 0, center],
  ]);
  const expand = (cb: number, cr: number) => [1/yScale, cb/cScale, cr/cScale, 0, -black/yScale - (cb + cr)*center/cScale];
  const reverse = matrix([expand(0, v), expand(-b*u/g, -r*v/g), expand(u, 0)]);
  return { forward, reverse, luma: [r, g, b] };
}

export function posterizeTable(levels: number) {
  return Array.from({ length: 256 }, (_, value) => Math.floor(value * levels / 256) / (levels - 1));
}

export function fastColorProgram(grade: NativeGrade, highDefinition: boolean) {
  const color = grade.color!;
  const conversion = videoMatrices(highDefinition);
  const contrast = grade.contrast, saturation = Math.min(3, Math.max(0, grade.saturation));
  const eq = contrast !== 1 || saturation !== 1 ? matrix([
    [contrast, 0, 0, 0, 0.5 * (1 - contrast)],
    [0, saturation, 0, 0, center * (1 - saturation)],
    [0, 0, saturation, 0, center * (1 - saturation)],
  ]) : null;
  const rgb = [];
  if (grade.brightness !== 1) rgb.push(diagonal(grade.brightness, grade.brightness, grade.brightness));
  if (color.gains) rgb.push(diagonal(...color.gains));
  if (grade.sepia > 0.005) {
    const coefficients = [[0.393,0.769,0.189],[0.349,0.686,0.168],[0.272,0.534,0.131]];
    rgb.push(matrix(coefficients.map((row, y) => [...row.map((n, x) => n * grade.sepia + (x === y ? 1 - grade.sepia : 0)), 0, 0])));
  }
  if (grade.invert > 0.005) {
    rgb.push(matrix([[1-2*grade.invert,0,0,0,grade.invert],[0,1-2*grade.invert,0,0,grade.invert],[0,0,1-2*grade.invert,0,grade.invert]]));
  }

  const angle = Math.abs(grade.hue) > 0.5 ? grade.hue * Math.PI / 180 : 0;
  const vivid = grade.grayscale > 0.005 ? 1 - grade.grayscale : 1;
  const cos = vivid * Math.cos(angle), sin = vivid * Math.sin(angle);
  const chroma = angle || vivid !== 1 ? matrix([[1,0,0,0,0],[0,cos,-sin,0,center*(1-cos+sin)],[0,sin,cos,0,center*(1-cos-sin)]]) : null;
  const posterize = color.posterize ? posterizeTable(color.posterize).join(' ') : null;
  const endpoints = color.duotone;
  const duotone = endpoints ? matrix(endpoints[0].map((dark, channel) => {
    const gain = (endpoints[1][channel] - dark) / 255;
    return [...conversion.luma.map((weight) => weight * gain), 0, dark / 255];
  })) : null;
  return { ...conversion, eq, rgb, gamma: color.gamma ? 1 / color.gamma : null, chroma, posterize, duotone };
}
