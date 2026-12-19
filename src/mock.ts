// Stand-in data for design previews in a normal browser. Never used inside the app.
import type { AppStateDto, BoostLook, HudConfig, Item, Peak, Rgb, Settings, Setup } from "./api";

const names: Record<string, string[]> = {
  Body: ["Octane", "Fennec", "Dominus", "Breakout", "Backfire", "Takumi", "Merc", "Venom", "Batmobile", "Endo", "Nimbus", "Werewolf"],
  Wheels: ["Cristiano", "Zomba", "Draco", "Dieci", "Tunica", "Lucci", "Almas", "Stallion", "Hikari", "Chakram", "Tomahawk", "Equalizer", "Apex", "Ninja Star", "Infinium", "Reaper"],
  Decal: ["Octane: Flames", "Octane: Tiger Tiger", "Octane: Dissolver", "Octane: Stripes", "Fennec: Tech", "Fennec: Wings", "Dominus: Skulls", "Octane: Lightning"],
  "Rocket Boost": ["Alpha Boost", "Hellfire", "Nitrous", "Standard", "Ion", "Sandstorm", "Burnout", "Plasma"],
  "Goal Explosion": ["Dueling Dragons", "Fireworks", "Hellfire", "Big Splash", "Voxel", "Hammer Head"],
  Topper: ["Halo", "Sombrero", "Wizard Hat", "Crown", "Antlers"],
  Antenna: ["Retro Ball", "Cupcake", "Star", "Lightbulb"],
  Trail: ["Ion", "Rainbow", "Sandstorm", "Hot Rocks"],
  "Player Banner": ["Calculated", "Wild Thing", "Blue Sky", "Starlight", "Carbon", "Sunset"],
  "Avatar Border": ["Gold Frame", "Neon Ring", "Hex", "Crown Frame"],
};
const qualities = ["Common", "Uncommon", "Rare", "VeryRare", "Import", "Exotic", "BlackMarket", "Limited", "Premium", "Legacy"];

function buildItems(): Item[] {
  const out: Item[] = [];
  let id = 1000;
  for (const [slot, list] of Object.entries(names)) {
    list.forEach((product, i) => {
      out.push({
        id: id++,
        product,
        slot,
        quality: qualities[(i * 7 + slot.length) % qualities.length],
        car: slot === "Decal" ? product.split(":")[0] : null,
        present: i % 9 !== 8,
      });
    });
  }
  return out;
}

const items = buildItems();

let setup: Setup = {
  version: 1,
  name: "Night shift",
  swaps: [
    { ownedId: 1016, shownId: 1012 + 4, paint: "Titanium White", stripOwnedPaint: true },
    { ownedId: 1000, shownId: 1001, paint: null, stripOwnedPaint: false },
  ],
  decals: [],
  ball: null,
  hud: {
    preset_name: "Cyber Mint",
    boost: {
      start_rgb: [40, 230, 170],
      end_rgb: [150, 255, 220],
      ring_rgb: [30, 120, 100],
      disc_rgb: [6, 14, 12],
      disc_opacity: 0.85,
      stripes: true,
      shadow: true,
      snow: false,
      top_rgb: [150, 255, 220],
    },
  },
  pictures: [],
  skies: [],
  loading: null,
  sounds: [],
  map: null,
  plugins: null,
  acPacks: null,
};

// Kept between calls so the toggles in a browser preview really switch things on and off.
let mockSettings: Settings = { keepSwapsOnline: true, startBakkesOffline: true, bakkesExe: null, onlineIcons: true, checkUpdates: true, restoreAfterGame: false, matchStats: true, peakMmr: false, peakMain: "doubles", overlay: true, inputOverlay: true, discordStatus: false, discordAppId: "", overlayCorner: "top-right", padLayout: "auto", cueSounds: { myGoal: "a1" } };

