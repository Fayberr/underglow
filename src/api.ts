// Typed bridge to the Rust side. In a plain browser (design previews) it falls back to mock data.
import { invoke as tauriInvoke, isTauri, convertFileSrc } from "@tauri-apps/api/core";
import { listen as tauriListen } from "@tauri-apps/api/event";
import { mockInvoke, mockImage } from "./mock";

export type Platform = "steam" | "epic" | "other";

export interface Install {
  platform: Platform;
  root: string;
  cooked: string;
  exe: string;
}

export interface SwapOp {
  ownedId: number;
  shownId: number;
  paint?: string | null;
  stripOwnedPaint: boolean;
  second?: { param: string; label: string; paint: string } | null;
  glow?: number | null;
}

export interface Graphics {
  presets: { id: string; name: string; detail: string }[];
  status: { found: boolean; changed: boolean; locked: boolean };
}

export interface ColorParts {
  mainLabel: string;
  others: { param: string; label: string; hex: string }[];
  supportsGlow: boolean;
}

export interface DecalOp {
  decalId: number;
  image: string;
  finish?: string | null;
  coverGlass: boolean;
}

export type Rgb = [number, number, number];

export interface BallOp {
  image: string;
  allModes: boolean;
  /** Panels, trim and lights, when made with the colour pickers. */
  colors?: [Rgb, Rgb, Rgb];
}

export interface PictureOp {
  itemId: number;
  image: string;
}

export interface SkyOp {
  arena: string;
  image: string;
  brightness: number;
  hideClouds: boolean;
}

// ── Stadium colours ──
export interface StadiumColorsOp {
  arena: string;
  blueTeam?: Rgb | null;
  orangeTeam?: Rgb | null;
  turfTint?: Rgb | null;
  lightingTint?: Rgb | null;
  boostPads?: Rgb | null;
  lightingStrength: number;
}

export interface StadiumChannelSupport {
  team1: boolean;
  team2: boolean;
  turf: boolean;
  lighting: boolean;
  boostPads: boolean;
}

export interface StadiumArenaStatus {
  file: string;
  label: string;
  installed: boolean;
  support: "supported" | "partial" | "unsupported";
  channels: StadiumChannelSupport;
  sublevels: string[];
  reason?: string | null;
}

export interface LoadingOp {
  image: string;
  mapScreens: boolean;
  startup: boolean;
}

/** The sky entry that counts for every arena without one of its own. */
export const ALL_ARENAS = "*";

export type SoundTarget = { kind: "item"; itemId: number } | { kind: "bank"; file: string };

export type SoundChange = { kind: "borrow"; itemId: number } | { kind: "file"; sound: string; name: string } | { kind: "mute" };

export interface SoundOp {
  target: SoundTarget;
  change: SoundChange;
}

export interface SoundBank {
  file: string;
  label: string;
  group: "announcer" | "crowd";
}

export interface MapOp {
  libraryId: string;
  name: string;
}

export interface BoostLook {
  start_rgb: [number, number, number];
  end_rgb: [number, number, number];
  ring_rgb: [number, number, number];
  disc_rgb: [number, number, number];
  disc_opacity: number;
  stripes: boolean;
  shadow: boolean;
  snow: boolean;
  /** Color of the full boost part (boost 81 to 100). Older looks fall back to Fill end. */
  top_rgb: [number, number, number] | null;
}

export interface HudConfig {
  preset_name: string;
  boost: BoostLook;
}

export interface Setup {
  version: number;
  name: string;
  swaps: SwapOp[];
  decals: DecalOp[];
  ball: BallOp | null;
  hud: HudConfig | null;
  pictures: PictureOp[];
  skies: SkyOp[];
  loading: LoadingOp | null;
  sounds: SoundOp[];
  map: MapOp | null;
  plugins: string[] | null;
  acPacks: string[] | null;
  /** Older setups do not have it. */
  hideDemolitions?: boolean;
  /** Own color (as seen on screen) for the flip reset indicator. Missing or null leaves the game's own. */
  flipResetColor?: [number, number, number] | null;
  // ── AlphaConsole custom car & boost meter imports ──
  /** Imported AlphaConsole custom 3D car models staged into mods/CustomCars/. */
  customCars?: CustomCarOp[];
  /** Imported AlphaConsole boost meter pack (replaces procedural hud when set). */
  customBoost?: CustomBoostOp | null;
  // ── Stadium colours ──
  stadium?: StadiumColorsOp | null;
}

