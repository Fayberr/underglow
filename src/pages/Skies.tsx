import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { ImagePlus, RotateCcw, Trash2 } from "lucide-react";
import { ALL_ARENAS, api, ug, type Rgb, type SkyOp, type StadiumArenaStatus, type StadiumColorsOp } from "../api";
import { useImageImport } from "../components/useImageImport";
import { Notice, Toggle } from "../components/ui";
import { hexRgb, rgbHex } from "../lib";
import { useApp } from "../store";

const NO_SKY = { image: "", brightness: 1, hideClouds: false };

type Tab = "sky" | "stadium";

// ── Stadium colours defaults & curated palettes ──────────────────────────────

const STOCK_BLUE: Rgb = [24, 115, 255];
const STOCK_ORANGE: Rgb = [255, 115, 16];
const STOCK_TURF: Rgb = [155, 200, 116];
const STOCK_LIGHTING: Rgb = [220, 228, 240];
const STOCK_BOOST: Rgb = [255, 170, 40];

const EMPTY_STADIUM: StadiumColorsOp = {
  arena: ALL_ARENAS,
  blueTeam: null,
  orangeTeam: null,
  turfTint: null,
  lightingTint: null,
  boostPads: null,
  lightingStrength: 0.55,
};

interface StadiumPalettePreset {
  name: string;
  blueTeam: Rgb;
  orangeTeam: Rgb;
  turfTint: Rgb;
  lightingTint: Rgb;
  boostPads: Rgb;
  lightingStrength: number;
}

const STADIUM_PALETTES: StadiumPalettePreset[] = [
  {
    name: "Neon Cyber",
    blueTeam: [0, 229, 255],
    orangeTeam: [255, 42, 133],
    turfTint: [44, 62, 94],
    lightingTint: [108, 124, 255],
    boostPads: [184, 92, 255],
    lightingStrength: 0.62,
  },
  {
    name: "Emerald vs Gold",
    blueTeam: [16, 222, 136],
    orangeTeam: [255, 198, 48],
    turfTint: [82, 142, 96],
    lightingTint: [188, 245, 212],
    boostPads: [255, 216, 74],
    lightingStrength: 0.45,
  },
  {
    name: "OLED Monochrome",
    blueTeam: [232, 240, 255],
    orangeTeam: [112, 118, 128],
    turfTint: [64, 72, 82],
    lightingTint: [182, 190, 204],
    boostPads: [242, 244, 248],
    lightingStrength: 0.58,
  },
  {
    name: "Sunset Synth",
    blueTeam: [86, 132, 255],
    orangeTeam: [255, 98, 64],
    turfTint: [118, 72, 114],
    lightingTint: [255, 142, 110],
    boostPads: [255, 184, 66],
    lightingStrength: 0.55,
  },
];

function stadiumHasColor(op: StadiumColorsOp | null | undefined): boolean {
  return !!(op && (op.blueTeam || op.orangeTeam || op.turfTint || op.lightingTint || op.boostPads));
}

function sameRgb(a?: Rgb | null, b?: Rgb | null): boolean {
  if (!a && !b) return true;
  if (!a || !b) return false;
  return a[0] === b[0] && a[1] === b[1] && a[2] === b[2];
}

function sameStadium(a: StadiumColorsOp | null, b: StadiumColorsOp): boolean {
  if (!a) return false;
  return (
    a.arena === b.arena &&
    sameRgb(a.blueTeam, b.blueTeam) &&
    sameRgb(a.orangeTeam, b.orangeTeam) &&
    sameRgb(a.turfTint, b.turfTint) &&
    sameRgb(a.lightingTint, b.lightingTint) &&
    sameRgb(a.boostPads, b.boostPads) &&
    Math.abs((a.lightingStrength ?? 0.55) - (b.lightingStrength ?? 0.55)) < 0.005
  );
}

export function SkiesPage() {
  const [tab, setTab] = useState<Tab>("sky");
  const tabs = (
    <div className="segmented" role="tablist" aria-label="Arena appearance">
      <button role="tab" aria-selected={tab === "sky"} aria-pressed={tab === "sky"} onClick={() => setTab("sky")}>
        Sky
      </button>
      <button role="tab" aria-selected={tab === "stadium"} aria-pressed={tab === "stadium"} onClick={() => setTab("stadium")}>
        Stadium colours
      </button>
    </div>
  );
  return tab === "sky" ? <SkyTabView tabs={tabs} /> : <StadiumTabView tabs={tabs} />;
}

