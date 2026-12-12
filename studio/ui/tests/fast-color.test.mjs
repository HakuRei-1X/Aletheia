import assert from 'node:assert/strict';
import test from 'node:test';
import { fastColorProgram, hasFastColor, posterizeTable, videoMatrices } from '../src/lib/fastColor.ts';

function apply(matrix, pixel) {
  const coefficients = matrix.split(' ').map(Number);
  const rgba = [...pixel, 1, 1];
  return [0, 5, 10].map((offset) => rgba.reduce((value, channel, index) => value + coefficients[offset + index] * channel, 0));
}

test('the color matrices round-trip SD and HD video colors and preserve nominal black and white', () => {
  for (const hd of [false, true]) {
    const { forward, reverse } = videoMatrices(hd);
    for (const pixel of [[0,0,0], [1,1,1], [0.6,0.2,0.7]]) {
      const restored = apply(reverse, apply(forward, pixel));
      assert.ok(restored.every((value, i) => Math.abs(value - pixel[i]) < 1e-10));
    }
    assert.equal(Math.round(apply(forward, [0,0,0])[0] * 255), 16);
    assert.equal(Math.round(apply(forward, [1,1,1])[0] * 255), 235);
  }
});

test('posterization uses FFmpeg’s 8-bit bin boundaries', () => {
  const bins = posterizeTable(4);
  assert.deepEqual([0, 63, 64, 127, 128, 191, 192, 255].map((value) => bins[value]),
    [0, 0, 1/3, 1/3, 2/3, 2/3, 1, 1]);
});

test('the Fast pipeline uses the saved gains, luma gamma and duotone endpoints', () => {
  const grade = { brightness: 1, contrast: 1, saturation: 1, sepia: 0, invert: 0, grayscale: 0, hue: 0,
    color: { gains: [1.2, 0.8, 1], gamma: 1.6, posterize: null, duotone: [[0, 0, 0], [255, 128, 64]] } };
  assert.equal(hasFastColor(grade.color), true);
  assert.equal(hasFastColor({ gains: null, gamma: null, posterize: null, duotone: null }), false);
  const program = fastColorProgram(grade, true);
  assert.equal(program.gamma, 1 / 1.6);
  assert.deepEqual(apply(program.rgb[0], [1,1,1]), grade.color.gains);
  assert.deepEqual(apply(program.duotone, [0,0,0]), [0,0,0]);
  assert.deepEqual(apply(program.duotone, [1,1,1]).map((value) => Math.round(value * 255)), [255,128,64]);
});