// ── AlphaConsole custom car & boost meter imports ──

export interface CustomCarOp {
  ownedBodyId: number;
  packId: string;
  entryIndex: number;
  name: string;
}

export interface CustomBoostOp {
  packId: string;
  variantIndex: number;
  name: string;
}

export interface AcWheelScale {
  front: number;
  back: number;
}

export interface AcCustomCarEntry {
  name: string;
  meshPath: string;
  bodyId: number | null;
  hideWheels?: boolean | null;
  hideTrails?: boolean | null;
  wheelScale?: AcWheelScale | null;
  suspensionStiffnessScale?: number | null;
  chassisMaterialIndex?: number | null;
  skinMaterialIndex?: number | null;
  jsonFile: string;
}

export interface UdkCarUpkInfo {
  fileVersion: number;
  licenseeVersion: number;
  packageFlags: number;
  totalHeaderSize: number;
  nameCount: number;
  importCount: number;
  exportCount: number;
  skeletalMeshes: string[];
  sockets: string[];
  materials: string[];
  textures: string[];
  externalPackages: string[];
}

export interface AcCarPreviewEntry {
  entry: AcCustomCarEntry;
  upkFile: string;
  upkInfo: UdkCarUpkInfo;
}

export interface AcBoostPreviewVariant {
  index: number;
  name: string;
  parts: string[];
  jsonFile: string;
  dimensions: [number, number] | null;
}

export interface AcImportPreview {
  kind: "custom_car" | "boost_meter";
  name: string;
  sourceName: string;
  author: string | null;
  totalBytes: number;
  entryCount: number;
  cars: AcCarPreviewEntry[];
  boostVariants: AcBoostPreviewVariant[];
  previewPngB64: string | null;
  compatibilityNotes: string[];
}

export interface ImportedCarPack {
  id: string;
  name: string;
  author: string | null;
  importedAt: number;
  totalBytes: number;
  hasPreview: boolean;
  entries: AcCarPreviewEntry[];
  compatibilityNotes: string[];
}

export interface ImportedBoostVariant {
  index: number;
  name: string;
  parts: string[];
  background: string | null;
  fill: string | null;
  tint: string | null;
  glow: string | null;
  dimensions: [number, number] | null;
}

export interface ImportedBoostPack {
  id: string;
  name: string;
  author: string | null;
  importedAt: number;
  totalBytes: number;
  hasPreview: boolean;
  variants: ImportedBoostVariant[];
  compatibilityNotes: string[];
}

export interface Settings {
  keepSwapsOnline: boolean;
  startBakkesOffline: boolean;
  bakkesExe: string | null;
  onlineIcons: boolean;
  checkUpdates: boolean;
  restoreAfterGame: boolean;
  matchStats: boolean;
  peakMmr: boolean;
  /** Mode that gets the crown on the Peak tag and whose peak a click copies. */
  peakMain: PeakMode;
  overlay: boolean;
  inputOverlay: boolean;
  discordStatus: boolean;
  discordAppId: string;
  overlayCorner: Corner;
  padLayout: PadChoice;
  cueSounds: Partial<Record<Cue, string>>;
}

/** "auto" follows the connected controller. */
export type PadChoice = "auto" | PadLayout;
export type PadLayout = "xbox" | "playstation";
export type Corner = "top-left" | "top-right" | "bottom-left" | "bottom-right";
export type Cue = "myGoal" | "teamGoal" | "theirGoal" | "save" | "epicSave" | "demo" | "win" | "loss";

export interface MatchPlayer {
  name: string;
  team: 0 | 1;
  score: number;
  goals: number;
  assists: number;
  saves: number;
  shots: number;
  demos: number;
  /** Known for your own team only. */
  boost: number | null;
  me: boolean;
  /** Highest ratings of the player. Null while the Peak setting is off. */
  peak: Peak | null;
}

/** The modes with a peak. "doubles" is 2v2. */
export type PeakMode = "duel" | "doubles" | "standard";

/**
 * "loading": waiting its turn; "found": the site has a rating in at least one mode; "missing": it has none for the
 * player; "failed": no answer yet. `crown` is set for the highest peak of the match in the main mode.
 */
