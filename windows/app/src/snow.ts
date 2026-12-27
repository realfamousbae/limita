// The winter look: snow falling behind the dashboard's numbers, and snow lying outside on
// its top edge and on the pill. `HolidayDecor.swift` has the same formulas and
// numbers; change them together.
//
// A flake's place depends only on its index and the time, so the dashboard can be rebuilt
// on every update without disturbing the snowfall.

const FPS = 30;
/** The site's three depths, dimmer here: the numbers are drawn over them. */
const LAYERS = [
  { upTo: 0.53, radius: 1.15, speed: 14, opacity: 0.18, drift: 5 },
  { upTo: 0.85, radius: 1.9, speed: 24, opacity: 0.26, drift: 8 },
  { upTo: 1, radius: 2.9, speed: 36, opacity: 0.34, drift: 12 },
];
/** Room above the dashboard for the snow lying on it, kept all season so that switching
 *  the snow does not move the dashboard. */
export const SNOW_ROOM = 5;
/** Lying snow: bright, a touch cooler and dimmer than the white text. */
const LYING = "rgba(230, 240, 250, 0.88)";

const wrap = (value: number, length: number) => value - length * Math.floor(value / length);

/** A fixed number in 0..<1 for a flake's property. */
function noise(index: number, property: number): number {
  const value = Math.sin(index * 12.9898 + property * 78.233) * 43758.5453;
  return value - Math.floor(value);
}

function flakes(width: number, height: number, time: number) {
  const count = Math.max(24, Math.min(70, Math.round((width * height) / 8000)));
  return Array.from({ length: count }, (_, index) => {
    const depth = (index + 0.5) / count;
    const layer = LAYERS.find(({ upTo }) => depth <= upTo) ?? LAYERS[2];
    const variation = 0.72 + 0.56 * noise(index, 1);
    const radius = layer.radius * variation;
    const sway = layer.drift * Math.sin(0.9 * time + 2 * Math.PI * noise(index, 2));
    return {
      x: wrap(noise(index, 3) * width + 0.4 * layer.drift * time + sway, width + 2 * radius) - radius,
      y: wrap(noise(index, 4) * height + layer.speed * variation * time, height + 2 * radius) - radius,
      radius,
      opacity: layer.opacity * (0.78 + 0.22 * noise(index, 5)),
    };
  });
}

/** How deep the snow lies `x` from the left end of an edge: uneven, thinning out to
 *  nothing at both ends. At most 4.4. */
function lyingDepth(x: number, width: number): number {
  const edge = Math.max(0, Math.min(1, Math.min(x, width - x) / 28));
  return edge * edge * (3 - 2 * edge) * (2.6 + 1.1 * Math.sin(x / 19 + 0.6) + 0.7 * Math.sin(x / 7.7 + 2.1));
}

function makeCanvas(): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  canvas.className = "snow";
  canvas.setAttribute("aria-hidden", "true");
  return canvas;
}

/** Fits the canvas to its box in device pixels; drawing stays in CSS pixels. */
function fit(canvas: HTMLCanvasElement, width: number, height: number): CanvasRenderingContext2D | null {
  const ratio = window.devicePixelRatio || 1;
  const pixels = [Math.max(1, Math.round(width * ratio)), Math.max(1, Math.round(height * ratio))];
  if (canvas.width !== pixels[0] || canvas.height !== pixels[1]) [canvas.width, canvas.height] = pixels;
  const context = canvas.getContext("2d");
  context?.setTransform(ratio, 0, 0, ratio, 0, 0);
  return context;
}

let sprite: HTMLCanvasElement | null = null;

