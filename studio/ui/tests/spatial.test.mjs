import test from 'node:test';
import assert from 'node:assert/strict';
import { spatialRenderer } from '../src/lib/spatial.ts';

// Verify the WebGL commands and sizing independently of a Windows GPU.
// The native WebView checks in PARITY.md cover shader compilation and pixels.
function surface(width, height) {
  const draws = [], deleted = [];
  const values = new Map();
  const gl = {
    drawingBufferWidth: width,
    drawingBufferHeight: height,
    createProgram: () => ({}),
    createShader: () => ({}),
    createTexture: () => ({}),
    createFramebuffer: () => ({}),
    getProgramParameter: () => true,
    getUniformLocation: (_, name) => name,
    uniform1f: (k, x) => values.set(k, x),
    uniform1ui: (k, x) => values.set(k, x),
    uniform1i: (k, x) => values.set(k, x),
    uniform2f: (k, x, y) => values.set(k, [x, y]),
    viewport: (_, __, w, h) => values.set('viewport', [w, h]),
    drawArrays: () => draws.push(Object.fromEntries(values)),
    getError: () => 0, NO_ERROR: 0, isContextLost: () => false,
    deleteTexture: (t) => { if (t) deleted.push(t); },
  };
  for (const name of [
    'shaderSource', 'compileShader', 'attachShader', 'deleteShader', 'linkProgram',
    'useProgram', 'bindTexture', 'texParameteri', 'texStorage2D', 'pixelStorei',
    'bindFramebuffer', 'framebufferTexture2D', 'texImage2D', 'deleteFramebuffer', 'deleteProgram'
  ]) gl[name] = () => {};
  const canvas = { getContext: () => gl, getBoundingClientRect: () => ({ width, height }) };
  return { canvas, gl, draws, deleted };
}

test('pixelate reduces to even dimensions before RGB displacement and frees textures', () => {
  const { canvas, draws, deleted } = surface(1280, 720);
  const renderer = spatialRenderer(canvas, 1280, 720, 29, 16, 0);
  renderer.draw({videoWidth: 640, videoHeight: 480}, 0);
  assert.deepEqual(draws.map(d => [d.stage, ...d.viewport]), [[0,44,720], [1,44,24], [2,1280,720]]);
  assert.deepEqual(draws[2].fit, [0.75, 1]);
  assert.equal(draws[2].displacement, 16);
  renderer.dispose();
  assert.equal(new Set(deleted).size, 3);
});

test('grain varies on decoded frames and adapts to monitor size without reallocating', (t) => {
  let resized, disconnected = false;
  const original = globalThis.window, observer = globalThis.ResizeObserver;
  t.after(() => { globalThis.window = original; globalThis.ResizeObserver = observer; });
  globalThis.window = { devicePixelRatio: 1 };
  globalThis.ResizeObserver = class {
    constructor(callback) { resized = callback; }
    observe() {}
    disconnect() { disconnected = true; }
  };
  const { canvas, draws, deleted } = surface(1920, 1080);
  const renderer = spatialRenderer(canvas, 1920, 1080, 0, 0, 36);
  const video = {videoWidth: 1920, videoHeight: 1080};
  renderer.draw(video, 1);
  canvas.getBoundingClientRect = () => ({width: 640, height: 360});
  resized();
  renderer.draw(video, 1.042);
  renderer.draw(video, 1.042);
  assert.deepEqual(draws.map(d => d.frameSeed), [1000,1042,1042]);
  assert.ok(draws.every(d => d.stage === 3 && d.levels === 36));
  assert.ok(draws[1].noiseGain.every((v, i) => v > 0 && v < draws[0].noiseGain[i] / 2));
  renderer.dispose();
  assert.equal(deleted.length, 1);
  assert.ok(disconnected);
});

test('unsupported WebGL and context loss signal the viewer to use Exact', () => {
  assert.throws(() => spatialRenderer({getContext: () => null}, 320, 180, 0, 8, 0), /Unsupported raster/);
  const {canvas, gl} = surface(320,180);
  const renderer = spatialRenderer(canvas, 320, 180, 0, 8, 0);
  gl.isContextLost = () => true;
  assert.throws(() => renderer.draw({videoWidth:320,videoHeight:180}, 1), /Spatial pass failed/);
  renderer.dispose();
});
