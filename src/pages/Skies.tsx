import { useEffect, useRef, useState } from "react";
import { ImagePlus, Trash2 } from "lucide-react";
import { ALL_ARENAS, api, ug, type Arena, type SkyOp } from "../api";
import { useImageImport } from "../components/useImageImport";
import { Toggle } from "../components/ui";
import { useApp } from "../store";

const NO_SKY = { image: "", brightness: 1, hideClouds: false };

export function SkiesPage() {
  const { setup, updateSetup, editor, toast, playButtons } = useApp();
  const [arenas, setArenas] = useState<Arena[] | null>(null);
  const [arena, setArena] = useState(ALL_ARENAS);
  const current = setup.skies.find((s) => s.arena === arena) ?? null;
  const [draft, setDraft] = useState<Omit<SkyOp, "arena">>(current ?? NO_SKY);
  const [look, setLook] = useState<string | null>(null);
  const { working, run, importImage } = useImageImport((image) => setDraft((d) => ({ ...d, image })));

  useEffect(() => {
    api
      .skyArenas()
      .then(setArenas)
      .catch((e) => {
        setArenas([]);
        toast("bad", "Could not list your arenas", (e as Error).message);
      });
  }, [toast]);

  const nameOf = (file: string) => (file === ALL_ARENAS ? "Every arena" : arenas?.find((a) => a.file === file)?.name ?? file);
  const choose = (file: string) => {
    setArena(file);
    setLook(null);
    const own = setup.skies.find((s) => s.arena === file);
    // Keep the picture being tried out when moving to an arena that has no sky yet.
    setDraft((d) => (own ? { image: own.image, brightness: own.brightness, hideClouds: own.hideClouds } : d));
  };
  const changed = !current || current.image !== draft.image || current.brightness !== draft.brightness || current.hideClouds !== draft.hideClouds;
  const remove = (file: string) => updateSetup((s) => ({ ...s, skies: s.skies.filter((x) => x.arena !== file) }));

  return (
    <div className="page">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Skies</h1>
            <p className="lede">Hang a new sky over an arena. One sky can cover them all, and any arena can have its own.</p>
          </div>
        </div>
        <div className="scroll">
          <div className="section">
            <h2 className="section-title">Arena</h2>
            <div className="chips">
              {[{ file: ALL_ARENAS, name: "Every arena" }, ...(arenas ?? [])].map((a) => (
                <button key={a.file} className="chip text" aria-pressed={arena === a.file} onClick={() => choose(a.file)}>
                  {setup.skies.some((s) => s.arena === a.file) && <span className="dot ok" aria-label="has a sky" />}
                  {a.name}
                </button>
              ))}
            </div>
            {arenas && !arenas.length && <p className="small" style={{ margin: 0 }}>No arenas found in your game folder.</p>}
          </div>
          <div className="section" style={{ marginTop: 26 }}>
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
                  void importImage("Choose a 360 degree picture");
                }}
              >
                <ImagePlus size={15} />
                Import your own
              </button>
              <span className="small">A 360 degree picture, twice as wide as it is tall, wraps around cleanly.</span>
            </div>
          </div>
          <div className="section" style={{ marginTop: 26 }}>
            <h2 className="section-title">In the arena</h2>
            <Toggle
              checked={setup.hideDemolitions ?? false}
              onChange={(v) => {
                updateSetup((s) => ({ ...s, hideDemolitions: v }));
                toast("ok", v ? "Demolition explosions off" : "Demolition explosions back on", `You will see it after ${playButtons}.`);
              }}
              title="Hide demolition explosions"
              detail="No fire and smoke where a car is demolished. The car still blows up and respawns as usual, so you can always tell what happened."
            />
          </div>
        </div>
      </section>
      <aside className="inspector" aria-label="Sky preview">
        <Panorama image={draft.image ? ug("asset", draft.image) : null} brightness={draft.brightness} />
        <div className="section" style={{ gap: 6 }}>
          <h2 className="item-name">{nameOf(arena)}</h2>
          <span className="small">{working ?? (current ? "In your setup" : draft.image ? "Not in your setup yet" : "Choose a sky on the left")}</span>
        </div>
        <label className="stack" style={{ gap: 6 }}>
          <span className="row">
            <b className="grow" style={{ fontSize: 13, fontWeight: 600 }}>Brightness</b>
            <span className="small num">{Math.round(draft.brightness * 100)}%</span>
          </span>
          <input type="range" className="slider" min={20} max={250} step={5} value={Math.round(draft.brightness * 100)} onChange={(e) => setDraft((d) => ({ ...d, brightness: Number(e.target.value) / 100 }))} />
        </label>
        <Toggle checked={draft.hideClouds} onChange={(v) => setDraft((d) => ({ ...d, hideClouds: v }))} title="Hide clouds and haze" detail="Shows more of your picture on cloudy arenas." />
        <div className="row">
          <button
            className="btn primary grow"
            disabled={!draft.image || !changed}
            onClick={() => {
              updateSetup((s) => ({ ...s, skies: [...s.skies.filter((x) => x.arena !== arena), { arena, ...draft }] }));
              toast("ok", current ? "Sky updated" : "Sky added", `You will see it after ${playButtons}.`);
            }}
          >
            {current ? "Update sky" : "Add to setup"}
          </button>
          {current && (
            <button className="btn icon danger" aria-label="Remove sky" title="Remove sky" onClick={() => remove(arena)}>
              <Trash2 size={15} />
            </button>
          )}
        </div>
        {!!setup.skies.length && (
          <>
            <hr className="hr" />
            <div className="section">
              <h3 className="section-title">In your setup</h3>
              <div className="table">
                {setup.skies.map((s) => (
                  <div className="list-row" key={s.arena}>
                    <img src={ug("asset", s.image)} alt="" style={{ objectFit: "cover" }} />
                    <button className="grow plain" onClick={() => choose(s.arena)}>
                      <b>{nameOf(s.arena)}</b>
                    </button>
                    <button className="btn ghost sm icon" aria-label="Remove sky" title="Remove sky" onClick={() => remove(s.arena)}>
                      <Trash2 size={14} />
                    </button>
                  </div>
                ))}
              </div>
            </div>
          </>
        )}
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
