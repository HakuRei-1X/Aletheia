import type { NativeNeon } from './api';

/** Area reduction followed by nearest reconstruction, then RGB displacement.
 * Work in project pixels even when the monitor is scaled down. */
const vertex = `#version 300 es
void main() {
  vec2 p = vec2(gl_VertexID == 1 ? 3. : -1., gl_VertexID == 2 ? 3. : -1.);
  gl_Position = vec4(p, 0., 1.);
}`;

const fragment = `#version 300 es
precision highp float;
precision highp int;
uniform uint frameSeed;
uniform float levels;
uniform vec2 noiseGain;
uniform sampler2D frame;
uniform vec2 raster, grid, fit;
uniform float displacement;
uniform int stage;
out vec4 result;

// FFmpeg allf=t+u adds independent integer noise to the three YUV planes.
// Each 2x2 group shares chroma on the export graph's 4:2:0 surface.
float noiseAt(uvec2 p, uint plane) {
  uint n = (p.x * 1664525u) ^ (p.y * 1013904223u) ^ frameSeed ^ plane;
  n ^= n >> 16u;
  n *= 0x7feb352du;
  n ^= n >> 15u;
  n *= 0x846ca68bu;
  n ^= n >> 16u;
  return floor(float(n >> 8u) * (levels / 16777216.)) - floor(levels * .5);
}

vec2 chroma(vec2 cell) {
  uvec2 uv = uvec2(clamp(cell, vec2(0.), raster*.5 - 1.));
  return vec2(noiseAt(uv, 2u), noiseAt(uv, 3u));
}

vec3 grain(vec2 p) {
  uvec2 xy = uvec2(p);
  float y = noiseAt(xy, 1u) * noiseGain.x / 219.;
  // Reconstruct the chroma plane at luma sample centers. Nearest-neighbor
  // chroma exaggerates blue speckles compared with the settled preview.
  vec2 q = p * .5 - .5, base = floor(q), w = fract(q);
  vec2 uv = mix(mix(chroma(base), chroma(base+vec2(1,0)), w.x),
                mix(chroma(base+vec2(0,1)), chroma(base+vec2(1,1)), w.x), w.y) * noiseGain.y / 224.;
  float u = uv.x, v = uv.y;
  return vec3(y) + vec3(1.402*v, -.344136*u - .714136*v, 1.772*u);
}

vec3 source(vec2 p) {
  vec2 uv = (p / raster - .5) / fit + .5;
  if (any(lessThan(uv, vec2(0.))) || any(greaterThan(uv, vec2(1.)))) return vec3(0.);
  return texture(frame, uv).rgb;
}

vec3 sampleAt(vec2 p) {
  p.x = clamp(p.x, .5, raster.x - .5);
  return stage == 2 ? texture(frame, p / raster).rgb : source(p);
}

void main() {
  vec2 p = gl_FragCoord.xy;
  if (stage >= 2) {
    vec2 dx = vec2(displacement, 0.);
    vec3 c = sampleAt(p);
    if (displacement > 0.) c = vec3(sampleAt(p+dx).r, c.g, sampleAt(p-dx).b);
    if (levels > 1.) c += grain(p);
    result = vec4(c, 1.);
    return;
  }
  bool horizontal = stage == 0;
  float span = horizontal ? raster.x/grid.x : raster.y/grid.y;
  float lo = floor(horizontal ? p.x : p.y) * span;
  float hi = lo + span;
  vec3 sum = vec3(0.);
  for (float i = floor(lo); i < hi; i++) {
    float weight = min(hi, i+1.) - max(lo, i);
    vec3 c = horizontal ? source(vec2(i+.5, p.y))
                        : texelFetch(frame, ivec2(p.x, min(i, raster.y-1.)), 0).rgb;
    sum += weight * c;
  }
  result = vec4(sum / span, 1.);
}`;