/** One soft round flake, scaled when drawn. */
function flakeSprite(): HTMLCanvasElement {
  if (sprite) return sprite;
  sprite = document.createElement("canvas");
  sprite.width = sprite.height = 32;
  const context = sprite.getContext("2d");
  if (context) {
    const gradient = context.createRadialGradient(16, 16, 0, 16, 16, 16);
    gradient.addColorStop(0, "#fff");
    gradient.addColorStop(0.35, "#fff");
    gradient.addColorStop(1, "rgba(255, 255, 255, 0)");
    context.fillStyle = gradient;
    context.fillRect(0, 0, 32, 32);
  }
  return sprite;
}

const canvas = makeCanvas();
const ledge = makeCanvas();
ledge.className = "snow-ledge";
let host: HTMLElement | null = null;
/** Read once per rebuild rather than per frame. */
let area = { width: 0, height: 0 };
let frame: number | null = null;
let drawnAt = 0;
let still = false;

function measure() {
  if (!host) return;
  area = { width: host.clientWidth, height: host.clientHeight };
  draw();
  drawLedge();
}

/** Snow along the top edge, between the round corners. */
function drawLedge() {
  const length = ledge.clientWidth;
  const context = length > 0 && fit(ledge, length, SNOW_ROOM);
  if (!context) return;
  context.clearRect(0, 0, length, SNOW_ROOM);
  context.fillStyle = LYING;
  context.beginPath();
  context.moveTo(0, SNOW_ROOM);
  for (let x = 0; x <= length; x++) context.lineTo(x, SNOW_ROOM - lyingDepth(x, length));
  context.lineTo(length, SNOW_ROOM);
  context.fill();
}

function draw() {
  const { width, height } = area;
  if (width <= 0 || height <= 0) return;
  const context = fit(canvas, width, height);
  if (!context) return;
  context.clearRect(0, 0, width, height);
  // Any fixed moment will do for the still picture.
  for (const flake of flakes(width, height, still ? 0 : Date.now() / 1000)) {
    const radius = flake.radius * 1.3;
    context.globalAlpha = flake.opacity;
    context.drawImage(flakeSprite(), flake.x - radius, flake.y - radius, 2 * radius, 2 * radius);
  }
  context.globalAlpha = 1;
}

function tick(now: number) {
  frame = requestAnimationFrame(tick);
  // A little early is on time, or a 60 Hz screen would skip to 20 frames a second.
  if (now - drawnAt < 1000 / FPS - 4) return;
  drawnAt = now;
  draw();
}

const resized = new ResizeObserver(measure);

/** Puts the snow behind and on top of a freshly built dashboard; `calm` stops the flakes in the air. */
export function snowOn(dashboard: HTMLElement, calm: boolean) {
  resized.disconnect();
  host = dashboard;
  still = calm;
  dashboard.prepend(canvas);
  dashboard.before(ledge);
  measure();
  resized.observe(dashboard);
  if (calm) stop();
  else frame ??= requestAnimationFrame(tick);
}

function stop() {
  if (frame !== null) cancelAnimationFrame(frame);
  frame = null;
}

/** Nothing is drawn or scheduled until the next `snowOn`. */
export function snowOff() {
  stop();
  resized.disconnect();
  host = null;
  canvas.remove();
  ledge.remove();
}

/** Snow on top of the pill, following its round ends from the inside: the pill keeps its
 *  size and outline. */
export function capPill(pill: HTMLElement) {
  const width = pill.clientWidth;
  const height = pill.clientHeight;
  const cap = makeCanvas();
  const context = fit(cap, width, height);
  if (!context) return;
  const radius = height / 2;
  const top = (x: number) => {
    const fromCenter = Math.max(0, radius - Math.min(x, width - x));
    return radius - Math.sqrt(Math.max(0, radius * radius - fromCenter * fromCenter));
  };
  context.fillStyle = LYING;
  context.beginPath();
  context.moveTo(0, top(0));
  for (let x = 0; x <= width; x++) context.lineTo(x, top(x));
  for (let x = width; x >= 0; x--) context.lineTo(x, top(x) + 0.9 * lyingDepth(x, width));
  context.fill();
  pill.prepend(cap);
}
