const mounted = new WeakMap();
const storageKey = 'snowify.enabled';
const layers = [
  { share: 0.53, radius: 1.15, speed: 20, opacity: 0.49, drift: 8 },
  { share: 0.32, radius: 2, speed: 37, opacity: 0.72, drift: 14 },
  { share: 0.15, radius: 3.2, speed: 56, opacity: 0.85, drift: 20 },
];

function makeSprite(document, color, edge) {
  const sprite = document.createElement('canvas');
  sprite.width = sprite.height = 48;
  const context = sprite.getContext('2d');
  const shadow = context.createRadialGradient(25, 28, 4, 25, 28, 20);
  shadow.addColorStop(0, edge);
  shadow.addColorStop(1, 'transparent');
  context.fillStyle = shadow;
  context.fillRect(0, 0, 48, 48);

  const flake = context.createRadialGradient(23, 22, 3, 23, 22, 17);
  flake.addColorStop(0, color);
  flake.addColorStop(0.4, color);
  flake.addColorStop(1, 'transparent');
  context.fillStyle = flake;
  context.fillRect(0, 0, 48, 48);
  return sprite;
}

function makeFlakes(width, height) {
  const count = Math.max(24, Math.min(150, Math.round(width * height / 8000)));
  return layers.flatMap(({ share, radius, speed, opacity, drift }) =>
    Array.from({ length: Math.round(count * share) }, () => {
      const variation = 0.72 + Math.random() * 0.56;
      return {
        x: Math.random() * width,
        y: Math.random() * height,
        phase: Math.random() * Math.PI * 2,
        radius: radius * variation,
        speed: speed * variation,
        opacity: opacity * (0.78 + Math.random() * 0.22),
        drift,
      };
    }),
  );
}

/**
 * Bind the page's snow toggle after its button is mounted.
 * @param {HTMLButtonElement} button
 * @param {{ defaultEnabled?: boolean }} [options]
 * @returns {() => void} Removes the overlay and releases all listeners.
 */
export function mountSnowify(button, { defaultEnabled = false } = {}) {
  const document = button.ownerDocument;
  const window = document.defaultView;
  mounted.get(document)?.();

  const motion = window.matchMedia('(prefers-reduced-motion: reduce)');
  let enabled = false;
  let canvas;
  let context;
  let sprite;
  let flakes = [];
  let width;
  let height;
  let frame = null;
  let lastTime = null;
  let disposed = false;

  function draw(delta) {
    context.clearRect(0, 0, width, height);
    for (const flake of flakes) {
      flake.phase += delta * 0.9;
      flake.x += (flake.drift * 0.6 + Math.sin(flake.phase) * flake.drift) * delta;
      flake.y += flake.speed * delta;
      const radius = flake.radius * 1.85;
      if (flake.y > height + radius) {
        flake.y = -radius;
        flake.x = Math.random() * width;
      }
      if (flake.x > width + radius) flake.x = -radius;
      if (flake.x < -radius) flake.x = width + radius;
      context.globalAlpha = flake.opacity;
      context.drawImage(sprite, flake.x - radius, flake.y - radius, radius * 2, radius * 2);
    }
  }

  function resize() {
    const bounds = canvas.getBoundingClientRect();
    const nextWidth = Math.max(1, bounds.width);
    const nextHeight = Math.max(1, bounds.height);
    const pixelRatio = Math.min(window.devicePixelRatio || 1, 2);
    const pixelWidth = Math.max(1, Math.round(nextWidth * pixelRatio));
    const pixelHeight = Math.max(1, Math.round(nextHeight * pixelRatio));
    if (width === nextWidth && height === nextHeight &&
        canvas.width === pixelWidth && canvas.height === pixelHeight) return;

    width = nextWidth;
    height = nextHeight;
    canvas.width = pixelWidth;
    canvas.height = pixelHeight;
    context.setTransform(pixelWidth / width, 0, 0, pixelHeight / height, 0, 0);
    flakes = makeFlakes(width, height);
    draw(0);
  }

  function animate(time) {
    const delta = lastTime === null ? 0 : Math.min((time - lastTime) / 1000, 0.05);
    lastTime = time;
    draw(delta);
    frame = window.requestAnimationFrame(animate);
  }

  function stop() {
    if (frame !== null) window.cancelAnimationFrame(frame);
    frame = null;
    lastTime = null;
  }

  function syncMotion() {
    if (document.hidden || motion.matches) {
      stop();
    } else if (frame === null) {
      resize();
      frame = window.requestAnimationFrame(animate);
    }
  }

  function enable() {
    const overlay = document.createElement('canvas');
    const drawingContext = overlay.getContext('2d');
    if (!drawingContext) {
      button.disabled = true;
      return;
    }

    overlay.className = 'snowify-overlay';
    overlay.setAttribute('aria-hidden', 'true');
    document.body.append(overlay);
    canvas = overlay;
    context = drawingContext;
    const style = window.getComputedStyle(canvas);
    sprite = makeSprite(
      document,
      style.getPropertyValue('--snowify-flake').trim() || '#f8fcff',
      style.getPropertyValue('--snowify-edge').trim() || 'rgba(52, 83, 106, 0.53)',
    );
    enabled = true;
    button.setAttribute('aria-pressed', 'true');
    window.addEventListener('resize', resize);
    document.addEventListener('visibilitychange', syncMotion);
    motion.addEventListener('change', syncMotion);
    resize();
    syncMotion();
  }

  function disable() {
    if (enabled) {
      stop();
      window.removeEventListener('resize', resize);
      document.removeEventListener('visibilitychange', syncMotion);
      motion.removeEventListener('change', syncMotion);
      canvas.remove();
      canvas = context = sprite = undefined;
      width = height = undefined;
      flakes = [];
      enabled = false;
    }
    button.setAttribute('aria-pressed', 'false');
  }

  function toggle() {
    if (enabled) disable();
    else enable();
    try {
      window.localStorage.setItem(storageKey, enabled ? '1' : '0');
    } catch {
      // The control still works when browser storage is unavailable.
    }
  }

  function dispose() {
    if (disposed) return;
    disposed = true;
    disable();
    button.removeEventListener('click', toggle);
    mounted.delete(document);
  }

  disable();
  let saved;
  try {
    saved = window.localStorage.getItem(storageKey);
  } catch {
    // Use the default when browser storage is unavailable.
  }
  if (saved === '1' || (saved !== '0' && defaultEnabled)) enable();
  button.addEventListener('click', toggle);
  mounted.set(document, dispose);
  return dispose;
}