// Gaussian prefilter, Sobel, non-max suppression and the double threshold used
// by edgedetect. The final two passes pack the three glow radii into RGB.
const neonFragment = `#version 300 es
precision highp float;
precision highp int;
uniform sampler2D frame, base;
uniform ivec2 raster;
uniform int stage;
uniform vec2 threshold;
uniform int radius;
uniform vec3 center, tint;
uniform vec3 weights[64], offsets[64];
uniform float keep, pulse;
uniform vec2 gain;
out vec4 result;

const vec3 luma = vec3(.299, .587, .114);
const int smoothWeights[9] = int[9](15, 12, 5, 12, 9, 4, 5, 4, 2);

bool margin(ivec2 p, int width) {
  return any(lessThan(p, ivec2(width))) || any(greaterThanEqual(p, raster - width));
}

int byteValue(float v) { return int(round(v * 255.)); }
float gray(ivec2 p) { return round(255. * dot(luma, texelFetch(frame, p, 0).rgb)); }
int magnitude(ivec2 p) {
  vec2 rg = texelFetch(frame, p, 0).rg;
  return byteValue(rg.x) + 256 * byteValue(rg.y);
}

float smoothed(ivec2 p) {
  if (margin(p, 2)) return gray(p) / 255.;
  float total = 0.;
  for (int y = -2; y <= 2; ++y) {
    for (int x = -2; x <= 2; ++x) {
      total += gray(p + ivec2(x,y)) * float(smoothWeights[abs(y) * 3 + abs(x)]);
    }
  }
  return floor(total / 159.) / 255.;
}

vec3 gradient(ivec2 p) {
  if (margin(p, 1)) return vec3(0.);
  float dx = 0., dy = 0.;
  for (int k = -1; k <= 1; ++k) {
    float gain = k == 0 ? 2. : 1.;
    dx += gain * (texelFetch(frame, p + ivec2(1,k), 0).r - texelFetch(frame, p + ivec2(-1,k), 0).r);
    dy += gain * (texelFetch(frame, p + ivec2(k,1), 0).r - texelFetch(frame, p + ivec2(k,-1), 0).r);
  }
  float ax = abs(dx), ay = abs(dy);
  int angle = ay < .41421356 * ax ? 0 : ay >= 2.41421356 * ax ? 1 : dx * dy >= 0. ? 2 : 3;
  int mag = int(round(255. * (ax + ay)));
  return vec3(mag % 256, mag / 256, angle) / 255.;
}

float localMaximum(ivec2 p) {
  if (margin(p, 1)) return 0.;
  int angle = byteValue(texelFetch(frame, p, 0).b);
  ivec2 axis = angle == 0 ? ivec2(1,0) : angle == 1 ? ivec2(0,1) : ivec2(1,angle == 2 ? 1 : -1);
  int mag = magnitude(p);
  return mag > max(magnitude(p + axis), magnitude(p - axis)) ? float(min(255, mag)) / 255. : 0.;
}

float accepted(ivec2 p) {
  float v = texelFetch(frame, p, 0).r;
  if (v > threshold.y) return v;
  if (v <= threshold.x || margin(p, 1)) return 0.;
  for (int y = -1; y <= 1; ++y)
    for (int x = -1; x <= 1; ++x)
      if (texelFetch(frame, p + ivec2(x,y), 0).r > threshold.y) return v;
  return 0.;
}

vec3 glowBlur(vec2 p, bool horizontal) {
  vec2 uv = p / vec2(raster);
  vec2 axis = horizontal ? vec2(1. / float(raster.x), 0.) : vec2(0., 1. / float(raster.y));
  vec3 src = texture(frame, uv).rgb;
  vec3 sum = center * (horizontal ? src.rrr : src);
  for (int i = 0; i < radius; ++i) {
    vec3 offset = offsets[i];
    vec3 weight = weights[i];
    vec2 d = axis * offset.r;
    sum.r += weight.r * (texture(frame, uv - d).r + texture(frame, uv + d).r);
    if (weight.g > 0.) {
      d = axis * offset.g;
      vec3 samples = texture(frame, uv - d).rgb + texture(frame, uv + d).rgb;
      sum.g += weight.g * (horizontal ? samples.r : samples.g);
    }
    if (weight.b > 0.) {
      d = axis * offset.b;
      vec3 samples = texture(frame, uv - d).rgb + texture(frame, uv + d).rgb;
      sum.b += weight.b * (horizontal ? samples.r : samples.b);
    }
  }
  return sum;
}

vec3 merged(ivec2 p) {
  vec3 layers = texelFetch(frame, p, 0).rgb;
  vec3 core = round(layers.b * tint * 255.) / 255.;
  vec3 ink = gain.x * layers.r * tint + gain.y * layers.g * tint;
  ink += min(vec3(1.), 1.7 * core + (40. / 255.) * vec3(greaterThan(core, vec3(30. / 255.))));
  vec3 dark = keep * texelFetch(base, p, 0).rgb;
  return 1. - (1. - dark) * (1. - min(vec3(1.), ink * pulse));
}

void main() {
  ivec2 p = ivec2(gl_FragCoord.xy);
  vec3 rgb;
  if (stage == 0) rgb = vec3(smoothed(p));
  else if (stage == 1) rgb = gradient(p);
  else if (stage == 2) rgb = vec3(localMaximum(p));
  else if (stage == 3) rgb = vec3(accepted(p));
  else if (stage < 6) rgb = glowBlur(gl_FragCoord.xy, stage == 4);
  else rgb = merged(p);
  result = vec4(rgb, 1.);
}`;

