import "@fontsource-variable/archivo/wdth.css";
import "./style.css";

const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

// Light color: the rarity swatches set --glow on the root, and the whole page follows.
const swatches = [...document.querySelectorAll<HTMLButtonElement>("[data-swatches] .swatch")];
const pickerName = document.querySelector<HTMLOutputElement>("[data-picker-name]");
for (const s of swatches) {
  const color = s.dataset.glow ?? "#a26bff";
  s.style.setProperty("--c", color);
  s.addEventListener("click", () => {
    document.documentElement.style.setProperty("--glow", color);
    for (const o of swatches) o.setAttribute("aria-pressed", String(o === s));
    if (pickerName) pickerName.value = s.textContent?.trim() ?? "";
  });
}

// The pool of light leans a little toward the pointer.
const stage = document.querySelector<HTMLElement>("[data-stage]");
if (stage && window.matchMedia("(hover: hover)").matches) {
  const hero = stage.closest<HTMLElement>(".hero") ?? stage;
  hero.addEventListener("pointermove", (e) => {
    if (reduceMotion.matches) return;
    const r = stage.getBoundingClientRect();
    const x = ((e.clientX - r.left) / r.width) * 2 - 1;
    stage.style.setProperty("--lx", Math.max(-1, Math.min(1, x)).toFixed(3));
  });
  hero.addEventListener("pointerleave", () => stage.style.setProperty("--lx", "0"));
}

/** Wires a tab list: click or arrow keys select a tab and show its panel. */
function tabs(tabList: HTMLElement | null, onSelect?: (tab: HTMLButtonElement) => void) {
  if (!tabList) return;
  const all = [...tabList.querySelectorAll<HTMLButtonElement>('[role="tab"]')];
  const select = (tab: HTMLButtonElement, focus: boolean) => {
    for (const t of all) {
      const on = t === tab;
      t.setAttribute("aria-selected", String(on));
      t.tabIndex = on ? 0 : -1;
      const panel = document.getElementById(t.getAttribute("aria-controls") ?? "");
      if (panel) panel.hidden = !on;
    }
    if (focus) tab.focus();
    onSelect?.(tab);
  };
  for (const t of all) {
    t.addEventListener("click", () => select(t, false));
    t.addEventListener("keydown", (e) => {
      const i = all.indexOf(t);
      const next =
        e.key === "ArrowRight" ? all[(i + 1) % all.length] :
        e.key === "ArrowLeft" ? all[(i - 1 + all.length) % all.length] :
        e.key === "Home" ? all[0] :
        e.key === "End" ? all[all.length - 1] : null;
      if (next) {
        e.preventDefault();
        select(next, true);
      }
    });
  }
}

// The dock: its status line changes with the selected button, as it would in the app.
const dockStatus: Record<string, { title: string; sub: string; dot: string }> = {
  restore: { title: "Everything is original", sub: "No game files changed", dot: "" },
  offline: { title: "Starting without anti-cheat", sub: "Your setup and plugins are on", dot: "warn" },
  online: { title: "Starting with anti-cheat", sub: "Original files, ready for online", dot: "" },
};
const dot = document.querySelector<HTMLElement>("[data-dock-dot]");
const dockTitle = document.querySelector<HTMLElement>("[data-dock-title]");
const dockSub = document.querySelector<HTMLElement>("[data-dock-sub]");
tabs(document.querySelector<HTMLElement>(".dock"), (tab) => {
  const s = dockStatus[tab.dataset.dock ?? ""];
  if (!s) return;
  if (dockTitle) dockTitle.textContent = s.title;
  if (dockSub) dockSub.textContent = s.sub;
  if (dot) dot.className = `dot ${s.dot}`;
});
dot?.classList.add("warn");

tabs(document.querySelector<HTMLElement>(".tour-tabs"));