function SkyTabView({ tabs }: { tabs: ReactNode }) {
  const { setup, updateSetup, editor, toast, playButtons } = useApp();
  // One sky for every map. Setups from before 0.2.17 may hold one per arena; the one for all of them wins.
  const current = setup.skies.find((s) => s.arena === ALL_ARENAS) ?? setup.skies[0] ?? null;
  const [draft, setDraft] = useState<Omit<SkyOp, "arena">>(current ?? NO_SKY);
  const [look, setLook] = useState<string | null>(null);
  const { working, run, importImage } = useImageImport((image) => setDraft((d) => ({ ...d, image })));
  const changed = !current || current.image !== draft.image || current.brightness !== draft.brightness || current.hideClouds !== draft.hideClouds;

  return (
    <div className="page">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Skies</h1>
            <p className="lede">Hang your own sky over every map. It looks the same wherever you play.</p>
          </div>
          {tabs}
        </div>
        <div className="scroll">
          <div className="section">
            <h2 className="section-title">Sky</h2>
            <div className="chips">
              {(editor?.skyLooks ?? []).map((name) => (
                <button
                  key={name}
                  className="chip text"
                  aria-pressed={look === name}
                  disabled={!!working}
                  onClick={() => {
                    setLook(name);
                    void run(`Painting ${name}`, () => api.skyLookImage(name), "Could not make that sky");
                  }}
                >
                  {name}
                </button>
              ))}
            </div>
            <div className="row wrap">
              <button
                className="btn"
                disabled={!!working}
                onClick={() => {
                  setLook(null);
                  void importImage("Choose a 360 degree picture", true);
                }}
              >
                <ImagePlus size={15} />
                Import your own
              </button>
              <span className="small">A 360 degree picture, twice as wide as it is tall, wraps around cleanly.</span>
            </div>
          </div>
        </div>
      </section>
      <aside className="inspector" aria-label="Sky preview">
        <Panorama image={draft.image ? ug("asset", draft.image) : null} brightness={draft.brightness} />
        <div className="section" style={{ gap: 6 }}>
          <h2 className="item-name">Every map</h2>
          <span className="small">{working ?? (current ? "In your setup" : draft.image ? "Not in your setup yet" : "Choose a sky on the left")}</span>
        </div>
        <label className="stack" style={{ gap: 6 }}>
          <span className="row">
            <b className="grow" style={{ fontSize: 13, fontWeight: 600 }}>Brightness</b>
            <span className="small num">{Math.round(draft.brightness * 100)}%</span>
          </span>
          <input type="range" className="slider" min={20} max={250} step={5} value={Math.round(draft.brightness * 100)} onChange={(e) => setDraft((d) => ({ ...d, brightness: Number(e.target.value) / 100 }))} />
        </label>
        <Toggle checked={draft.hideClouds} onChange={(v) => setDraft((d) => ({ ...d, hideClouds: v }))} title="Hide clouds and haze" detail="Shows more of your picture on cloudy maps." />
        <div className="row">
          <button
            className="btn primary grow"
            disabled={!draft.image || !changed}
            onClick={() => {
              updateSetup((s) => ({ ...s, skies: [{ arena: ALL_ARENAS, ...draft }] }));
              toast("ok", current ? "Sky updated" : "Sky added", `You will see it after ${playButtons}.`);
            }}
          >
            {current ? "Update sky" : "Add to setup"}
          </button>
          {current && (
            <button className="btn icon danger" aria-label="Remove sky" title="Remove sky" onClick={() => updateSetup((s) => ({ ...s, skies: [] }))}>
              <Trash2 size={15} />
            </button>
          )}
        </div>
      </aside>
    </div>
  );
}

// ── Stadium colours tab ──────────────────────────────────────────────────────