// FFmpeg uses one forward/backward pass for gblur's default steps=1.
// Its interior impulse response is geometric. Group adjacent taps so
// texture interpolation evaluates both weights with one sample.
export function neonKernel(sigma: number) {
  const square = sigma * sigma;
  const ratio = square / (1 + square + Math.sqrt(1 + 2 * square));
  let weight = 1;
  let total = 1;
  const pairs: [number, number][] = [];
  for (let i = 1; i <= 128 && weight * ratio > .001; i += 2) {
    weight *= ratio;
    const pair = weight * (1 + ratio);
    pairs.push([i + ratio / (1 + ratio), pair]);
    total += 2 * pair;
    weight *= ratio;
  }
  return { center: 1 / total, pairs: pairs.map(([offset, weight]) => [offset, weight / total] as const) };
}

export function neonAtTime(settings: NativeNeon, at: number) {
  const { rainbow, color, pulse } = settings;
  const [r, g, b] = color;
  const angle = at * Math.PI / 2;
  const y = .299 * r + .587 * g + .114 * b;
  const u = (b - y) / 1.772, v = (r - y) / 1.402;
  const shiftedU = Math.cos(angle) * u - Math.sin(angle) * v;
  const shiftedV = Math.sin(angle) * u + Math.cos(angle) * v;
  const rotated = [y + 1.402 * shiftedV, y - .344136 * shiftedU - .714136 * shiftedV, y + 1.772 * shiftedU];
  let multiplier = 1;
  if (pulse) {
    const [period, phase, depth] = pulse;
    const elapsed = ((at - phase) % period + period) % period;
    multiplier += depth * Math.exp(-elapsed * 7);
  }
  return { tint: rainbow ? rotated.map(v => Math.min(1, Math.max(0, v))) : color, multiplier };
}

function compileProgram(gl: WebGL2RenderingContext, code: string) {
  const program = gl.createProgram()!;
  for (const [kind, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, code]] as const) {
    const shader = gl.createShader(kind)!;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
    gl.deleteShader(shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    const log = gl.getProgramInfoLog(program);
    gl.deleteProgram(program);
    throw Error(log || 'Spatial shader failed');
  }
  return program;
}

