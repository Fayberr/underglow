import { useCallback, useEffect, useRef, useState } from "react";
import { BookmarkPlus, Check, FileUp, FolderOpen, Gauge, Trash2, X } from "lucide-react";
import {
  api,
  inTauri,
  ug,
  type AcImportPreview,
  type BoostLook,
  type CustomBoostOp,
  type HudConfig,
  type ImportedBoostPack,
} from "../api";
import { Toggle } from "../components/ui";
import { pickFile, pickFolder } from "../files";
import { fmtBytes, hexRgb, plural, rgbHex } from "../lib";
import { useApp } from "../store";

const DEFAULT: HudConfig = {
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
};

const COLORS: { key: keyof Pick<BoostLook, "start_rgb" | "end_rgb" | "top_rgb" | "ring_rgb" | "disc_rgb">; label: string; detail: string }[] = [
  { key: "start_rgb", label: "Fill start", detail: "Color at low boost" },
  { key: "end_rgb", label: "Fill end", detail: "Color at the top of the fill (80 boost)" },
  { key: "top_rgb", label: "Full boost", detail: "The top segments above 80 boost" },
  { key: "ring_rgb", label: "Ring", detail: "The outline around the meter" },
  { key: "disc_rgb", label: "Background", detail: "The disc behind the number" },
];

/** Setups saved before the full boost color existed have none: it was the same as Fill end. */
const withTop = (c: HudConfig): HudConfig => (c.boost.top_rgb ? c : { ...c, boost: { ...c.boost, top_rgb: c.boost.end_rgb } });

function PresetChips({ presets, selected, onSelect }: { presets: HudConfig[]; selected: string; onSelect: (preset: HudConfig) => void }) {
  return (
    <div className="chips">
      {presets.map((p) => (
        <button key={p.preset_name} className="chip" aria-pressed={selected === p.preset_name} onClick={() => onSelect(withTop(p))}>
          <span className="chip-dot" style={{ background: `linear-gradient(135deg, ${rgbHex(p.boost.start_rgb)}, ${rgbHex(p.boost.end_rgb)})` }} aria-hidden />
          {p.preset_name}
        </button>
      ))}
    </div>
  );
}

