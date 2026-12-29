// Compact previews of Look::shade (src/studio/draw.rs) and Art::color (src/art.rs).
// Reuse one pixel buffer; thumbnails render once and only the player animates.
const {sin, cos, min, max, floor, sqrt} = Math;
const pulse = v => .5 + .5 * sin(v);
const clamp = v => min(1, max(0, v));
const wheel = h => 255 * clamp(Math.abs((h % 6) - 3) - 1);

export function renderer(canvas) {
  const {width, height} = canvas;
  const ctx = canvas.getContext('2d', {alpha: false});
  const frame = ctx.createImageData(width, height);
  const pixels = frame.data;
  pixels.fill(255); // Alpha stays opaque while the RGB channels change.
  let i;

  function mix(a, b, weight, intensity = 1, background = 0x02040d) {
    const w = clamp(weight), k = clamp(intensity);
    for (let shift = 16; shift >= 0; shift -= 8) {
      const low = (a >> shift) & 255, high = (b >> shift) & 255;
      pixels[i++] = ((background >> shift) & 255) * (1 - k) + (low + w * (high - low)) * k;
    }
    i++;
  }

  function shade(scene, x, y, t) {
    switch (scene) {
      case 1: {
        const band = .45 + .17 * sin(x * 5 + t * .72) + .06 * cos(x * 11 - t * .8);
        const k = max(0, 1 - Math.abs(band - y) * 1.75);
        const rays = .84 + .09 * sin(19 * x + t + y * 3) + .07 * cos(54 * x - y * 4 - t);
        return mix(0x17f4b7, 0x7b27fa, pulse(4.3 * x + t * .55 + y * 1.8), rays * k * k + .085);
      }
      case 2:
      case 6: {
        const h = 6 * (scene === 2 ? x + t * .105 : .68 + .24 * sin(t * .85 + x * 2.3 + y));
        const k = scene === 2 ? 1 : .85 + .15 * cos(4 * x + t);
        pixels[i++] = wheel(h) * k;
        pixels[i++] = wheel(h + 4) * k;
        pixels[i++] = wheel(h + 2) * k;
        i++;
        return;
      }
      case 8: {
        const a = .15 + .78 * y + .17 * cos(8 * x + t + 2 * y) + .12 * sin(18 * x - 4 * y + t * 1.8);
        return a < .7 ? mix(0x120118, 0xf62e0a, a / .7) : mix(0xf62e0a, 0xffdb5e, (a - .7) * 2.5);
      }
      case 9:
        return mix(0x040c5b, 0x10ebe2, .47 + .23 * sin(x * 4.8 + t)
          + .16 * cos(y * 6 + t * .6) + .14 * sin(x * 7 - y * 5 + t));
      case 11: {
        const u = x * 19, v = y * 12;
        const seed = sin(floor(u) * 117.3 + floor(v) * 41.9) * 4831.1;
        const dx = u % 1 - .5 - .27 * cos(seed), dy = v % 1 - .5 - .31 * sin(seed);
        const halo = max(0, 1 - 7 * (dx * dx + dy * dy));
        return mix(0x34d6f0, 0xb946ff, pulse(seed), pulse(seed * 3.1 + t * 1.5) ** 4 * halo ** 2, 0x070a24);
      }
      case 17: {
        const u = (x - .5) * 1.6, v = y - .5;
        const p = (sin(9 * u + t) + sin(9 * v - 1.13 * t) + cos(12 * sqrt(u * u + v * v) - .83 * t)) / 3;
        return mix(0xff529f, 0x894dff, .5 + p * .5, .34 + .66 * pulse(5 * p + t));
      }
      case 18: {
        const a = orbit(x, y, t, .43), b = orbit(x, y, -1.3 * t, .64);
        return mix(0xffc36b, 0x4786ff, b / (a + b + .01), .08 + a + b);
      }
      default: return mix(0, 0, 0);
    }
  }

  return (scene, time) => {
    i = 0;
    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) shade(scene, x / (width - 1), y / (height - 1), time);
    }
    ctx.putImageData(frame, 0, 0);
  };
}

function orbit(x, y, angle, radius) {
  const dx = (x - .5) * 1.6 - cos(angle) * radius, dy = y - .5 - sin(angle) * radius * .6;
  return max(0, 1 - sqrt(dx * dx + dy * dy) * 3.9) ** 2;
}
