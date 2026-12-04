// Connects the page to the hall: scrolling moves the camera, the buttons switch the lights.
import ballShot from "./img/ball-2560.webp";
import ballSmall from "./img/ball-1280.webp";
import boostShot from "./img/boost-2560.webp";
import boostSmall from "./img/boost-1280.webp";
import itemsShot from "./img/items-2560.webp";
import itemsSmall from "./img/items-1280.webp";
import presetsShot from "./img/presets-2560.webp";
import presetsSmall from "./img/presets-1280.webp";
import statsShot from "./img/stats-2560.webp";
import statsSmall from "./img/stats-1280.webp";
import type { Box, Stage } from "./scene/stage";
import { snapScroll } from "./snap";

const root = document.documentElement;
const $ = <T extends Element>(q: string) => document.querySelector<T>(q);

const DOCK: Record<string, { title: string; sub: string; warn: boolean; on: boolean }> = {
  offline: { title: "Starting without anti-cheat", sub: "Your setup and plugins are on", warn: true, on: true },
  restore: { title: "Everything is original", sub: "No game files changed", warn: false, on: false },
  online: { title: "Starting with anti-cheat", sub: "Original files, ready for online", warn: false, on: false },
};

export async function startShow() {
  const canvas = $<HTMLCanvasElement>("[data-canvas]");
  const steps = [...document.querySelectorAll<HTMLElement>("[data-step]")];
  if (!canvas || !steps.length) return;
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const small = matchMedia("(max-width: 760px)").matches;
  let stage: Stage | undefined;

  /* Light color: the hero swatches choose it, each window brings its own. */
  const swatches = [...document.querySelectorAll<HTMLButtonElement>("[data-swatches] .swatch")];
  const name = $<HTMLOutputElement>("[data-picker-name]");
  let picked = "#a26bff", current = "";
  const setGlow = (c: string) => {
    if (c === current) return;
    current = c;
    root.style.setProperty("--glow", c);
    stage?.setGlow(c);
  };
  for (const s of swatches) {
    const color = s.dataset.glow ?? picked;
    s.style.setProperty("--c", color);
    s.addEventListener("click", () => {
      picked = color;
      for (const o of swatches) o.setAttribute("aria-pressed", String(o === s));
      if (name) name.value = s.textContent?.trim() ?? "";
      setGlow(color);
      stage?.tap(0, -0.3);
    });
  }

  /* The bar from the app */
  const dot = $<HTMLElement>("[data-dock-dot]"), title = $<HTMLElement>("[data-dock-title]"), sub = $<HTMLElement>("[data-dock-sub]");
  const dock = [...document.querySelectorAll<HTMLButtonElement>("[data-dock]")];
  if (title) title.textContent = "6 game files changed";
  if (sub) sub.textContent = "2 swaps, boost meter";
  dot?.classList.add("warn");
  for (const b of dock)
    b.addEventListener("click", () => {
      const d = DOCK[b.dataset.dock ?? ""];
      if (!d) return;
      for (const o of dock) o.setAttribute("aria-pressed", String(o === b));
      if (title) title.textContent = d.title;
      if (sub) sub.textContent = d.sub;
      dot?.classList.toggle("warn", d.warn);
      stage?.setSetup(d.on);
    });

  const giveUp = () => {
    stage?.stop();
    stage = undefined;
    root.classList.add("no-gl");
  };
  try {
    const { createStage } = await import("./scene/stage");
    stage = createStage(canvas, {
      still,
      small,
      colors: steps.flatMap((s) => s.dataset.color ?? []),
      shots: small ? [itemsSmall, boostSmall, ballSmall, statsSmall, presetsSmall] : [itemsShot, boostShot, ballShot, statsShot, presetsShot],
      onLost: giveUp,
    });
    await stage.ready();
  } catch {
    giveUp();
    return;
  }

  /* Scroll position to camera position: a step holds while its text is pinned, then hands over to the next. */
  const show = canvas.closest<HTMLElement>("[data-show]")!;
  const texts = steps.map((s) => s.querySelector<HTMLElement>(".step-in"));
  const slots = steps.map((s) => s.querySelector<HTMLElement>("[data-slot]"));
  let tops: number[] = [], holds: number[] = [], boxes: (Box | undefined)[] = [];
  let snap: ReturnType<typeof snapScroll> | undefined;
  /** The checkpoint the page rests on, and the page size that was true for. */
  let resting = -1, measured = "";
  const size = () => `${show.offsetWidth}x${show.offsetHeight}`;
  const measure = () => {
    const top = show.getBoundingClientRect().top + scrollY;
    tops = steps.map((s) => s.getBoundingClientRect().top + scrollY - top);
    holds = steps.map((s) => Math.max(0, s.offsetHeight - innerHeight));
    /* Positions inside the pinned text layer are screen positions once the step rests. */
    boxes = slots.map((slot, i) => {
      const inner = texts[i];
      return slot && inner ? { x: inner.offsetLeft + slot.offsetLeft, y: slot.offsetTop, w: slot.offsetWidth, h: slot.offsetHeight } : undefined;
    });
    stage?.setBoxes(boxes);
    /* After a resize or zoom the same scroll position is somewhere between two windows: stay on the one being looked at. */
    if (measured && size() !== measured && resting >= 0) {
      snap?.cancel();
      scrollTo({ top: show.offsetTop + tops[resting], behavior: "instant" });
    }
    measured = size();
    follow();
  };
  const follow = () => {
    const y = scrollY - show.offsetTop;
    /* While the size is changing the old checkpoints say nothing, so the last one stands. */
    if (size() === measured) resting = tops.findIndex((t) => Math.abs(y - t) <= 2);
    let p = 0;
    for (let i = 0; i < steps.length; i++) {
      if (y < tops[i]) break;
      const gap = (tops[i + 1] ?? Infinity) - tops[i] - holds[i];
      p = i + Math.min(1, Math.max(0, (y - tops[i] - holds[i]) / gap));
    }
    /* Each text goes out as the camera leaves it, so nothing has to be read against a moving picture. */
    texts.forEach((t, i) => {
      const on = Math.min(1, Math.max(0, 1.4 - Math.abs(p - i) * 3));
      t?.style.setProperty("opacity", String(on));
      t?.classList.toggle("out", on < 0.2);
    });
    if (still) p = Math.round(p);
    stage?.setProgress(p);
    const at = steps[Math.round(p)];
    setGlow(at?.dataset.color ?? picked);
    /* Beside the text the floor stays bright; under a picture the text needs the shade. */
    const n = Math.round(p), box = boxes[n], text = at?.querySelector<HTMLElement>(".panel");
    const under = !!box && !!text && box.y + box.h <= text.offsetTop;
    const hall = canvas.parentElement;
    hall?.classList.toggle("clear", !!text && !under && !!at?.dataset.color);
    hall?.classList.toggle("under", under);
    if (under) hall?.style.setProperty("--under", `${box.y + box.h - 12}px`);
    if (still) stage?.redraw();
  };
  addEventListener("scroll", follow, { passive: true });
  const resized = new ResizeObserver(measure);
  /* The texts too: their size moves the room that is left, also when only a font arrives. */
  for (const el of [show, ...show.querySelectorAll(".panel, .play-text, .hero-bar, .dock")]) resized.observe(el);
  measure();
  /* Every step is a checkpoint, and so is the start of the normal page below. */
  if (!still)
    snap = snapScroll(() => [
      ...tops.map((t, i) => ({ y: Math.round(show.offsetTop + t), hold: holds[i] })),
      { y: Math.round(show.offsetTop + show.offsetHeight), hold: Infinity },
    ]);

  if (matchMedia("(hover: hover)").matches)
    addEventListener("pointermove", (e) => stage?.pointer((e.clientX / innerWidth) * 2 - 1, (e.clientY / innerHeight) * 2 - 1), { passive: true });
  canvas.addEventListener("click", (e) => stage?.tap((e.clientX / innerWidth) * 2 - 1, 1 - (e.clientY / innerHeight) * 2));

  /* Only draw while someone can see it */
  let seen = true;
  const run = () => (still ? stage?.redraw() : seen && !document.hidden ? stage?.start() : stage?.stop());
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; run(); }).observe(canvas);
  document.addEventListener("visibilitychange", run);
  root.classList.add("lit");
  run();
  void stage.loadShots();
}