export function BoostPage() {
  const { setup, updateSetup, editor, toast, confirm, setGlow, playButtons } = useApp();
  const current = setup.hud ? withTop(setup.hud) : null;
  const activeCustom = setup.customBoost ?? null;
  const builtInPresets = editor?.hudPresets.length ? editor.hudPresets : [DEFAULT];
  const [mode, setMode] = useState<"editor" | "pack">(activeCustom ? "pack" : "editor");
  const [cfg, setCfg] = useState<HudConfig>(withTop(current ?? builtInPresets[0]));
  const [amount, setAmount] = useState(72);
  const [saved, setSaved] = useState<HudConfig[] | null>(null);
  const [presetName, setPresetName] = useState<string | null>(null);
  const [savingPreset, setSavingPreset] = useState(false);

  // Imported AlphaConsole boost meter packs state
  const [packs, setPacks] = useState<ImportedBoostPack[] | null>(null);
  const [selPackId, setSelPackId] = useState<string | null>(activeCustom?.packId ?? null);
  const [selVariant, setSelVariant] = useState<number>(activeCustom?.variantIndex ?? 0);
  const [pendingPath, setPendingPath] = useState<string | null>(null);
  const [pendingPreview, setPendingPreview] = useState<AcImportPreview | null>(null);
  const [importingPack, setImportingPack] = useState(false);

  const b = cfg.boost;
  const changed = activeCustom !== null || JSON.stringify(cfg) !== JSON.stringify(current);
  const selectedSaved = saved?.find((p) => p.preset_name === cfg.preset_name);
  const canSavePreset = cfg.preset_name === "Custom" || selectedSaved !== undefined ||
    (editor !== null && !builtInPresets.some((p) => p.preset_name === cfg.preset_name));

  const loadPacks = useCallback(async () => {
    try {
      const list = await api.acBoostsList();
      setPacks(list);
      setSelPackId((prev) => prev && list.some((p) => p.id === prev) ? prev : (activeCustom?.packId ?? list[0]?.id ?? null));
    } catch (e) {
      setPacks([]);
      toast("bad", "Could not read imported boost meters", (e as Error).message);
    }
  }, [activeCustom?.packId, toast]);

  useEffect(() => {
    void loadPacks();
  }, [loadPacks]);

  const selPack = (packs ?? []).find((p) => p.id === selPackId) ?? null;
  const selVarObj = selPack?.variants.find((v) => v.index === selVariant) ?? selPack?.variants[0] ?? null;
  const packLabel = selPack && selVarObj
    ? (selPack.variants.length > 1 ? `${selPack.name} (${selVarObj.name})` : selPack.name)
    : "";
  const packChanged = !!(
    selPack &&
    selVarObj &&
    (activeCustom?.packId !== selPack.id || activeCustom?.variantIndex !== selVarObj.index)
  );

  async function pickBoostSource(kind: "zip" | "folder") {
    const path =
      kind === "zip"
        ? await pickFile("Choose an AlphaConsole boost meter pack", [{ name: "Boost meter zip", extensions: ["zip"] }])
        : await pickFolder("Choose an AlphaConsole boost meter folder");
    if (!path) {
      if (!inTauri) toast("info", "Files open in the desktop app");
      return;
    }
    try {
      const preview = await api.acImportInspect(path);
      if (preview.kind !== "boost_meter") {
        toast("bad", "Not a boost meter pack", "That looks like a custom 3D car pack. Import it on the Packs page.");
        return;
      }
      setPendingPath(path);
      setPendingPreview(preview);
    } catch (e) {
      toast("bad", "That pack could not be read", (e as Error).message);
    }
  }

  async function confirmBoostImport() {
    if (!pendingPath) return;
    setImportingPack(true);
    try {
      const added = await api.acBoostImport(pendingPath);
      setPendingPath(null);
      setPendingPreview(null);
      await loadPacks();
      setSelPackId(added.id);
      setSelVariant(added.variants[0]?.index ?? 0);
      toast("ok", `${added.name} imported`, "Pick a variant and add it to your setup.");
    } catch (e) {
      toast("bad", "Import failed", (e as Error).message);
    } finally {
      setImportingPack(false);
    }
  }

  async function deleteBoostPack(pack: ImportedBoostPack) {
    const ok = await confirm({
      title: `Delete ${pack.name}?`,
      body: <p>Removes the imported boost meter pack from Underglow's library and your setup.</p>,
      confirm: "Delete pack",
      danger: true,
    });
    if (!ok) return;
    try {
      await api.acBoostDelete(pack.id);
      if (activeCustom?.packId === pack.id) {
        updateSetup((s) => ({ ...s, customBoost: null }));
      }
      await loadPacks();
    } catch (e) {
      toast("bad", `Could not delete ${pack.name}`, (e as Error).message);
    }
  }

  useEffect(() => {
    let active = true;
    api.boostPresets().then(
      (presets) => { if (active) setSaved(presets); },
      (error: Error) => {
        if (!active) return;
        setSaved([]);
        toast("bad", "Could not read boost presets", error.message);
      },
    );
    return () => { active = false; };
  }, [toast]);

  useEffect(() => {
    setGlow(rgbHex(b.end_rgb));
  }, [b.end_rgb, setGlow]);
  useEffect(() => () => setGlow(null), [setGlow]);

  const set = (patch: Partial<BoostLook>) => setCfg((c) => ({ preset_name: "Custom", boost: { ...c.boost, ...patch } }));

  function selectPreset(preset: HudConfig) {
    setCfg(preset);
    setPresetName(null);
  }

  async function savePreset(name: string) {
    setSavingPreset(true);
    try {
      setSaved(await api.boostPresetSave({ ...cfg, preset_name: name }));
      setPresetName(null);
      toast("ok", `Saved ${name} to boost presets`);
    } catch (e) {
      toast("bad", "Could not save boost preset", (e as Error).message);
    } finally {
      setSavingPreset(false);
    }
  }

  async function deletePreset(name: string) {
    const ok = await confirm({ title: `Delete ${name}?`, body: null, confirm: "Delete preset", danger: true });
    if (!ok) return;
    setSavingPreset(true);
    try {
      setSaved(await api.boostPresetDelete(name));
      toast("ok", `Deleted ${name} from boost presets`);
    } catch (e) {
      toast("bad", "Could not delete boost preset", (e as Error).message);
    } finally {
      setSavingPreset(false);
    }
  }

  return (
    <div className="page">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Boost meter</h1>
            <p className="lede">
              {mode === "editor"
                ? "Recolor the boost meter in the corner of your screen. Start from a preset or set every color yourself."
                : "Import a local AlphaConsole boost meter pack (.zip or folder) and inject its artwork straight into the HUD."}
            </p>
          </div>
        </div>
        <div className="ac-tabs" role="tablist" aria-label="Boost meter source">
          <button role="tab" className="chip" aria-selected={mode === "editor"} aria-pressed={mode === "editor"} onClick={() => setMode("editor")}>
            Editor
          </button>
          <button role="tab" className="chip" aria-selected={mode === "pack"} aria-pressed={mode === "pack"} onClick={() => setMode("pack")}>
            <Gauge size={13} /> Imported pack
            {activeCustom && <span className="small">· active</span>}
          </button>
        </div>
        {mode === "editor" ? (
        <div className="scroll">
          <div className="section">
            <h2 className="section-title">Presets</h2>
            <PresetChips presets={builtInPresets} selected={cfg.preset_name} onSelect={selectPreset} />
          </div>
          {!!saved?.length && (
            <div className="section boost-saved-presets">
              <h2 className="section-title">Saved presets</h2>
              <PresetChips presets={saved} selected={cfg.preset_name} onSelect={selectPreset} />
            </div>
          )}
          <div className="boost-form">
            <div className="section">
              <h2 className="section-title">Colors</h2>
              {COLORS.map((c) => {
                const rgb = (c.key === "top_rgb" ? b.top_rgb : b[c.key]) ?? b.end_rgb;
                return (
                <label className="color-row" key={c.key}>
                  <span className="toggle-text">
                    <b>{c.label}</b>
                    <span className="small">{c.detail}</span>
                  </span>
                  <span className="row" style={{ gap: 8 }}>
                    <span className="small num">{rgbHex(rgb).toUpperCase()}</span>
                    <input type="color" className="color-input" value={rgbHex(rgb)} onChange={(e) => set({ [c.key]: hexRgb(e.target.value) })} />
                  </span>
                </label>
                );
              })}
              <label className="stack" style={{ gap: 6 }}>
                <span className="row">
                  <b className="grow" style={{ fontSize: 13, fontWeight: 600 }}>Background opacity</b>
                  <span className="small num">{Math.round(b.disc_opacity * 100)}%</span>
                </span>
                <input type="range" className="slider" min={0} max={100} value={Math.round(b.disc_opacity * 100)} onChange={(e) => set({ disc_opacity: Number(e.target.value) / 100 })} />
              </label>
            </div>
            <div className="section">
              <h2 className="section-title">Details</h2>
              <Toggle checked={b.stripes} onChange={(v) => set({ stripes: v })} title="Stripes" detail="Diagonal lines across the fill" />
              <Toggle checked={b.shadow} onChange={(v) => set({ shadow: v })} title="Shadow" detail="A soft shadow so the meter stands out on bright maps" />
              <Toggle checked={b.snow} onChange={(v) => set({ snow: v })} title="Snow" detail="Small flakes over the meter" />
            </div>
          </div>
        </div>
        ) : (
        <div className="scroll">
          <div className="stack" style={{ gap: 14 }}>
            <div className="row" style={{ gap: 8 }}>
              <button className="btn sm" onClick={() => void pickBoostSource("zip")}>
                <FileUp size={14} /> Import from zip
              </button>
              <button className="btn sm ghost" onClick={() => void pickBoostSource("folder")}>
                <FolderOpen size={14} /> Import folder
              </button>
            </div>

            {pendingPreview && (
              <div className="panel ac-preview-card">
                <div className="ac-preview-head">
                  <div className="ac-preview-thumb">
                    {pendingPreview.previewPngB64 ? (
                      <img src={`data:image/png;base64,${pendingPreview.previewPngB64}`} alt="" />
                    ) : (
                      <div className="ph"><Gauge size={24} strokeWidth={1.5} /></div>
                    )}
                  </div>
                  <div className="grow stack" style={{ gap: 4 }}>
                    <span className="small ac-kind-label">Boost meter pack detected</span>
                    <h3 className="card-title">{pendingPreview.name}</h3>
                    <span className="small">
                      {pendingPreview.author ? `By ${pendingPreview.author} · ` : ""}
                      {plural(pendingPreview.boostVariants.length, "variant")} · {fmtBytes(pendingPreview.totalBytes)}
                    </span>
                    <div className="small ac-meta-line">
                      {pendingPreview.boostVariants.slice(0, 6).map((v) => `${v.name} (${v.parts.join("/")})`).join(", ")}
                      {pendingPreview.boostVariants.length > 6 ? ` +${pendingPreview.boostVariants.length - 6} more` : ""}
                    </div>
                  </div>
                </div>
                {pendingPreview.compatibilityNotes.length > 0 && (
                  <ul className="ac-notes small">
                    {pendingPreview.compatibilityNotes.map((n, i) => <li key={i}>{n}</li>)}
                  </ul>
                )}
                <div className="row" style={{ gap: 8 }}>
                  <button className="btn primary sm" disabled={importingPack} onClick={() => void confirmBoostImport()}>
                    <Check size={14} /> {importingPack ? "Importing..." : "Import boost meter"}
                  </button>
                  <button className="btn ghost sm" disabled={importingPack} onClick={() => { setPendingPath(null); setPendingPreview(null); }}>
                    <X size={14} /> Cancel
                  </button>
                </div>
              </div>
            )}

            {packs == null ? (
              <p className="small">Reading imported boost meters</p>
            ) : packs.length ? (
              <div className="stack" style={{ gap: 14 }}>
                <div className="cards">
                  {packs.map((pack) => {
                    const isSel = pack.id === selPack?.id;
                    const isActive = activeCustom?.packId === pack.id;
                    return (
                      <article
                        key={pack.id}
                        className={`card ac-selectable ${isSel ? "selected" : ""}`}
                        onClick={() => {
                          setSelPackId(pack.id);
                          setSelVariant(pack.variants[0]?.index ?? 0);
                        }}
                      >
                        <div className="card-art">
                          <ImportedBoostThumb src={pack.hasPreview ? ug("acboostprev", pack.id) : null} />
                        </div>
                        <div className="card-body">
                          <h3 className="card-title">{pack.name}</h3>
                          <span className="small">
                            {plural(pack.variants.length, "variant")} · {fmtBytes(pack.totalBytes)}
                            {isActive ? " · in setup" : ""}
                          </span>
                          <div className="card-foot">
                            <span className="small grow">{pack.variants[0]?.parts.join(", ")}</span>
                            <button
                              className="btn sm ghost icon"
                              aria-label={`Delete ${pack.name}`}
                              title="Delete pack"
                              onClick={(e) => {
                                e.stopPropagation();
                                void deleteBoostPack(pack);
                              }}
                            >
                              <Trash2 size={14} />
                            </button>
                          </div>
                        </div>
                      </article>
                    );
                  })}
                </div>
                {selPack && selPack.variants.length > 1 && (
                  <div className="section">
                    <h2 className="section-title">Variant</h2>
                    <div className="chips">
                      {selPack.variants.map((v) => (
                        <button
                          key={v.index}
                          className="chip"
                          aria-pressed={selVarObj?.index === v.index}
                          onClick={() => setSelVariant(v.index)}
                        >
                          {v.name}
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            ) : (
              <div className="empty">
                <b>No boost meter packs imported</b>
                <span>Import an AlphaConsole boost meter .zip or folder to use custom PNG layers.</span>
              </div>
            )}
          </div>
        </div>
        )}
      </section>
      <aside className="inspector" aria-label="Boost meter preview">
        {mode === "pack" && selPack && selVarObj ? (
          <>
            <div className="stage" style={{ aspectRatio: "1" }}>
              <ImportedPackMeter id={selPack.id} variantIndex={selVarObj.index} amount={amount} />
            </div>
            <label className="stack" style={{ gap: 6 }}>
              <span className="row">
                <b className="grow" style={{ fontSize: 13, fontWeight: 600 }}>Preview boost amount</b>
                <span className="small num">{amount}</span>
              </span>
              <input type="range" className="slider" min={0} max={100} value={amount} onChange={(e) => setAmount(Number(e.target.value))} />
            </label>
            <div className="section" style={{ gap: 6 }}>
              <h2 className="item-name">{packLabel}</h2>
              <span className="small">
                {selVarObj.parts.join(", ")}
                {selVarObj.dimensions ? ` · ${selVarObj.dimensions[0]}×${selVarObj.dimensions[1]}` : ""}
              </span>
              <span className="small">{packChanged ? "Preview" : "In your setup"}</span>
            </div>
            <div className="row">
              <button
                className="btn primary grow"
                disabled={!packChanged}
                onClick={() => {
                  const op: CustomBoostOp = { packId: selPack.id, variantIndex: selVarObj.index, name: packLabel };
                  updateSetup((s) => ({ ...s, hud: null, customBoost: op }));
                  toast("ok", activeCustom ? "Boost meter updated" : "Boost meter added", `You will see it after ${playButtons}.`);
                }}
              >
                {activeCustom ? "Update boost meter" : "Add to setup"}
              </button>
              {activeCustom && (
                <button className="btn icon danger" aria-label="Remove boost meter" title="Remove boost meter" onClick={() => updateSetup((s) => ({ ...s, customBoost: null }))}>
                  <Trash2 size={15} />
                </button>
              )}
            </div>
          </>
        ) : (
        <>
        <div className="stage" style={{ ["--rc" as string]: rgbHex(b.end_rgb), aspectRatio: "1" }}>
          <GameMeter look={b} amount={amount} />
        </div>
        <label className="stack" style={{ gap: 6 }}>
          <span className="row">
            <b className="grow" style={{ fontSize: 13, fontWeight: 600 }}>Preview boost amount</b>
            <span className="small num">{amount}</span>
          </span>
          <input type="range" className="slider" min={0} max={100} value={amount} onChange={(e) => setAmount(Number(e.target.value))} />
        </label>
        <div className="section" style={{ gap: 6 }}>
          <h2 className="item-name">{cfg.preset_name}</h2>
          <span className="small">{changed ? "Preview" : "In your setup"}</span>
        </div>
        <div className="stack">
          <div className="row">
            <button
              className="btn primary grow"
              disabled={!changed}
              onClick={() => {
                updateSetup((s) => ({ ...s, hud: cfg, customBoost: null }));
                toast("ok", current ? "Boost meter updated" : "Boost meter added", `You will see it after ${playButtons}.`);
              }}
            >
              {current ? "Update boost meter" : "Add to setup"}
            </button>
            {(current || activeCustom) && (
              <button className="btn icon danger" aria-label="Remove boost meter" title="Remove boost meter" onClick={() => updateSetup((s) => ({ ...s, hud: null, customBoost: null }))}>
                <Trash2 size={15} />
              </button>
            )}
          </div>
          {canSavePreset && (presetName === null ? (
            <div className="row">
              <button className="btn grow" disabled={saved === null || savingPreset} onClick={() => setPresetName("")}>
                <BookmarkPlus size={15} /> Save as preset
              </button>
              {selectedSaved && (
                <button className="btn ghost danger" disabled={savingPreset} aria-label={`Delete preset ${selectedSaved.preset_name}`} onClick={() => void deletePreset(selectedSaved.preset_name)}>
                  Delete preset
                </button>
              )}
            </div>
          ) : (
            <form className="row" onSubmit={(e) => {
              e.preventDefault();
              const name = presetName.trim();
              if (!savingPreset && name) void savePreset(name);
            }}>
              <input className="input grow" aria-label="Preset name" placeholder="Preset name" value={presetName} onChange={(e) => setPresetName(e.target.value)} maxLength={48} disabled={savingPreset} autoFocus />
              <button className="btn" type="button" disabled={savingPreset} onClick={() => setPresetName(null)}>Cancel</button>
              <button className="btn primary" type="submit" disabled={savingPreset || !presetName.trim()}>Save</button>
            </form>
          ))}
        </div>
        </>
        )}
      </aside>
    </div>
  );
}

/** The meter drawn from the game's own pieces in this look. Falls back to the drawn one without game files. */
function GameMeter({ look, amount }: { look: BoostLook; amount: number }) {
  const [url, setUrl] = useState<string | null>(null);
  const [failed, setFailed] = useState(!inTauri);
  const shown = useRef<string | null>(null);
  const key = JSON.stringify(look);
  useEffect(() => {
    if (!inTauri) return;
    let gone = false;
    // Wait for a pause in slider moves, then ask once.
    const t = setTimeout(() => {
      api.boostPreview(JSON.parse(key) as BoostLook, amount).then(
        (png) => {
          if (gone) return;
          if (shown.current) URL.revokeObjectURL(shown.current);
          shown.current = URL.createObjectURL(new Blob([png], { type: "image/png" }));
          setUrl(shown.current);
          setFailed(false);
        },
        () => !gone && setFailed(true),
      );
    }, 90);
    return () => {
      gone = true;
      clearTimeout(t);
    };
  }, [key, amount]);
  useEffect(() => () => {
    if (shown.current) URL.revokeObjectURL(shown.current);
  }, []);
  if (failed) return <BoostMeter look={look} amount={amount} />;
  if (!url) return null;
  return (
    <div className="game-meter" role="img" aria-label={`Boost meter at ${amount}, as the game draws it`}>
      <img src={url} alt="" draggable={false} />
      <span className="game-meter-num num">{amount}</span>
    </div>
  );
}

/**
 * The meter drawn without game files (browser preview, or a game folder that was not found). It follows the layout of the
 * in-game meter, measured from the game's own pictures: a ring of bars that starts at the bottom and runs clockwise to the
 * upper right, bars that grow outward as the boost fills (the top bars above 80 are the biggest), a thin outline on the inner
 * edge with ticks at 50, 80 and 100, and the number in the middle of the disc.
 */
const METER = { centre: 110, inner: 69, outerLow: 74, outerHigh: 97, start: 90, sweep: 225, bars: 48, topAt: 0.8 };

function meterPoint(deg: number, r: number): [number, number] {
  const a = (deg * Math.PI) / 180;
  return [METER.centre + r * Math.cos(a), METER.centre + r * Math.sin(a)];
}

/** The outer edge of the bars at a point `p` (0 to 1) along the ring. */
function meterOuter(p: number) {
  return METER.outerLow + ((METER.outerHigh - METER.outerLow) * Math.min(p, METER.topAt)) / METER.topAt;
}

function meterMix(a: [number, number, number], b: [number, number, number], u: number) {
  return rgbHex(a.map((v, i) => Math.round(v + (b[i] - v) * u)) as [number, number, number]);
}

const MeterNum = (n: number) => n.toFixed(2);

/** A close match of the in-game boost meter, drawn live from the settings. */
export function BoostMeter({ look, amount }: { look: BoostLook; amount: number }) {
  const id = "bm";
  const { centre: c, inner, start, sweep, bars, topAt } = METER;
  const topColor = look.top_rgb ?? look.end_rgb;
  const ring = rgbHex(look.ring_rgb);
  const reach = start + (sweep * Math.max(0, Math.min(100, amount))) / 100;
  const [wx0, wy0] = meterPoint(start, 130);
  const [wx1, wy1] = meterPoint(reach, 130);
  const wedge = amount <= 0 ? "M0 0" : `M${c} ${c} L${MeterNum(wx0)} ${MeterNum(wy0)} A130 130 0 ${reach - start > 180 ? 1 : 0} 1 ${MeterNum(wx1)} ${MeterNum(wy1)} Z`;
  const gap = 0.2;
  const bar = (i: number) => {
    const a0 = start + (sweep * (i + gap / 2)) / bars;
    const a1 = start + (sweep * (i + 1 - gap / 2)) / bars;
    const ro = meterOuter((i + 0.5) / bars);
    const [x0, y0] = meterPoint(a0, inner);
    const [x1, y1] = meterPoint(a0, ro);
    const [x2, y2] = meterPoint(a1, ro);
    const [x3, y3] = meterPoint(a1, inner);
    return `M${MeterNum(x0)} ${MeterNum(y0)}L${MeterNum(x1)} ${MeterNum(y1)}L${MeterNum(x2)} ${MeterNum(y2)}L${MeterNum(x3)} ${MeterNum(y3)}Z`;
  };
  const barColor = (i: number) => {
    const p = (i + 0.5) / bars;
    return p > topAt ? rgbHex(topColor) : meterMix(look.start_rgb, look.end_rgb, p / topAt);
  };
  const arcAt = (r: number) => {
    const [ax, ay] = meterPoint(start, r);
    const [bx, by] = meterPoint(start + sweep, r);
    return `M${MeterNum(ax)} ${MeterNum(ay)}A${r} ${r} 0 1 1 ${MeterNum(bx)} ${MeterNum(by)}`;
  };
  // Ticks across the bars at 50, 80 and 100 boost.
  const ticks = [0.4, topAt, 1].map((p) => {
    const a = start + sweep * p;
    const [x0, y0] = meterPoint(a, inner - 2);
    const [x1, y1] = meterPoint(a, meterOuter(p) + 2);
    return `M${MeterNum(x0)} ${MeterNum(y0)}L${MeterNum(x1)} ${MeterNum(y1)}`;
  });
  const outline = [arcAt(inner - 1), ...ticks].join("");
  const flakes = Array.from({ length: 46 }, (_, i) => {
    const ang = i * 137.5 * (Math.PI / 180);
    const rad = 14 + ((i * 37) % 84);
    return { x: c + rad * Math.cos(ang), y: c + rad * Math.sin(ang), r: 0.6 + ((i * 13) % 10) / 6, o: 0.35 + ((i * 7) % 6) / 10 };
  });
  const allBars = Array.from({ length: bars }, (_, i) => i);
  return (
    <svg viewBox="0 0 220 220" className="boost-stage" role="img" aria-label={`Boost meter at ${amount}`} style={{ position: "relative", zIndex: 1 }}>
      <defs>
        <radialGradient id={`${id}-disc`} cx="50%" cy="50%" r="50%">
          <stop offset="0" stopColor={rgbHex(look.disc_rgb)} stopOpacity={look.disc_opacity} />
          <stop offset="0.6" stopColor={rgbHex(look.disc_rgb)} stopOpacity={look.disc_opacity} />
          <stop offset="0.93" stopColor={rgbHex(look.disc_rgb)} stopOpacity="0" />
        </radialGradient>
        <pattern id={`${id}-stripes`} width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(-62)">
          <rect width="2.2" height="6" fill="#fff" fillOpacity="0.2" />
        </pattern>
        <clipPath id={`${id}-reach`}>
          <path d={wedge} />
        </clipPath>
        <filter id={`${id}-glow`} x="-20%" y="-20%" width="140%" height="140%">
          <feGaussianBlur stdDeviation="3.2" />
        </filter>
        <filter id={`${id}-shadow`} x="-30%" y="-30%" width="160%" height="160%">
          <feDropShadow dx="0" dy="3" stdDeviation="4" floodColor="#000" floodOpacity="0.7" />
        </filter>
      </defs>
      <g filter={look.shadow ? `url(#${id}-shadow)` : undefined}>
        <circle cx={c} cy={c} r="102" fill={`url(#${id}-disc)`} />
        <path d={outline} fill="none" stroke={ring} strokeOpacity="0.4" strokeWidth="1.3" strokeLinejoin="round" />
        <g clipPath={`url(#${id}-reach)`}>
          <g filter={`url(#${id}-glow)`} opacity="0.75">
            {allBars.map((i) => (
              <path key={i} d={bar(i)} fill={barColor(i)} />
            ))}
          </g>
          {allBars.map((i) => (
            <path key={i} d={bar(i)} fill={barColor(i)} fillOpacity="0.92" />
          ))}
          {look.stripes && allBars.map((i) => <path key={`s${i}`} d={bar(i)} fill={`url(#${id}-stripes)`} />)}
          <path d={outline} fill="none" stroke={ring} strokeWidth="1.3" strokeLinejoin="round" />
        </g>
      </g>
      {look.snow &&
        flakes.map((f, i) => <circle key={i} cx={f.x} cy={f.y} r={f.r} fill="#fff" fillOpacity={f.o} />)}
      <text x={c} y={c} textAnchor="middle" dominantBaseline="central" fontSize="42" fontWeight="800" fill="#fff" style={{ fontStretch: "125%", fontVariantNumeric: "tabular-nums" }}>
        {amount}
      </text>
    </svg>
  );
}

function ImportedBoostThumb({ src }: { src: string | null }) {
  const [failed, setFailed] = useState(false);
  if (!src || failed)
    return (
      <div className="ph">
        <Gauge size={22} strokeWidth={1.5} />
      </div>
    );
  return <img src={src} alt="" loading="lazy" onError={() => setFailed(true)} />;
}

function ImportedPackMeter({ id, variantIndex, amount }: { id: string; variantIndex: number; amount: number }) {
  const [url, setUrl] = useState<string | null>(null);
  const [failed, setFailed] = useState(!inTauri);
  const shown = useRef<string | null>(null);
  useEffect(() => {
    if (!inTauri) return;
    let gone = false;
    const t = setTimeout(() => {
      api.acBoostPreview(id, variantIndex, amount).then(
        (png) => {
          if (gone) return;
          if (shown.current) URL.revokeObjectURL(shown.current);
          shown.current = URL.createObjectURL(new Blob([png], { type: "image/png" }));
          setUrl(shown.current);
          setFailed(false);
        },
        () => !gone && setFailed(true),
      );
    }, 60);
    return () => {
      gone = true;
      clearTimeout(t);
    };
  }, [id, variantIndex, amount]);
  useEffect(() => () => {
    if (shown.current) URL.revokeObjectURL(shown.current);
  }, []);
  if (failed || !url) {
    return (
      <div className="game-meter" role="img" aria-label={`Imported boost meter preview at ${amount}`}>
        <div className="ph"><Gauge size={42} strokeWidth={1.5} /></div>
        <span className="game-meter-num num">{amount}</span>
      </div>
    );
  }
  return (
    <div className="game-meter" role="img" aria-label={`Imported boost meter at ${amount}`}>
      <img src={url} alt="" draggable={false} />
      <span className="game-meter-num num">{amount}</span>
    </div>
  );
}