export function spatialRenderer(canvas: HTMLCanvasElement, w: number, h: number, size: number, shift: number, levels: number, neon?: NativeNeon | null) {
  canvas.width = w;
  canvas.height = h;
  const gl = canvas.getContext('webgl2', { alpha: false, antialias: false, depth: false });
  if (!gl || !w || !h || gl.drawingBufferWidth !== w || gl.drawingBufferHeight !== h) throw Error('Unsupported raster');
  const program = compileProgram(gl, fragment);
  gl.useProgram(program);
  const texture = (width = 0, height = 0, linear = !width) => {
    const t = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, t);
    for (const axis of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, axis, gl.CLAMP_TO_EDGE);
    for (const filter of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, filter, linear ? gl.LINEAR : gl.NEAREST);
    if (width) gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, width, height);
    return t;
  };
  const reduce = size >= 2;
  const cells = (n: number) => reduce ? Math.max(2, Math.floor(n / size / 2) * 2) : n;
  const x = cells(w), y = cells(h);
  const input = texture();
  const row = reduce ? texture(x, h) : null;
  const grid = reduce ? texture(x, y) : null;
  const fbo = gl.createFramebuffer();
  const uniform = (key: string) => gl.getUniformLocation(program, key);
  const stage = uniform('stage'), fit = uniform('fit');
  gl.uniform2f(uniform('raster'), w, h);
  gl.uniform2f(uniform('grid'), x, y);
  const seed = uniform('frameSeed'), gain = uniform('noiseGain');
  const noise = uniform('levels'), displacement = uniform('displacement');
  gl.uniform1f(noise, levels);
  gl.uniform1f(displacement, shift);
  gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
  const pass = (index: number, src: WebGLTexture, dest: WebGLTexture | null, width: number, height: number, stageUniform = stage) => {
    gl.bindFramebuffer(gl.FRAMEBUFFER, dest ? fbo : null);
    if (dest) gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, dest, 0);
    gl.bindTexture(gl.TEXTURE_2D, src);
    gl.uniform1i(stageUniform, index);
    gl.viewport(0, 0, width, height);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };

  const edge = neon ? compileProgram(gl, neonFragment) : null;
  const neonBase = edge ? texture(w, h) : null;
  const workA = edge ? texture(w, h, true) : null;
  const workB = edge ? texture(w, h, true) : null;
  const afterNeon = edge && (levels > 1 || shift > 0) ? texture(w, h) : null;
  const edgeUniform = (name: string) => edge && gl.getUniformLocation(edge, name);
  const edgeStage = edgeUniform('stage'), tint = edgeUniform('tint'), pulse = edgeUniform('pulse');
  if (edge && neon) {
    gl.useProgram(edge);
    gl.uniform2i(edgeUniform('raster'), w, h);
    gl.uniform1i(edgeUniform('base'), 1);
    gl.uniform1f(edgeUniform('keep'), neon.keep);
    gl.uniform2f(edgeUniform('gain'), ...neon.gain);
    const threshold = (v: number) => Math.round(255 * v) / 255;
    gl.uniform2f(edgeUniform('threshold'), threshold(neon.low), threshold(neon.high));
    const kernels = neon.sigma.map(neonKernel);
    gl.uniform3fv(edgeUniform('center'), kernels.map(kernel => kernel.center));
    const radius = Math.max(...kernels.map(kernel => kernel.pairs.length));
    gl.uniform1i(edgeUniform('radius'), radius);
    gl.uniform3fv(edgeUniform('offsets[0]'), Array.from({ length: radius }, (_, i) => kernels.map(k => k.pairs[i]?.[0] ?? 0)).flat());
    gl.uniform3fv(edgeUniform('weights[0]'), Array.from({ length: radius }, (_, i) => kernels.map(k => k.pairs[i]?.[1] ?? 0)).flat());
    gl.useProgram(program);
  }
  // Exact averages independent samples when scaling to the monitor. The
  // WebView interpolates only adjacent pixels even at large reductions.
  // Apply the inverse square root of the source area per monitor pixel.
  let resize = levels > 1;
  const updateNoise = () => {
    const bounds = canvas.getBoundingClientRect();
    if (!bounds.width || !bounds.height) return;
    const scale = window.devicePixelRatio * Math.sqrt(bounds.width * bounds.height / (w * h));
    const reduction = Math.min(1, scale);
    // Compensate for the viewer's subpixel interpolation near 1:1. Chroma
    // was already reconstructed above and needs less gain at native size.
    const luma = reduction * (1 + .3 * reduction);
    const chroma = reduction * (1 + .25 * Math.min(1, Math.abs(1 - scale)));
    gl.uniform2f(gain, luma, chroma);
    resize = false;
  };
  const observer = levels > 1 ? new ResizeObserver(() => { resize = true; }) : null;
  observer?.observe(canvas);

  return {
    draw(video: HTMLVideoElement, mediaTime: number, timelineTime = mediaTime) {
      if (resize) updateNoise();
      gl.uniform1ui(seed, Math.round(mediaTime * 1000));
      const ratio = video.videoWidth * h / (video.videoHeight * w);
      gl.uniform2f(fit, Math.min(1, ratio), Math.min(1, 1 / ratio));
      gl.bindTexture(gl.TEXTURE_2D, input);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, video);
      if (row && grid) {
        pass(0, input, row, x, h);
        pass(1, row, grid, x, y);
      }
      if (neon && edge && neonBase && workA && workB) {
        gl.uniform1f(noise, 0);
        gl.uniform1f(displacement, 0);
        pass(reduce ? 2 : 3, grid ?? input, neonBase, w, h);
        gl.useProgram(edge);
        gl.activeTexture(gl.TEXTURE1);
        gl.bindTexture(gl.TEXTURE_2D, neonBase);
        gl.activeTexture(gl.TEXTURE0);
        const settings = neonAtTime(neon, timelineTime);
        gl.uniform3fv(tint, settings.tint);
        gl.uniform1f(pulse, settings.multiplier);
        pass(0, neonBase, workA, w, h, edgeStage);
        pass(1, workA, workB, w, h, edgeStage);
        pass(2, workB, workA, w, h, edgeStage);
        pass(3, workA, workB, w, h, edgeStage);
        pass(4, workB, workA, w, h, edgeStage);
        pass(5, workA, workB, w, h, edgeStage);
        pass(6, workB, afterNeon, w, h, edgeStage);
        gl.useProgram(program);
        if (afterNeon) {
          gl.uniform1f(noise, levels);
          gl.uniform1f(displacement, shift);
          pass(2, afterNeon, null, w, h);
        }
      } else pass(reduce ? 2 : 3, grid ?? input, null, w, h);
      if (gl.getError() !== gl.NO_ERROR || gl.isContextLost()) throw Error('Spatial pass failed');
    },
    dispose() {
      observer?.disconnect();
      for (const t of [input, row, grid, neonBase, workA, workB, afterNeon]) gl.deleteTexture(t);
      gl.deleteFramebuffer(fbo);
      gl.useProgram(null);
      gl.deleteProgram(program);
      gl.deleteProgram(edge);
    }
  };
}
