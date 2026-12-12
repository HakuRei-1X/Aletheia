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

export function spatialRenderer(canvas: HTMLCanvasElement, w: number, h: number, size: number, shift: number, levels: number) {
  canvas.width = w;
  canvas.height = h;
  const gl = canvas.getContext('webgl2', { alpha: false, antialias: false, depth: false });
  if (!gl || !w || !h || gl.drawingBufferWidth !== w || gl.drawingBufferHeight !== h) throw Error('Unsupported raster');
  const program = gl.createProgram()!;
  for (const [kind, code] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]] as const) {
    const shader = gl.createShader(kind)!;
    gl.shaderSource(shader, code);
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
  gl.useProgram(program);
  const texture = (width = 0, height = 0) => {
    const t = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, t);
    for (const axis of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, axis, gl.CLAMP_TO_EDGE);
    for (const filter of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, filter, width ? gl.NEAREST : gl.LINEAR);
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
  gl.uniform1f(uniform('levels'), levels);
  gl.uniform1f(uniform('displacement'), shift);
  gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
  const pass = (index: number, src: WebGLTexture, dest: WebGLTexture | null, width: number, height: number) => {
    gl.bindFramebuffer(gl.FRAMEBUFFER, dest ? fbo : null);
    if (dest) gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, dest, 0);
    gl.bindTexture(gl.TEXTURE_2D, src);
    gl.uniform1i(stage, index);
    gl.viewport(0, 0, width, height);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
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
    draw(video: HTMLVideoElement, mediaTime: number) {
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
      pass(reduce ? 2 : 3, grid ?? input, null, w, h);
      if (gl.getError() !== gl.NO_ERROR || gl.isContextLost()) throw Error('Spatial pass failed');
    },
    dispose() {
      observer?.disconnect();
      for (const t of [input, row, grid]) gl.deleteTexture(t);
      gl.deleteFramebuffer(fbo);
      gl.useProgram(null);
      gl.deleteProgram(program);
    }
  };
}