export interface Peak {
  status: "loading" | "found" | "missing" | "failed";
  duel: number | null;
  doubles: number | null;
  standard: number | null;
  crown: boolean;
}

export interface LiveMatch {
  arena: string;
  timeSeconds: number;
  overtime: boolean;
  replay: boolean;
  myTeam: 0 | 1 | null;
  teams: [{ score: number; color: string }, { score: number; color: string }];
  players: MatchPlayer[];
  lastGoal: { scorer: string; speed: number; mine: boolean } | null;
}

export interface Session {
  wins: number;
  losses: number;
  streak: number;
  goals: number;
  assists: number;
  saves: number;
  shots: number;
  demos: number;
  fastestGoal: number | null;
}

export interface MatchRecord {
  endedAt: number;
  arena: string;
  playlist: number | null;
  outcome: "win" | "loss" | "unfinished";
  overtime: boolean;
  scoreUs: number;
  scoreThem: number;
  points: number;
  goals: number;
  assists: number;
  saves: number;
  shots: number;
  demos: number;
  fastestGoal: number | null;
}

export interface StatsSnapshot {
  connected: boolean;
  live: LiveMatch | null;
  session: Session;
  showSession: boolean;
  showPad: boolean;
}

/** Controller state: sticks -1..1 (up positive), triggers 0..1, XInput button bits. */
export interface Pad {
  lx: number;
  ly: number;
  rx: number;
  ry: number;
  lt: number;
  rt: number;
  buttons: number;
}

/** What the overlay draws: the controller drawing, and the controller (null when none is connected). */
export interface PadState {
  layout: PadLayout;
  pad: Pad | null;
}

export interface StatsInfo extends StatsSnapshot {
  history: MatchRecord[];
  feed: { port: number; rate: number } | null;
  sessionStart: number;
}

export interface BakkesStatus {
  installed: boolean;
  dataRoot: string | null;
  injector: string | null;
  running: boolean;
}

export interface UpdateFound {
  version: string;
  notes: string | null;
}

export interface AppStateDto {
  version: string;
  dataDir: string;
  install: Install | null;
  setup: Setup;
  settings: Settings;
  activePreset: string | null;
  gameRunning: boolean;
  epicRunning: boolean;
  epicNoeac: boolean;
  modifiedFiles: number;
  bakkes: BakkesStatus;
  discordBuiltIn: boolean;
}

export interface Item {
  id: number;
  product: string;
  slot: string;
  quality: string;
  car: string | null;
  present: boolean;
}

export interface EditorData {
  paints: { name: string; hex: string }[];
  finishes: { id: string; label: string }[];
  hudPresets: HudConfig[];
  ballLooks: string[];
  skyLooks: string[];
}

export interface RestoreReport {
  restored: string[];
  removedAdded: string[];
  superseded: string[];
  failed: string[];
}

export interface OpResult {
  label: string;
  ok: boolean;
  message: string;
}

export interface PlayOutcome {
  launched: boolean;
  message: string;
  restore: RestoreReport | null;
  apply: { results: OpResult[] } | null;
  notes: string[];
}

export interface OnlineMap {
  name: string;
  short_desc: string;
  download_url: string;
  thumb_url: string | null;
  downloads: number;
  likes: number;
  rating: number | null;
  author: string | null;
  source: string;
  direct_download: boolean;
}

export interface WorkshopCatalog {
  items: OnlineMap[];
  stale: boolean;
  warning: string | null;
}

export interface LibraryMap {
  id: string;
  name: string;
  description: string;
  map_file_rel: string;
  thumb_file_rel: string | null;
  extra_files_rel: string[];
  source_url: string | null;
}

export interface InstalledPlugin {
  name: string;
  enabled: boolean;
  size: number;
  modified: number;
  hasSettings: boolean;
}

export interface OnlinePlugin {
  id: string;
  title: string;
  author: string;
  version: string;
  rating: number | null;
  description: string;
  thumb: string | null;
  downloads: string;
  updated: string;
  pageUrl: string | null;
  directDownload: boolean;
}

export interface AcPack {
  name: string;
  enabled: boolean;
  decals: string[];
  bodyIds: number[];
  size: number;
  preview: string | null;
}