const state = (): AppStateDto => ({
  version: "0.1.0",
  dataDir: "C:\\Users\\you\\AppData\\Local\\Underglow",
  install: {
    platform: "steam",
    root: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\rocketleague",
    cooked: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\rocketleague\\TAGame\\CookedPCConsole",
    exe: "",
  },
  setup,
  settings: mockSettings,
  activePreset: null,
  gameRunning: false,
  epicRunning: false,
  epicNoeac: false,
  modifiedFiles: 6,
  discordBuiltIn: true,
  bakkes: { installed: true, dataRoot: "C:\\Users\\you\\AppData\\Roaming\\bakkesmod\\bakkesmod", injector: "C:\\Program Files\\BakkesMod\\BakkesMod.exe", running: false },
});

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const boostPresetKey = "underglow.preview.boostPresets";
const readBoostPresets = (): HudConfig[] => JSON.parse(localStorage.getItem(boostPresetKey) ?? "[]");
const boostPalettes: [string, Rgb, Rgb, Rgb, Rgb, Partial<BoostLook>?][] = [
  ["Cyber Mint", [40, 230, 170], [150, 255, 220], [30, 120, 100], [6, 14, 12]],
  ["OLED Stealth", [120, 120, 128], [240, 240, 245], [60, 60, 66], [0, 0, 0]],
  ["Solar Gold", [255, 150, 40], [255, 225, 90], [160, 110, 30], [20, 14, 6]],
  ["Crimson Pulse", [200, 20, 50], [255, 90, 110], [120, 20, 40], [16, 4, 6]],
  ["Glacier Frost", [56, 189, 248], [224, 242, 254], [240, 249, 255], [8, 15, 26], { stripes: false, snow: true }],
  ["Violet Synth", [139, 92, 246], [236, 72, 153], [245, 208, 254], [12, 8, 20], { disc_opacity: 0.88 }],
];

