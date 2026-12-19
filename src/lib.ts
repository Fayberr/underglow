import type { Item, Setup, SoundTarget } from "./api";

const rarityHex: Record<string, string> = {
  common: "#b8b8be",
  uncommon: "#8fd3ff",
  rare: "#4a8cff",
  veryrare: "#a26bff",
  import: "#ff4d5e",
  exotic: "#f5d547",
  blackmarket: "#ff3db5",
  limited: "#ff8a3d",
  premium: "#4fe0b0",
  legacy: "#d7a35e",
};

const rarityName: Record<string, string> = {
  common: "Common",
  uncommon: "Uncommon",
  rare: "Rare",
  veryrare: "Very rare",
  import: "Import",
  exotic: "Exotic",
  blackmarket: "Black market",
  limited: "Limited",
  premium: "Premium",
  legacy: "Legacy",
};

export const rarityColor = (q: string) => rarityHex[q.toLowerCase()] ?? rarityHex.common;
export const rarityLabel = (q: string) => rarityName[q.toLowerCase()] ?? q;

/** Rarity order from rarest to most common, for sorting. */
const rank = ["blackmarket", "exotic", "import", "veryrare", "rare", "uncommon", "limited", "premium", "legacy", "common"];
export const rarityRank = (q: string) => {
  const i = rank.indexOf(q.toLowerCase());
  return i < 0 ? rank.length : i;
};

/** Slots shown in the item browser, in a sensible order, with short display names. */
export const SLOTS: { slot: string; label: string }[] = [
  { slot: "Body", label: "Cars" },
  { slot: "Decal", label: "Decals" },
  { slot: "Wheels", label: "Wheels" },
  { slot: "Rocket Boost", label: "Boosts" },
  { slot: "Goal Explosion", label: "Goal explosions" },
  { slot: "Trail", label: "Trails" },
  { slot: "Topper", label: "Toppers" },
  { slot: "Antenna", label: "Antennas" },
  { slot: "Paint Finish", label: "Finishes" },
  { slot: "Engine Audio", label: "Engine sounds" },
  { slot: "Player Banner", label: "Banners" },
  { slot: "Avatar Border", label: "Borders" },
  { slot: "Player Anthem", label: "Anthems" },
];

export const slotLabel = (slot: string) => SLOTS.find((s) => s.slot === slot)?.label ?? slot;

/** Singular noun for one item of a slot, for sentences. */
export function slotNoun(slot: string): string {
  const m: Record<string, string> = {
    Body: "car",
    Decal: "decal",
    Wheels: "wheels",
    "Rocket Boost": "boost",
    "Goal Explosion": "goal explosion",
    Trail: "trail",
    Topper: "topper",
    Antenna: "antenna",
    "Paint Finish": "paint finish",
    "Engine Audio": "engine sound",
    "Player Banner": "banner",
    "Avatar Border": "border",
    "Player Anthem": "anthem",
  };
  return m[slot] ?? "item";
}

export function plural(n: number, one: string, many = `${one}s`) {
  return `${n} ${n === 1 ? one : many}`;
}

export function setupSummary(s: Setup): string {
  const parts: string[] = [];
  if (s.swaps.length) parts.push(plural(s.swaps.length, "swap"));
  if (s.customCars?.length) parts.push(plural(s.customCars.length, "custom car"));
  if (s.decals.length) parts.push(plural(s.decals.length, "decal"));
  if (s.ball) parts.push("ball");
  if (s.customBoost || s.hud) parts.push("boost meter");
  if (s.pictures.length) parts.push(plural(s.pictures.length, "picture"));
  if (s.skies.length) parts.push("sky");
  if (hasStadiumColors(s)) parts.push("stadium colours");
  if (s.loading) parts.push("loading screen");
  if (s.sounds.length) parts.push(plural(s.sounds.length, "sound"));
  if (s.map) parts.push("map");
  if (s.hideDemolitions) parts.push("no demolition explosions");
  if (s.flipResetColor) parts.push("flip reset color");
  if (!parts.length) return "No changes yet";
  return parts.join(", ");
}

export const hasStadiumColors = (s: Setup) =>
  !!(s.stadium && (s.stadium.blueTeam || s.stadium.orangeTeam || s.stadium.turfTint || s.stadium.lightingTint || s.stadium.boostPads));

export const gameChangeCount = (s: Setup) =>
  s.swaps.length +
  (s.customCars?.length ?? 0) +
  s.decals.length +
  s.pictures.length +
  (s.skies.length ? 1 : 0) +
  (hasStadiumColors(s) ? 1 : 0) +
  s.sounds.length +
  (s.ball ? 1 : 0) +
  (s.hud || s.customBoost ? 1 : 0) +
  (s.loading ? 1 : 0) +
  (s.map ? 1 : 0) +
  (s.hideDemolitions ? 1 : 0) +
  (s.flipResetColor ? 1 : 0);

/** One entry per thing whose sound can change. */
export const soundKey = ({ target }: { target: SoundTarget }) => (target.kind === "item" ? `i${target.itemId}` : `b${target.file}`);

export function matches(item: Item, q: string): boolean {
  if (!q) return true;
  const t = q.toLowerCase();
  return item.product.toLowerCase().includes(t) || String(item.id) === t;
}

/** How the game's own flip reset indicator looks on screen (matches `FLIP_RESET_GAME_RGB` in the engine). */
export const FLIP_RESET_GAME_RGB: [number, number, number] = [200, 203, 255];

export const rgbHex = (c: [number, number, number]) => "#" + c.map((v) => v.toString(16).padStart(2, "0")).join("");
export function hexRgb(h: string): [number, number, number] {
  const m = h.replace("#", "");
  return [0, 2, 4].map((i) => parseInt(m.slice(i, i + 2), 16) || 0) as [number, number, number];
}

export function fmtBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(0)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

export function ago(secs: number): string {
  const d = Date.now() / 1000 - secs;
  if (d < 90) return "just now";
  if (d < 3600) return `${Math.round(d / 60)} min ago`;
  if (d < 86400) return `${Math.round(d / 3600)} h ago`;
  return new Date(secs * 1000).toLocaleDateString();
}