export interface PresetSummary {
  id: string;
  name: string;
  updated: number;
  swaps: number;
  decals: number;
  hasBall: boolean;
  hasHud: boolean;
  pictures: number;
  skies: number;
  hasStadium?: boolean;
  hasLoading: boolean;
  sounds: number;
  map: string | null;
  plugins: number | null;
  acPacks: number | null;
  cover: string | null;
  customCars?: number | null;
  hasCustomBoost?: boolean | null;
}

export const inTauri = isTauri();

/** The backend signals that Epic must close before its launch options can change. */
export const EPIC_MUST_CLOSE = "EPIC_MUST_CLOSE";

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri) return mockInvoke<T>(cmd, args);
  try {
    return await tauriInvoke<T>(cmd, args);
  } catch (e) {
    throw new Error(typeof e === "string" ? e : e instanceof Error ? e.message : String(e));
  }
}

export async function listen<T>(event: string, cb: (payload: T) => void): Promise<() => void> {
  if (!inTauri) return () => {};
  return tauriListen<T>(event, (e) => cb(e.payload));
}

/** URL for an image served by the `ug://` protocol: icon/<id>, asset/<sha>, lthumb/<id>, wthumb/<url>, acprev/<pack>, accarprev/<id>, acboostprev/<id>. */
export function ug(kind: "icon" | "asset" | "lthumb" | "wthumb" | "acprev" | "accarprev" | "acboostprev", key: string | number): string {
  const path = `${kind}/${key}`;
  if (!inTauri) return mockImage(kind, String(key));
  return convertFileSrc(path, "ug");
}

