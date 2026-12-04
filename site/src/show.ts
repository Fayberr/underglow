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
import type { Stage } from "./scene/stage";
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
  let tops: number[] = [], holds: number[] = [];
  const measure = () => {
    const top = show.getBoundingClientRect().top + scrollY;
    tops = steps.map((s) => s.getBoundingClientRect().top + scrollY - top);
    holds = steps.map((s) => Math.max(0, s.offsetHeight - innerHeight));
    follow();
  };
  const follow = () => {
    const y = scrollY - show.offsetTop;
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
    canvas.parentElement?.classList.toggle("clear", !small && !!at?.dataset.color);
    if (still) stage?.redraw();
  };
  addEventListener("scroll", follow, { passive: true });
  new ResizeObserver(measure).observe(show);
  measure();
  /* Every step is a checkpoint, and so is the start of the normal page below. */
  if (!still)
    snapScroll(() => [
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