export async function mockInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  await wait(120);
  const r = (v: unknown) => v as T;
  switch (cmd) {
    case "get_state":
      return r(state());
    case "game_running":
      return r(false);
    case "close_game":
      return r(null);
    case "update_check":
      return r(null);
    case "catalog":
      return r(items);
    case "save_setup":
      setup = args?.setup as Setup;
      return r(undefined);
    case "color_parts":
      return {
        mainLabel: "Outer Flame",
        others: [
          { param: "InnerColor", label: "Inner Core", hex: "#FFD27A" },
          { param: "SmokeColor", label: "Smoke", hex: "#5A5A66" },
        ],
        supportsGlow: true,
      } as T;
    case "save_settings":
      mockSettings = args?.settings as Settings;
      return r(undefined);
    case "stats_info":
    case "stats_snapshot":
      return r(mockStats());
    case "graphics_info":
      return {
        presets: [
          { id: "dark", name: "Dark textures", detail: "The darker community look with sharp textures." },
          { id: "fps", name: "Most frames per second", detail: "Switches off shadows and reflections and makes world textures very small." },
        ],
        status: { found: true, changed: true, locked: false },
      } as T;
    case "editor_data":
      return r({
        paints: [
          ["Titanium White", "#F2F2F2"], ["Black", "#161616"], ["Crimson", "#C8102E"], ["Pink", "#FF5EC9"],
          ["Cobalt", "#3E4CFF"], ["Sky Blue", "#59C3FF"], ["Burnt Sienna", "#7A3B1A"], ["Saffron", "#FFD84A"],
          ["Lime", "#9BFF3A"], ["Forest Green", "#2E7D32"], ["Orange", "#FF8A1F"], ["Purple", "#8E44FF"],
          ["Grey", "#8A8A8A"], ["Gold", "#D4AF37"],
        ].map(([name, hex]) => ({ name, hex })),
        finishes: ["Glossy", "Matte", "Metallic", "Pearlescent", "Anodized", "Toon"].map((l) => ({ id: l.toLowerCase(), label: l })),
        hudPresets: boostPalettes.map(([name, start, end, ring, disc, details]) => ({
          preset_name: name,
          boost: { start_rgb: start, end_rgb: end, ring_rgb: ring, disc_rgb: disc, disc_opacity: 0.85, stripes: true, shadow: true, snow: false, top_rgb: end, ...details },
        })),
        ballLooks: ["High-Contrast Pro", "OLED Stealth", "Cyber Mint", "Solar Gold"],
        skyLooks: ["Deep Space Starfield", "Aurora Borealis", "Neon Synth Sunset", "Crimson Nebula", "OLED Pitch Black"],
      });
    case "sound_banks":
      return r([
        ...["Announcer Default", "Announcer Hoops", "Announcer Rumble"].map((label) => ({ file: `VO_${label}.bnk`, label, group: "announcer" })),
        ...["Stadium", "Neo Tokyo", "Menu", "Notifications"].map((label) => ({ file: `SFX_Amb_${label}.bnk`, label, group: "crowd" })),
      ]);
    case "sky_look_image":
    case "import_image":
      return r("preview-image");
    // ── Stadium colours ──
    case "stadium_inspect": {
      const full = { team1: true, team2: true, turf: true, lighting: true, boostPads: true };
      const partial = { team1: true, team2: true, turf: false, lighting: true, boostPads: true };
      const none = { team1: false, team2: false, turf: false, lighting: false, boostPads: false };
      return r([
        { file: "EuroStadium_P.upk", label: "Mannfield", installed: true, support: "supported", channels: full, sublevels: [] },
        { file: "CS_P.upk", label: "Champions Field", installed: true, support: "supported", channels: full, sublevels: ["CS_Field.upk", "CS_Lights.upk", "CS_Grounds.upk", "CS_OOB.upk", "CS_OOB2.upk"] },
        { file: "Stadium_P.upk", label: "DFH Stadium", installed: true, support: "supported", channels: full, sublevels: [] },
        { file: "Park_P.upk", label: "Beckwith Park", installed: true, support: "supported", channels: full, sublevels: [] },
        { file: "UtopiaStadium_P.upk", label: "Utopia Coliseum", installed: true, support: "supported", channels: full, sublevels: [] },
        { file: "NeoTokyo_Standard_P.upk", label: "Neo Tokyo", installed: true, support: "partial", channels: partial, sublevels: [], reason: "Unavailable in this arena: turf tint." },
        { file: "Underwater_P.upk", label: "Aquadome", installed: true, support: "partial", channels: partial, sublevels: [], reason: "Unavailable in this arena: turf tint." },
        { file: "ShatterShot_P.upk", label: "Core 707 (Dropshot)", installed: true, support: "unsupported", channels: none, sublevels: [], reason: "Dropshot has no team lookup textures, turf MICs, or standard boost pad MICs." },
        { file: "Labs_Galleon_P.upk", label: "Galleon", installed: true, support: "unsupported", channels: none, sublevels: [], reason: "Rocket Labs arena does not expose standard stadium colour channels." },
        { file: "Labs_Underpass_P.upk", label: "Underpass", installed: true, support: "unsupported", channels: none, sublevels: [], reason: "Reserved for Workshop maps so custom maps never collide with stadium edits." },
      ]);
    }
    case "boost_presets_list":
      return r(readBoostPresets());
    case "boost_preset_save": {
      const preset = args?.preset as HudConfig;
      const name = preset.preset_name.trim();
      const key = name.toLowerCase();
      const saved = readBoostPresets();
      if (!name || name.length > 48 || /[\u0000-\u001f\u007f-\u009f]/.test(name)) {
        throw new Error("Enter a preset name of 1 to 48 characters");
      }
      if (key === "custom" || boostPalettes.some(([p]) => p.toLowerCase() === key) || saved.some((p) => p.preset_name.toLowerCase() === key)) {
        throw new Error("That name is already in use. Choose another preset name.");
      }
      saved.push({ ...preset, preset_name: name });
      localStorage.setItem(boostPresetKey, JSON.stringify(saved));
      return r(saved);
    }
    case "boost_preset_delete": {
      const saved = readBoostPresets().filter((p) => p.preset_name !== args?.name);
      localStorage.setItem(boostPresetKey, JSON.stringify(saved));
      return r(saved);
    }
    case "presets_list":
      return r([
        { id: "a", name: "Night shift", updated: Date.now() / 1000 - 3600, swaps: 4, decals: 1, hasBall: true, hasHud: true, pictures: 1, skies: 1, hasStadium: true, hasLoading: false, sounds: 2, map: null, plugins: 3, acPacks: 1, cover: null },
        { id: "b", name: "Tournament clean", updated: Date.now() / 1000 - 86400 * 3, swaps: 2, decals: 0, hasBall: false, hasHud: true, pictures: 0, skies: 0, hasStadium: false, hasLoading: false, sounds: 0, map: null, plugins: null, acPacks: null, cover: null },
      ]);
    case "plugins_installed":
      return r([
        { name: "AlphaConsole", enabled: true, size: 2400000, modified: 0, hasSettings: true },
        { name: "RocketStats", enabled: true, size: 900000, modified: 0, hasSettings: true },
        { name: "SpeedFlipTrainer", enabled: false, size: 500000, modified: 0, hasSettings: false },
      ]);
    case "plugins_online":
      return r(
        ["AlphaConsole for BakkesMod", "Predictdator", "RocketStats", "Speedflip Trainer", "Workshop Map Loader", "Ingame Rank"].map((t, i) => ({
          id: `modify-plugin-${i}`, title: t, author: ["glhglh", "Jan_", "Lyliiya", "Halfway"][i % 4], version: `v1.${i}.0`, rating: 3.6 + (i % 4) * 0.35,
          description: "Shows the predicted ball path and adds a few training helpers to free play.", thumb: null, downloads: `${(i + 2) * 73000}`, updated: "2025-11-08", pageUrl: "https://modifyapp.com/rocket-league/plugins", directDownload: true,
        })),
      );
    case "plugins_cached":
      return r(null);
    case "plugin_install":
      return r([]);
    case "ac_list":
      return r([
        { name: "Night Lines", enabled: true, decals: ["Night Lines (Octane)"], bodyIds: [23], size: 4200000, preview: null },
        { name: "Paper Tiger", enabled: false, decals: ["Paper Tiger (Fennec)"], bodyIds: [4284], size: 3800000, preview: null },
      ]);
    // ── AlphaConsole custom car & boost meter imports ──
    case "ac_cars_list":
      return r([
        {
          id: "ae86-demo",
          name: "AE86",
          author: "Community Creator",
          importedAt: Date.now() / 1000 - 3600,
          totalBytes: 8651458,
          hasPreview: false,
          entries: [
            {
              entry: { name: "AE86", meshPath: "AE86.ae86_SK", bodyId: 22, wheelScale: { front: 0.8, back: 0.8 }, jsonFile: "AE86/AE86.json" },
              upkFile: "upk/AE86.upk",
              upkInfo: { fileVersion: 868, licenseeVersion: 0, packageFlags: 0x20001, totalHeaderSize: 60336, nameCount: 195, importCount: 34, exportCount: 38, skeletalMeshes: ["ae86_SK"], sockets: [], materials: ["Body_Texture_3_MIC"], textures: ["Body_Diffuse"], externalPackages: [] },
            },
          ],
          compatibilityNotes: ["Preserves your equipped car body's normal hitbox and gameplay."],
        },
      ]);
    case "ac_boosts_list":
      return r([
        {
          id: "rank-boost-demo",
          name: "Rank Boost Meter",
          author: null,
          importedAt: Date.now() / 1000 - 1800,
          totalBytes: 2036902,
          hasPreview: false,
          variants: [
            { index: 0, name: "1 bronze", parts: ["Background", "Fill", "Glow"], background: "v0/background.png", fill: "v0/fill.png", tint: null, glow: "v0/glow.png", dimensions: [512, 512] },
            { index: 1, name: "6 champ", parts: ["Background", "Fill", "Glow"], background: "v1/background.png", fill: "v1/fill.png", tint: null, glow: "v1/glow.png", dimensions: [512, 512] },
          ],
          compatibilityNotes: ["Injects directly into GFX_Hud_SF.upk, GFx_ReplayHud_SF.upk, and GFX_SpectatorHud_SF.upk."],
        },
      ]);
    case "ac_car_delete":
    case "ac_boost_delete":
      return r(undefined);
    case "workshop_library":
      return r([{ id: "dribble-2", name: "Dribble Challenge 2", description: "Ground dribbling course", map_file_rel: "", thumb_file_rel: null, extra_files_rel: [], source_url: null }]);
    case "workshop_cached":
      return r({ items: [], stale: true, warning: null });
    case "workshop_online":
      return r({
        items: ["Lethamyr's Rings", "Dribble Challenge 2", "Speed Jump: Rings 3", "Air Dribble Hoops", "Obstacle Course 4", "Minigolf"].map((n, i) => ({
          name: n, short_desc: "A course map for practicing car control.", download_url: "https://modifyapp.com/rocket-league/maps", thumb_url: null, downloads: 12000 * (i + 1), likes: 400 * (i + 2), rating: i % 2 ? null : 4.5, author: i % 2 ? null : "Workshop creator", source: i % 2 ? "Lethamyr" : "Modify", direct_download: true,
        })),
        stale: false,
        warning: null,
      });
    case "ball_palette":
      return r([[238, 240, 244], [38, 42, 50], [255, 168, 28]]);
    case "ball_color_image":
      return r("preview-image");
    default:
      return r(undefined);
  }
}

