import {test} from 'node:test';
import assert from 'node:assert/strict';
import {demo, preview} from './index.mjs';

test('sample presets, extremes and animation pause only change the copied preview', () => {
  for (const {scene, brightness} of demo.presets)
    assert.deepEqual(preview(demo, {scene, brightness}).status, {scene, brightness, paused: false});
  const paused = preview(preview(demo, {brightness: 0}), {paused: true});
  assert.deepEqual(preview(paused, {scene: 18}).status, {scene: 18, brightness: 0, paused: true});
  assert.equal(preview(paused, {paused: false}).status.paused, false);
  assert.equal(preview(demo, {brightness: 100}).status.brightness, 100);
  assert.deepEqual(demo.status, {scene: 1, brightness: 65, paused: false});
});

test('reject invalid changes atomically, including private/unknown scene IDs and foreign keys', () => {
  for (const change of [null, [], {}, {scene: 0}, {scene: 12}, {scene: '1'}, {scene: 1, brightness: 101},
    {paused: 1}, {paused: true, scene: 2}, {scene: 2, path: 'x'}, {scene: 2, url: 'x'}, {macro: 1},
    ...[-1, 0.1, Infinity, NaN, '0', null].map(brightness => ({brightness}))])
    assert.equal(preview(demo, change), demo);
  const other = {...demo, connection: 'unknown'};
  assert.equal(preview(other, {brightness: 0}), other);
});