export const api = {
  state: () => call<AppStateDto>("get_state"),
  gameRunning: () => call<boolean>("game_running"),
  closeGame: () => call<void>("close_game"),
  updateCheck: () => call<UpdateFound | null>("update_check"),
  boostPreview: (look: BoostLook, amount: number) => call<ArrayBuffer>("boost_preview", { look, amount }),
  boostPresets: () => call<HudConfig[]>("boost_presets_list"),
  boostPresetSave: (preset: HudConfig) => call<HudConfig[]>("boost_preset_save", { preset }),
  boostPresetDelete: (name: string) => call<HudConfig[]>("boost_preset_delete", { name }),
  updateInstall: () => call<void>("update_install"),
  findInstalls: () => call<Install[]>("find_installs"),
  setInstall: (path: string) => call<Install>("set_install", { path }),
  saveSettings: (settings: Settings) => call<void>("save_settings", { settings }),
  saveSetup: (setup: Setup, activePreset: string | null) => call<void>("save_setup", { setup, activePreset }),
  catalog: () => call<Item[]>("catalog"),
  editorData: () => call<EditorData>("editor_data"),
  graphicsInfo: () => call<Graphics>("graphics_info"),
  graphicsSet: (preset: string | null, lock: boolean) => call<string>("graphics_set", { preset, lock }),
  colorParts: (itemId: number) => call<ColorParts | null>("color_parts", { itemId }),
  importImage: (path: string, sky = false) => call<string>("import_image", { path, sky }),
  ballPalette: (name: string) => call<[Rgb, Rgb, Rgb]>("ball_palette", { name }),
  ballColorImage: (colors: [Rgb, Rgb, Rgb]) => call<string>("ball_color_image", { colors }),
  ballLookImage: (name: string) => call<string>("ball_look_image", { name }),
  decalTemplate: (car: string) => call<string>("decal_template", { car }),
  ballTemplate: () => call<string>("ball_template"),
  skyLookImage: (name: string) => call<string>("sky_look_image", { name }),
  // ── Stadium colours ──
  stadiumInspect: () => call<StadiumArenaStatus[]>("stadium_inspect"),
  borderPreview: (itemId: number, image: string) => call<ArrayBuffer>("border_preview", { itemId, image }),
  soundBanks: () => call<SoundBank[]>("sound_banks"),
  importSound: (path: string) => call<{ id: string; seconds: number; name: string }>("import_sound", { path }),
  ownSound: (id: string) => call<ArrayBuffer>("own_sound", { id }),
  gameSound: (itemId: number | null, bank: string | null) => call<ArrayBuffer>("game_sound", { itemId, bank }),
  saveAssetAs: (id: string, dest: string) => call<void>("save_asset_as", { id, dest }),
  carMesh: (car: string) => call<ArrayBuffer>("car_mesh", { car }),
  playOnline: () => call<PlayOutcome>("play_online"),
  playOffline: () => call<PlayOutcome>("play_offline"),
  restore: () => call<PlayOutcome>("restore_originals"),
  closeEpic: () => call<void>("close_epic"),
  statsInfo: () => call<StatsInfo>("stats_info"),
  statsSnapshot: () => call<StatsSnapshot>("stats_snapshot"),
  statsNewSession: () => call<void>("stats_new_session"),
  statsClearHistory: () => call<void>("stats_clear_history"),
  statsEnableFeed: () => call<void>("stats_enable_feed"),
  statsTestSound: (id: string) => call<void>("stats_test_sound", { id }),
  workshopOnline: (force: boolean) => call<WorkshopCatalog>("workshop_online", { force }),
  workshopCached: () => call<WorkshopCatalog>("workshop_cached"),
  workshopLibrary: () => call<LibraryMap[]>("workshop_library"),
  workshopDownload: (item: OnlineMap) => call<LibraryMap>("workshop_download", { item }),
  workshopImport: (path: string) => call<LibraryMap>("workshop_import", { path }),
  workshopDelete: (id: string) => call<void>("workshop_delete", { id }),
  pluginsInstalled: () => call<InstalledPlugin[]>("plugins_installed"),
  pluginSetEnabled: (name: string, on: boolean) => call<void>("plugin_set_enabled", { name, on }),
  pluginUninstall: (name: string) => call<void>("plugin_uninstall", { name }),
  pluginsOnline: (force: boolean) => call<OnlinePlugin[]>("plugins_online", { force }),
  pluginsCached: () => call<{ plugins: OnlinePlugin[]; stale: boolean } | null>("plugins_cached"),
  pluginInstall: (id: string) => call<string[]>("plugin_install", { id }),
  pluginInstallZip: (path: string) => call<string[]>("plugin_install_zip", { path }),
  acList: () => call<AcPack[]>("ac_list"),
  acImport: (path: string) => call<string>("ac_import", { path }),
  acSetEnabled: (name: string, on: boolean) => call<void>("ac_set_enabled", { name, on }),
  acDelete: (name: string) => call<void>("ac_delete", { name }),
  acExportDecal: (decalId: number, packName: string) => call<string>("ac_export_decal", { decalId, packName }),
  // ── AlphaConsole custom car & boost meter imports ──
  acImportInspect: (path: string) => call<AcImportPreview>("ac_import_inspect", { path }),
  acCarsList: () => call<ImportedCarPack[]>("ac_cars_list"),
  acCarImport: (path: string) => call<ImportedCarPack>("ac_car_import", { path }),
  acCarDelete: (id: string) => call<void>("ac_car_delete", { id }),
  acBoostsList: () => call<ImportedBoostPack[]>("ac_boosts_list"),
  acBoostImport: (path: string) => call<ImportedBoostPack>("ac_boost_import", { path }),
  acBoostDelete: (id: string) => call<void>("ac_boost_delete", { id }),
  acBoostPreview: (id: string, variantIndex: number, amount: number) =>
    call<ArrayBuffer>("ac_boost_preview", { id, variantIndex, amount }),
  presets: () => call<PresetSummary[]>("presets_list"),
  presetSave: (name: string, existingId: string | null) => call<PresetSummary>("preset_save", { name, existingId }),
  presetUse: (id: string) => call<Setup>("preset_use", { id }),
  presetDelete: (id: string) => call<void>("preset_delete", { id }),
  presetCode: (id: string | null) => call<{ code: string; omits: string[] }>("preset_code", { id }),
  presetFromCode: (code: string, name: string) => call<PresetSummary>("preset_from_code", { code, name }),
  presetExport: (id: string, dest: string) => call<void>("preset_export", { id, dest }),
  presetImport: (path: string) => call<PresetSummary>("preset_import", { path }),
};

export const emptySetup = (): Setup => ({
  version: 1,
  name: "",
  swaps: [],
  decals: [],
  ball: null,
  hud: null,
  pictures: [],
  skies: [],
  loading: null,
    sounds: [],
  map: null,
  plugins: null,
  acPacks: null,
});