const rarityHue: Record<string, number> = { Common: 0, Uncommon: 200, Rare: 220, VeryRare: 270, Import: 355, Exotic: 50, BlackMarket: 320, Limited: 25 };

export function mockImage(kind: string, key: string): string {
  const n = Number(key) || key.length * 37;
  const item = items.find((i) => i.id === n);
  const hue = item ? (rarityHue[item.quality] ?? (n * 47) % 360) : (n * 47) % 360;
  const sat = item?.quality === "Common" ? 0 : 70;
  let shape = `<circle cx="128" cy="128" r="70" fill="url(#g)"/><circle cx="128" cy="128" r="28" fill="#111"/>`;
  if (item?.slot === "Body" || item?.slot === "Decal")
    shape = `<path d="M30 150 L70 105 L150 95 L215 118 L228 150 Z" fill="url(#g)"/><circle cx="78" cy="156" r="20" fill="#0c0c0e"/><circle cx="186" cy="156" r="20" fill="#0c0c0e"/>`;
  if (kind !== "icon") shape = `<rect x="0" y="0" width="256" height="256" fill="url(#g)"/>`;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl(${hue} ${sat}% 70%)"/><stop offset="1" stop-color="hsl(${(hue + 30) % 360} ${sat}% 38%)"/></linearGradient></defs>${shape}</svg>`;
  return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
}

