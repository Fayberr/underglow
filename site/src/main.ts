import "@fontsource-variable/archivo/wdth.css";
import "./style.css";
import { startShow } from "./show";
import { tabs } from "./tabs";

// The feature wall: each name lights up in a rarity color.
const wall = document.querySelector<HTMLElement>("[data-wall]");
for (const b of wall?.querySelectorAll<HTMLElement>("[data-c]") ?? []) b.style.setProperty("--c", b.dataset.c ?? "");
tabs(wall, { hover: true });

if (document.querySelector("[data-show]")) void startShow();