function StadiumTabView({ tabs }: { tabs: ReactNode }) {
  const { setup, updateSetup, toast, playButtons } = useApp();
  const current = setup.stadium ?? null;
  const [draft, setDraft] = useState<StadiumColorsOp>(() => ({
    ...EMPTY_STADIUM,
    ...(current ?? {}),
    arena: current?.arena ?? ALL_ARENAS,
    lightingStrength: current?.lightingStrength ?? 0.55,
  }));
  const [arenas, setArenas] = useState<StadiumArenaStatus[]>([]);
  const [inspecting, setInspecting] = useState(true);
  const [inspectError, setInspectError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setInspecting(true);
    setInspectError(null);
    api
      .stadiumInspect()
      .then((list) => {
        if (!cancelled) setArenas(list);
      })
      .catch((e) => {
        if (!cancelled) setInspectError((e as Error).message);
      })
      .finally(() => {
        if (!cancelled) setInspecting(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const installedSupported = useMemo(() => arenas.filter((a) => a.installed && a.support !== "unsupported"), [arenas]);
  const selectedStatus = useMemo(
    () => (draft.arena === ALL_ARENAS ? null : arenas.find((a) => a.file.toLowerCase() === draft.arena.toLowerCase()) ?? null),
    [arenas, draft.arena],
  );
  const unsupportedSelected = selectedStatus != null && (selectedStatus.support === "unsupported" || !selectedStatus.installed);
  const hasAny = stadiumHasColor(draft);
  const changed = !sameStadium(current, draft);
  const canApply = hasAny && changed && !unsupportedSelected && (draft.arena !== ALL_ARENAS || inspecting || installedSupported.length > 0);

  const patchChannel = (key: "blueTeam" | "orangeTeam" | "turfTint" | "lightingTint" | "boostPads", value: Rgb | null) =>
    setDraft((d) => ({ ...d, [key]: value }));

  const applyPalette = (p: StadiumPalettePreset) =>
    setDraft((d) => ({
      ...d,
      blueTeam: p.blueTeam,
      orangeTeam: p.orangeTeam,
      turfTint: p.turfTint,
      lightingTint: p.lightingTint,
      boostPads: p.boostPads,
      lightingStrength: p.lightingStrength,
    }));

  return (
    <div className="page">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Stadium colours</h1>
            <p className="lede">Recolour team neon trim, turf tint, ambient lighting, fog, and boost pads. Layers cleanly with your custom sky.</p>
          </div>
          {tabs}
        </div>
        <div className="scroll">
          <div className="stadium-stack">
            <section className="section">
              <div className="row wrap">
                <h2 className="section-title grow">Arena scope</h2>
                <span className="small">
                  {inspecting
                    ? "Inspecting arenas…"
                    : installedSupported.length
                      ? `${installedSupported.length} supported arena${installedSupported.length === 1 ? "" : "s"} found`
                      : "No supported arenas found"}
                </span>
              </div>
              <select
                className="input stadium-select"
                aria-label="Arena scope"
                value={draft.arena}
                onChange={(e) => setDraft((d) => ({ ...d, arena: e.target.value }))}
              >
                <option value={ALL_ARENAS}>All supported standard arenas</option>
                {arenas.map((a) => (
                  <option key={a.file} value={a.file}>
                    {a.label} ({a.support === "supported" ? "Full" : a.support === "partial" ? "Partial" : "Unsupported"}
                    {!a.installed ? " · Not installed" : ""})
                  </option>
                ))}
              </select>
              {inspectError && <Notice>{inspectError}</Notice>}
              {selectedStatus && (
                <div className="stadium-status-row">
                  <span className={`stadium-badge ${selectedStatus.support}`}>
                    {selectedStatus.support === "supported" ? "Full support" : selectedStatus.support === "partial" ? "Partial support" : "Unsupported"}
                  </span>
                  <span className="small">
                    {selectedStatus.sublevels.length > 0
                      ? `${selectedStatus.sublevels.length} sublevel${selectedStatus.sublevels.length === 1 ? "" : "s"} linked`
                      : selectedStatus.installed
                        ? "Single-package arena"
                        : "Not installed"}
                  </span>
                </div>
              )}
              {unsupportedSelected && (
                <Notice>{selectedStatus?.reason ?? "This arena is unsupported or missing from your Rocket League folder."}</Notice>
              )}
              {selectedStatus && selectedStatus.support === "partial" && selectedStatus.reason && (
                <Notice kind="info">{selectedStatus.reason}</Notice>
              )}
            </section>

            <section className="section">
              <h2 className="section-title">Curated palettes</h2>
              <div className="chips">
                {STADIUM_PALETTES.map((p) => (
                  <button key={p.name} className="chip text stadium-palette-chip" onClick={() => applyPalette(p)}>
                    <span className="stadium-dots" aria-hidden>
                      <i style={{ background: rgbHex(p.blueTeam) }} />
                      <i style={{ background: rgbHex(p.orangeTeam) }} />
                      <i style={{ background: rgbHex(p.turfTint) }} />
                      <i style={{ background: rgbHex(p.boostPads) }} />
                    </span>
                    {p.name}
                  </button>
                ))}
              </div>
            </section>

            <section className="section">
              <h2 className="section-title">Channels</h2>
              <div className="stadium-channels">
                <ChannelRow
                  label="Blue side"
                  detail="Team1_ColorLookup trim lights, hex glass, hotspots & banners"
                  value={draft.blueTeam ?? null}
                  fallback={STOCK_BLUE}
                  available={selectedStatus ? selectedStatus.channels.team1 : true}
                  onChange={(c) => patchChannel("blueTeam", c)}
                />
                <ChannelRow
                  label="Orange side"
                  detail="Team2_ColorLookup trim lights, hex glass, hotspots & banners"
                  value={draft.orangeTeam ?? null}
                  fallback={STOCK_ORANGE}
                  available={selectedStatus ? selectedStatus.channels.team2 : true}
                  onChange={(c) => patchChannel("orangeTeam", c)}
                />
                <ChannelRow
                  label="Turf tint"
                  detail="Grass MIC LightColor preserving day/night exposure"
                  value={draft.turfTint ?? null}
                  fallback={STOCK_TURF}
                  available={selectedStatus ? selectedStatus.channels.turf : true}
                  onChange={(c) => patchChannel("turfTint", c)}
                />
                <ChannelRow
                  label="Lighting & fog"
                  detail="Blends LightComponent & HeightFog colours (keeps Sky brightness)"
                  value={draft.lightingTint ?? null}
                  fallback={STOCK_LIGHTING}
                  available={selectedStatus ? selectedStatus.channels.lighting : true}
                  onChange={(c) => patchChannel("lightingTint", c)}
                >
                  {draft.lightingTint && (
                    <label className="stack stadium-intensity">
                      <span className="row">
                        <span className="small grow">Blend intensity</span>
                        <span className="small num">{Math.round((draft.lightingStrength ?? 0.55) * 100)}%</span>
                      </span>
                      <input
                        type="range"
                        className="slider"
                        min={15}
                        max={100}
                        step={5}
                        value={Math.round((draft.lightingStrength ?? 0.55) * 100)}
                        onChange={(e) => setDraft((d) => ({ ...d, lightingStrength: Number(e.target.value) / 100 }))}
                      />
                    </label>
                  )}
                </ChannelRow>
                <ChannelRow
                  label="Boost pads"
                  detail="BoostPad_Color & scroll glow across standard arenas"
                  value={draft.boostPads ?? null}
                  fallback={STOCK_BOOST}
                  available={selectedStatus ? selectedStatus.channels.boostPads : true}
                  onChange={(c) => patchChannel("boostPads", c)}
                />
              </div>
              <p className="small" style={{ margin: 0 }}>
                Materials driven solely by the game&apos;s runtime <code>TeamColor_WorldSpace</code> uniform keep match team colours.{" "}
                <code>Labs_Underpass_P.upk</code> is always excluded so Workshop maps never conflict.
              </p>
            </section>
          </div>
        </div>
      </section>

      <aside className="inspector" aria-label="Stadium colour preview">
        <StadiumPreview op={draft} />
        <div className="section" style={{ gap: 6 }}>
          <h2 className="item-name">{draft.arena === ALL_ARENAS ? "All supported arenas" : selectedStatus?.label ?? draft.arena}</h2>
          <span className="small">
            {unsupportedSelected
              ? "Cannot apply to this arena"
              : current && sameStadium(current, draft)
                ? "In your setup"
                : hasAny
                  ? "Not in your setup yet"
                  : "Enable at least one channel on the left"}
          </span>
        </div>
        <div className="row">
          <button
            className="btn primary grow"
            disabled={!canApply}
            onClick={() => {
              updateSetup((s) => ({ ...s, stadium: { ...draft } }));
              toast("ok", current ? "Stadium colours updated" : "Stadium colours added", `You will see them after ${playButtons}.`);
            }}
          >
            {current ? "Update stadium" : "Add to setup"}
          </button>
          {current && (
            <button
              className="btn icon danger"
              aria-label="Remove stadium colours"
              title="Remove stadium colours"
              onClick={() => {
                updateSetup((s) => ({ ...s, stadium: null }));
                setDraft(EMPTY_STADIUM);
              }}
            >
              <Trash2 size={15} />
            </button>
          )}
        </div>
        <button className="btn ghost sm" disabled={!hasAny} onClick={() => setDraft((d) => ({ ...EMPTY_STADIUM, arena: d.arena }))}>
          <RotateCcw size={13} />
          Reset all channels to stock
        </button>
      </aside>
    </div>
  );
}

function ChannelRow({
  label,
  detail,
  value,
  fallback,
  available,
  onChange,
  children,
}: {
  label: string;
  detail: string;
  value: Rgb | null;
  fallback: Rgb;
  available: boolean;
  onChange: (c: Rgb | null) => void;
  children?: ReactNode;
}) {
  const active = value != null;
  const shown = rgbHex(value ?? fallback);
  return (
    <div className={`stadium-channel ${active ? "on" : ""} ${available ? "" : "unavailable"}`}>
      <div className="row">
        <div className="grow stack" style={{ gap: 2 }}>
          <span className="row" style={{ gap: 8 }}>
            <b style={{ fontSize: 13.5, fontWeight: 600 }}>{label}</b>
            {!available && <span className="stadium-badge partial">Not in arena</span>}
          </span>
          <span className="small">{detail}</span>
        </div>
        <div className="row" style={{ gap: 8, flex: "none" }}>
          <input
            type="color"
            className="color-input"
            aria-label={`${label} colour`}
            value={shown}
            onChange={(e) => onChange(hexRgb(e.target.value))}
          />
          <button
            className="btn sm ghost"
            onClick={() => onChange(active ? null : fallback)}
            title={active ? "Reset to stock game colour" : "Enable custom colour"}
          >
            {active ? "Stock" : "Use"}
          </button>
        </div>
      </div>
      {children}
    </div>
  );
}

function StadiumPreview({ op }: { op: StadiumColorsOp }) {
  const blue = rgbHex(op.blueTeam ?? STOCK_BLUE);
  const orange = rgbHex(op.orangeTeam ?? STOCK_ORANGE);
  const turf = rgbHex(op.turfTint ?? STOCK_TURF);
  const boost = rgbHex(op.boostPads ?? STOCK_BOOST);
  const light = rgbHex(op.lightingTint ?? STOCK_LIGHTING);
  const fogGlow = op.lightingTint ? Math.max(0.18, (op.lightingStrength ?? 0.55) * 0.55) : 0.14;
  return (
    <div
      className="stadium-preview"
      role="img"
      aria-label="Live stadium colour preview"
      style={{
        ["--st-blue" as string]: blue,
        ["--st-orange" as string]: orange,
        ["--st-turf" as string]: turf,
        ["--st-boost" as string]: boost,
        ["--st-light" as string]: light,
        ["--st-fog-alpha" as string]: String(fogGlow),
      }}
    >
      <div className="st-pitch">
        <div className="st-half left" />
        <div className="st-half right" />
        <div className="st-midline" />
        <div className="st-circle" />
        <div className="st-goal left" />
        <div className="st-goal right" />
        <span className="st-pad tl" />
        <span className="st-pad bl" />
        <span className="st-pad tm" />
        <span className="st-pad bm" />
        <span className="st-pad tr" />
        <span className="st-pad br" />
      </div>
      <div className="st-legend">
        <span><i style={{ background: blue }} />Blue</span>
        <span><i style={{ background: orange }} />Orange</span>
        <span><i style={{ background: turf }} />Turf</span>
        <span><i style={{ background: boost }} />Boost</span>
        <span><i style={{ background: light }} />Light</span>
      </div>
    </div>
  );
}

/** The 360 picture as a window you can drag to look around. */
function Panorama({ image, brightness }: { image: string | null; brightness: number }) {
  const [x, setX] = useState(0);
  const from = useRef<number | null>(null);
  return (
    <div
      className="panorama"
      tabIndex={0}
      role="img"
      aria-label={image ? "Sky preview. Drag or use the arrow keys to look around." : "No sky chosen"}
      style={image ? { backgroundImage: `url("${image}")`, backgroundPositionX: x, filter: `brightness(${brightness})` } : undefined}
      onPointerDown={(e) => {
        from.current = e.clientX - x;
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => from.current != null && setX(e.clientX - from.current)}
      onPointerUp={() => (from.current = null)}
      onKeyDown={(e) => {
        if (e.key === "ArrowLeft") setX((v) => v + 30);
        if (e.key === "ArrowRight") setX((v) => v - 30);
      }}
    >
      {!image && <span className="small">No sky chosen</span>}
    </div>
  );
}
