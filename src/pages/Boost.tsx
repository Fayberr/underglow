import { useEffect, useRef, useState } from "react";
import { BookmarkPlus, Trash2 } from "lucide-react";
import { api, inTauri, type BoostLook, type HudConfig } from "../api";
import { Toggle } from "../components/ui";
import { hexRgb, rgbHex } from "../lib";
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
  const builtInPresets = editor?.hudPresets.length ? editor.hudPresets : [DEFAULT];
  const [cfg, setCfg] = useState<HudConfig>(withTop(current ?? builtInPresets[0]));
  const [amount, setAmount] = useState(72);
  const [saved, setSaved] = useState<HudConfig[] | null>(null);
  const [presetName, setPresetName] = useState<string | null>(null);
  const [savingPreset, setSavingPreset] = useState(false);
  const b = cfg.boost;
  const changed = JSON.stringify(cfg) !== JSON.stringify(current);
  const selectedSaved = saved?.find((p) => p.preset_name === cfg.preset_name);
  const canSavePreset = cfg.preset_name === "Custom" || selectedSaved !== undefined ||
    (editor !== null && !builtInPresets.some((p) => p.preset_name === cfg.preset_name));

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
            <p className="lede">Recolor the boost meter in the corner of your screen. Start from a preset or set every color yourself.</p>
          </div>
        </div>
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
      </section>
      <aside className="inspector" aria-label="Boost meter preview">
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
                updateSetup((s) => ({ ...s, hud: cfg }));
                toast("ok", current ? "Boost meter updated" : "Boost meter added", `You will see it after ${playButtons}.`);
              }}
            >
              {current ? "Update boost meter" : "Add to setup"}
            </button>
            {current && (
              <button className="btn icon danger" aria-label="Remove boost meter" title="Remove boost meter" onClick={() => updateSetup((s) => ({ ...s, hud: null }))}>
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

/** A close match of the in-game boost meter, drawn live from the settings. */
export function BoostMeter({ look, amount }: { look: BoostLook; amount: number }) {
  const r = 78;
  const sweep = 270;
  const start = 135;
  const c = 2 * Math.PI * r;
  const arc = (c * sweep) / 360;
  const filled = (arc * amount) / 100;
  const mainFilled = Math.min(filled, arc * 0.8);
  const topFilled = Math.max(0, filled - arc * 0.8);
  const topColor = look.top_rgb ?? look.end_rgb;
  const id = "bm";
  return (
    <svg viewBox="0 0 220 220" className="boost-stage" role="img" aria-label={`Boost meter at ${amount}`} style={{ position: "relative", zIndex: 1 }}>
      <defs>
        <linearGradient id={`${id}-fill`} x1="0" y1="1" x2="1" y2="0">
          <stop offset="0" stopColor={rgbHex(look.start_rgb)} />
          <stop offset="1" stopColor={rgbHex(look.end_rgb)} />
        </linearGradient>
        <pattern id={`${id}-stripes`} width="8" height="8" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
          <rect width="3" height="8" fill="rgba(0,0,0,0.22)" />
        </pattern>
        <filter id={`${id}-shadow`} x="-30%" y="-30%" width="160%" height="160%">
          <feDropShadow dx="0" dy="3" stdDeviation="5" floodColor="#000" floodOpacity="0.75" />
        </filter>
      </defs>
      <g filter={look.shadow ? `url(#${id}-shadow)` : undefined}>
        <circle cx="110" cy="110" r="66" fill={rgbHex(look.disc_rgb)} fillOpacity={look.disc_opacity} />
        <circle cx="110" cy="110" r={r} fill="none" stroke={rgbHex(look.ring_rgb)} strokeOpacity="0.35" strokeWidth="18" strokeDasharray={`${arc} ${c}`} transform={`rotate(${start} 110 110)`} />
        <circle
          cx="110"
          cy="110"
          r={r}
          fill="none"
          stroke={`url(#${id}-fill)`}
          strokeWidth="14"
          strokeDasharray={`${mainFilled} ${c}`}
          transform={`rotate(${start} 110 110)`}
          style={{ transition: "stroke-dasharray 220ms var(--ease)" }}
        />
        <circle
          cx="110"
          cy="110"
          r={r}
          fill="none"
          stroke={rgbHex(topColor)}
          strokeWidth="14"
          strokeDasharray={`${topFilled} ${c}`}
          strokeDashoffset={-arc * 0.8}
          transform={`rotate(${start} 110 110)`}
          style={{ transition: "stroke-dasharray 220ms var(--ease)" }}
        />
        {look.stripes && (
          <circle cx="110" cy="110" r={r} fill="none" stroke={`url(#${id}-stripes)`} strokeWidth="14" strokeDasharray={`${filled} ${c}`} transform={`rotate(${start} 110 110)`} />
        )}
        <circle cx="110" cy="110" r={r + 10} fill="none" stroke={rgbHex(look.ring_rgb)} strokeWidth="1.5" strokeDasharray={`${(2 * Math.PI * (r + 10) * sweep) / 360} 999`} transform={`rotate(${start} 110 110)`} />
        <text x="110" y="122" textAnchor="middle" fontSize="42" fontWeight="800" fill="#fff" style={{ fontStretch: "125%", fontVariantNumeric: "tabular-nums" }}>
          {amount}
        </text>
        <text x="110" y="146" textAnchor="middle" fontSize="11" fontWeight="650" fill="#fff" fillOpacity="0.7" style={{ fontStretch: "125%" }}>
          Boost
        </text>
      </g>
      {look.snow &&
        [
          [52, 60], [160, 48], [180, 120], [66, 150], [130, 176], [96, 40], [40, 108], [172, 170],
        ].map(([x, y], i) => <circle key={i} cx={x} cy={y} r={i % 3 ? 1.8 : 2.6} fill="#fff" fillOpacity="0.85" />)}
    </svg>
  );
}
