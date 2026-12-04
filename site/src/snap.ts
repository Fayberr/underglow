// Moves from one checkpoint to the next, so the page never rests halfway between two pictures.

/** A place to rest: from `y`, with `hold` pixels that still scroll freely. The last one holds to the end of the page. */
export interface Stop {
  y: number;
  hold: number;
}

const DURATION = 620;
/** A second push may take over this long after the last one started. */
const AGAIN = 300;
const ease = (t: number) => (t < 0.5 ? 8 * t ** 4 : 1 - (-2 * t + 2) ** 4 / 2);

export function snapScroll(getStops: () => Stop[]) {
  let raf = 0, started = -Infinity, goal = 0;
  const moving = () => raf !== 0;
  const cancel = () => {
    cancelAnimationFrame(raf);
    raf = 0;
  };
  const go = (y: number) => {
    cancel();
    const from = scrollY;
    started = performance.now();
    goal = y;
    const tick = (now: number) => {
      const t = Math.min(1, Math.max(0, (now - started) / DURATION));
      scrollTo({ top: from + (y - from) * ease(t), behavior: "instant" });
      raf = t < 1 ? requestAnimationFrame(tick) : 0;
    };
    raf = requestAnimationFrame(tick);
  };

  /** The checkpoint to move to for a push of `d` pixels, or null when the page may simply scroll. */
  const next = (d: number): number | null => {
    const stops = getStops();
    const y = moving() ? goal : scrollY;
    if (d > 0) {
      for (const s of stops) {
        if (y < s.y - 2) return s.y;
        if (y + 2 < s.y + s.hold) return null;
      }
      return null;
    }
    for (let i = stops.length - 1; i >= 0; i--) {
      const s = stops[i];
      if (y > s.y + s.hold + 2) return s.y + s.hold;
      if (y > s.y + 2) return y + d < s.y ? s.y : null;
    }
    return null;
  };

  /* Wheel and touchpad. A swipe on a touchpad is many events that grow and then fade out; it moves one checkpoint.
     A new push only counts after a pause, or when the events grow again after they had faded. */
  let lastTime = -Infinity, lastSize = 0, lastDir = 0, peak = 0, faded = true, free = false;
  addEventListener("wheel", (e) => {
    if (e.ctrlKey || e.defaultPrevented || Math.abs(e.deltaX) > Math.abs(e.deltaY) || !e.deltaY) return;
    const d = e.deltaY * (e.deltaMode === 1 ? 33 : e.deltaMode === 2 ? innerHeight : 1);
    const size = Math.abs(d), dir = Math.sign(d);
    const pause = e.timeStamp - lastTime > 160 || dir !== lastDir;
    const notch = size >= 90 && size === lastSize;
    if (pause) { peak = 0; faded = true; free = false; }
    const fresh = pause || notch || (faded && size > lastSize * 1.4 + 4);
    if (size < peak * 0.6) faded = true;
    peak = Math.max(peak, size);
    lastTime = e.timeStamp;
    lastSize = size;
    lastDir = dir;

    const y = next(d);
    if (y === null && !moving() && (fresh || free)) {
      free = true;
      return;
    }
    e.preventDefault();
    if (y === null || !fresh || performance.now() - started < AGAIN) return;
    free = false;
    faded = false;
    peak = size;
    go(y);
  }, { passive: false });

  addEventListener("keydown", (e) => {
    if (e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey) return;
    const el = e.target instanceof Element ? e.target.closest("button, input, textarea, select, [role=tab]") : null;
    if (el) return;
    const page = innerHeight * 0.9;
    const d = e.key === "ArrowDown" ? 40 : e.key === "ArrowUp" ? -40 : e.key === "PageDown" ? page : e.key === "PageUp" ? -page : e.key === " " ? (e.shiftKey ? -page : page) : 0;
    if (!d) return;
    const y = next(d);
    if (y === null) return;
    e.preventDefault();
    if (performance.now() - started >= AGAIN) go(y);
  });

  /* Fingers, the scroll bar and links scroll as always; whatever rests between two checkpoints goes on to the one it was heading for. */
  let rest = scrollY, touching = false;
  const settle = () => {
    if (moving() || touching) return;
    const stops = getStops();
    const y = scrollY;
    const i = stops.findIndex((s) => y <= s.y + s.hold + 2);
    const b = stops[i], a = stops[i - 1];
    if (!a || !b || y >= b.y - 2) {
      rest = y;
      return;
    }
    const from = a.y + a.hold;
    const part = (y - from) / (b.y - from);
    go(part > (rest <= from + 2 ? 0.1 : 0.9) ? b.y : from);
    rest = goal;
  };
  if ("onscrollend" in window) addEventListener("scrollend", settle);
  else {
    let timer = 0;
    addEventListener("scroll", () => {
      clearTimeout(timer);
      timer = window.setTimeout(settle, 140);
    }, { passive: true });
  }
  addEventListener("touchstart", () => { touching = true; cancel(); }, { passive: true });
  const lift = (e: TouchEvent) => {
    touching = e.touches.length > 0;
    /* A finger lifted without a fling sends no further scroll. */
    const at = scrollY;
    if (!touching) setTimeout(() => { if (Math.abs(scrollY - at) < 1) settle(); }, 90);
  };
  addEventListener("touchend", lift, { passive: true });
  addEventListener("touchcancel", lift, { passive: true });

  return { cancel };
}
