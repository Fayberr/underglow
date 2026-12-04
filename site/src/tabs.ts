/** Wires a tab list: click, hover (if asked) or arrow keys select a tab and show its panel. */
export function tabs(tabList: HTMLElement | null, opts: { hover?: boolean } = {}) {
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
  };
  for (const t of all) {
    t.addEventListener("click", () => select(t, false));
    if (opts.hover) t.addEventListener("pointerenter", (e) => e.pointerType === "mouse" && select(t, false));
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
