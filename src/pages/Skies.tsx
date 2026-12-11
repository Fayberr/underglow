import { useRef, useState } from "react";
import { ImagePlus, Trash2 } from "lucide-react";
import { ALL_ARENAS, api, ug, type SkyOp } from "../api";
import { useImageImport } from "../components/useImageImport";
import { Toggle } from "../components/ui";
import { useApp } from "../store";

const NO_SKY = { image: "", brightness: 1, hideClouds: false };

export function SkiesPage() {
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
