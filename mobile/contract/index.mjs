// @ts-check
/** @typedef {{scene: number | null, brightness: number, paused: boolean}} Status
 * @typedef {{name: string, scene: number, brightness: number}} Preset
 * @typedef {{scene: number, brightness?: number, paused?: never} |
 *           {brightness: number, scene?: never, paused?: never} |
 *           {paused: boolean, scene?: never, brightness?: never}} Change
 * @typedef {Readonly<{version: 1, connection: 'demo', status: Readonly<Status>,
 *   effects: readonly Readonly<{index: number, name: string}>[], presets: readonly Readonly<Preset>[],
 *   capabilities: Readonly<Record<'lighting' | 'presets', 'preview'> &
 *     Record<'pairing' | 'layouts' | 'monitoring' | 'macros' | 'lcd' | 'cooling', 'blocked'>>}>} Demo
 */

// Public indices from studio::SCENES, not positions in this sample.
const effects = [
  {index: 1, name: 'Northern lights'}, {index: 2, name: 'Rainbow'},
  {index: 6, name: 'Neon'}, {index: 8, name: 'Embers'},
  {index: 9, name: 'Tide'}, {index: 11, name: 'Constellation'},
  {index: 17, name: 'Plasma'}, {index: 18, name: 'Orbit'},
];
const presets = [
  {name: 'Focus', scene: 9, brightness: 45},
  {name: 'Arcade', scene: 6, brightness: 85},
  {name: 'Dusk', scene: 8, brightness: 25},
];
effects.forEach(Object.freeze);
presets.forEach(Object.freeze);

/** @type {Demo} */
export const demo = Object.freeze({
  version: 1, connection: 'demo',
  status: Object.freeze({scene: 1, brightness: 65, paused: false}),
  effects: Object.freeze(effects), presets: Object.freeze(presets),
  capabilities: Object.freeze({
    lighting: 'preview', presets: 'preview', pairing: 'blocked', layouts: 'blocked',
    monitoring: 'blocked', macros: 'blocked', lcd: 'blocked', cooling: 'blocked',
  }),
});

/** Pure preview only. No transport, persistence or device access.
 * @param {Demo} state @param {Change} change @returns {Demo} */
export function preview(state, change) {
  if (state.version !== 1 || state.connection !== 'demo' || !change ||
      Object.getPrototypeOf(change) !== Object.prototype) return state;
  const keys = Reflect.ownKeys(change);
  if (!keys.length) return state;
  const next = {...state.status};
  for (const key of keys) {
    const value = Object.getOwnPropertyDescriptor(change, key)?.value;
    if (key === 'scene' && effects.some(effect => effect.index === value)) next.scene = value;
    else if (key === 'brightness' && Number.isInteger(value) && value >= 0 && value <= 100)
      next.brightness = value;
    else if (key === 'paused' && keys.length === 1 && typeof value === 'boolean') next.paused = value;
    else return state;
  }
  return Object.freeze({...state, status: Object.freeze(next)});
}