function mockStats() {
  // With the Peak setting on, every player carries a tag. One of each answer, so the preview shows them all.
  const rated = (duel: number, doubles: number, standard: number): Peak => ({ status: "found", duel, doubles, standard, crown: false });
  const peaks: Record<string, Peak> = {
    You: rated(818, 1549, 1810),
    Teammate: rated(1720, 1312, 1205),
    "Opponent one": rated(1402, 1688, 1544),
    "Opponent two": { status: "missing", duel: null, doubles: null, standard: null, crown: false },
  };
  // The crown goes to the highest peak of the match in the main mode, like the app does.
  const top = Math.max(...Object.values(peaks).map((v) => v[mockSettings.peakMain] ?? 0));
  const peakOf = (name: string): Peak | null => {
    const v = peaks[name];
    return mockSettings.peakMmr && v ? { ...v, crown: v[mockSettings.peakMain] === top } : null;
  };
  const p = (name: string, team: 0 | 1, goals: number, saves: number, boost: number | null, me = false) => ({
    name, team, score: goals * 100 + saves * 50 + 40, goals, assists: 0, saves, shots: goals + 1, demos: 0, boost, me,
    peak: peakOf(name),
  });
  const rec = (h: number, outcome: "win" | "loss" | "unfinished", us: number, them: number, goals: number, arena: string) => ({
    endedAt: Math.floor(Date.now() / 1000) - h * 600, arena, playlist: 11, outcome, overtime: h === 3, scoreUs: us, scoreThem: them,
    points: 300 + goals * 100, goals, assists: 1, saves: 2, shots: goals + 2, demos: h % 2, fastestGoal: goals ? 88 + h * 9.4 : null,
  });
  return {
    connected: true,
    showSession: true,
    showPad: true,
    live: {
      arena: "Futura Garden (Night)", timeSeconds: 154, overtime: false, replay: false, myTeam: 0,
      teams: [{ score: 2, color: "#1873FF" }, { score: 1, color: "#C26418" }],
      players: [p("You", 0, 2, 1, 64, true), p("Teammate", 0, 0, 2, 12), p("Opponent one", 1, 1, 0, null), p("Opponent two", 1, 0, 1, null)],
      lastGoal: { scorer: "You", speed: 112.4, mine: true },
    },
    session: { wins: 4, losses: 2, streak: 2, goals: 9, assists: 3, saves: 11, shots: 17, demos: 2, fastestGoal: 131.6 },
    history: [rec(1, "win", 3, 1, 2, "Futura Garden (Night)"), rec(2, "win", 2, 1, 1, "Mannfield"), rec(3, "loss", 2, 3, 1, "DFH Stadium"), rec(4, "unfinished", 0, 1, 0, "Neo Tokyo"), rec(5, "loss", 0, 2, 0, "Champions Field")],
    feed: { port: 49123, rate: 1 },
    sessionStart: Math.floor(Date.now() / 1000) - 7200,
  };
}
