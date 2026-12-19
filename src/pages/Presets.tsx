import { useCallback, useEffect, useState } from "react";
import { Bookmark, Copy, FileDown, FileUp, Share2, Trash2 } from "lucide-react";
import { api, inTauri, ug, type PresetSummary } from "../api";
import { Notice } from "../components/ui";
import { pickFile, saveFile } from "../files";
import { ago, plural, setupSummary } from "../lib";
import { useApp } from "../store";

const PRESET_FILTER = { name: "Underglow preset", extensions: ["ugpreset"] };

function describe(p: PresetSummary): string {
  const parts: string[] = [];
  if (p.swaps) parts.push(plural(p.swaps, "swap"));
  if (p.customCars) parts.push(plural(p.customCars, "custom car"));
  if (p.decals) parts.push(plural(p.decals, "decal"));
  if (p.hasBall) parts.push("ball");
  if (p.hasCustomBoost || p.hasHud) parts.push("boost meter");
  if (p.pictures) parts.push(plural(p.pictures, "picture"));
  if (p.skies) parts.push(plural(p.skies, "sky", "skies"));
  if (p.hasStadium) parts.push("stadium colours");
  if (p.hasLoading) parts.push("loading screen");
  if (p.sounds) parts.push(plural(p.sounds, "sound"));
  if (p.map) parts.push(p.map);
  if (p.plugins != null) parts.push(plural(p.plugins, "plugin"));
  if (p.acPacks != null) parts.push(plural(p.acPacks, "pack"));
  return parts.length ? parts.join(", ") : "Original game, no changes";
}

export function PresetsPage() {
  const { setup, replaceSetup, activePreset, toast, confirm, playButtons } = useApp();
  const [list, setList] = useState<PresetSummary[] | null>(null);
  const [name, setName] = useState(setup.name);
  const [code, setCode] = useState("");
  const [codeName, setCodeName] = useState("");
  const [share, setShare] = useState<{ title: string; code: string; omits: string[] } | null>(null);

  const load = useCallback(async () => {
    try {
      setList(await api.presets());
    } catch (e) {
      setList([]);
      toast("bad", "Could not read your presets", (e as Error).message);
    }
  }, [toast]);
  useEffect(() => {
    void load();
  }, [load]);

  const active = list?.find((p) => p.id === activePreset) ?? null;

  async function saveCurrent(asNew: boolean) {
    const n = name.trim() || "My setup";
    try {
      const p = await api.presetSave(n, asNew ? null : activePreset);
      replaceSetup({ ...setup, name: p.name }, p.id);
      toast("ok", asNew ? `Saved as ${p.name}` : `${p.name} updated`);
      await load();
    } catch (e) {
      toast("bad", "Could not save the preset", (e as Error).message);
    }
  }

  async function use(p: PresetSummary) {
    try {
      const s = await api.presetUse(p.id);
      replaceSetup(s, p.id);
      setName(s.name || p.name);
      toast("ok", `Switched to ${p.name}`, `Press ${playButtons} to put it in the game.`);
    } catch (e) {
      toast("bad", `Could not switch to ${p.name}`, (e as Error).message);
    }
  }

  async function shareCode(p: PresetSummary | null) {
    try {
      const r = await api.presetCode(p?.id ?? null);
      setShare({ title: p?.name ?? (setup.name || "Your setup"), ...r });
    } catch (e) {
      toast("bad", "Could not make a share code", (e as Error).message);
    }
  }

  async function fromCode() {
    try {
      const p = await api.presetFromCode(code.trim(), codeName.trim());
      setCode("");
      setCodeName("");
      toast("ok", `${p.name} added to your presets`, "Use it to make it your setup.");
      await load();
    } catch (e) {
      toast("bad", "That code did not work", (e as Error).message);
    }
  }

  async function exportFile(p: PresetSummary) {
    const dest = await saveFile("Export preset", `${p.name}.ugpreset`, [PRESET_FILTER]);
    if (!dest) {
      if (!inTauri) toast("info", "Files save in the desktop app");
      return;
    }
    try {
      await api.presetExport(p.id, dest);
      toast("ok", `${p.name} exported`, "The file includes your own images and sounds.");
    } catch (e) {
      toast("bad", "Could not export the preset", (e as Error).message);
    }
  }

  async function importFile() {
    const path = await pickFile("Import a preset", [PRESET_FILTER]);
    if (!path) {
      if (!inTauri) toast("info", "Files open in the desktop app");
      return;
    }
    try {
      const p = await api.presetImport(path);
      toast("ok", `${p.name} added to your presets`);
      await load();
    } catch (e) {
      toast("bad", "That preset file could not be read", (e as Error).message);
    }
  }

  async function remove(p: PresetSummary) {
    const ok = await confirm({ title: `Delete ${p.name}?`, body: <p>Only the preset is deleted. Your current setup stays as it is.</p>, confirm: "Delete preset", danger: true });
    if (!ok) return;
    try {
      await api.presetDelete(p.id);
      if (p.id === activePreset) replaceSetup(setup, null);
      await load();
    } catch (e) {
      toast("bad", "Could not delete the preset", (e as Error).message);
    }
  }

  return (
    <div className="page">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Presets</h1>
            <p className="lede">Save whole setups and switch between them in one click. Share them as a short code or as a file.</p>
          </div>
          <button className="btn sm" onClick={() => void importFile()}>
            <FileUp size={14} />
            Import file
          </button>
        </div>
        <div className="scroll">
          {list == null ? (
            <p className="small">Reading your presets</p>
          ) : list.length ? (
            <div className="cards">
              {list.map((p) => {
                const isActive = p.id === activePreset;
                return (
                  <article key={p.id} className={`card ${isActive ? "active" : ""}`}>
                    <div className="card-art preset-art">
                      {p.cover ? (
                        <img src={ug("asset", p.cover)} alt="" />
                      ) : (
                        <div className="ph">
                          <Bookmark size={22} strokeWidth={1.5} />
                        </div>
                      )}
                    </div>
                    <div className="card-body">
                      <h3 className="card-title">{p.name}</h3>
                      <p className="card-desc">{describe(p)}</p>
                      <span className="small">Saved {ago(p.updated)}</span>
                      <div className="card-foot">
                        {isActive ? (
                          <span className="btn sm grow" aria-disabled style={{ cursor: "default" }}>
                            Your current setup
                          </span>
                        ) : (
                          <button className="btn sm primary grow" onClick={() => void use(p)}>
                            Use
                          </button>
                        )}
                        <button className="btn sm ghost icon" aria-label={`Share code for ${p.name}`} title="Share code" onClick={() => void shareCode(p)}>
                          <Share2 size={14} />
                        </button>
                        <button className="btn sm ghost icon" aria-label={`Export ${p.name}`} title="Export file" onClick={() => void exportFile(p)}>
                          <FileDown size={14} />
                        </button>
                        <button className="btn sm ghost icon" aria-label={`Delete ${p.name}`} title="Delete preset" onClick={() => void remove(p)}>
                          <Trash2 size={14} />
                        </button>
                      </div>
                    </div>
                  </article>
                );
              })}
            </div>
          ) : (
            <div className="empty">
              <b>No presets yet</b>
              <span>Save your current setup on the right, or paste a code a friend sent you.</span>
            </div>
          )}
        </div>
      </section>
      <aside className="inspector" aria-label="Save and share">
        <div className="section">
          <h2 className="title">Current setup</h2>
          <p className="small" style={{ margin: 0 }}>{setupSummary(setup)}</p>
          <label className="stack" style={{ gap: 6 }}>
            <span className="section-title">Name</span>
            <input className="input" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} placeholder="My setup" />
          </label>
          <div className="row">
            {active ? (
              <>
                <button className="btn primary grow" onClick={() => void saveCurrent(false)}>
                  Update {active.name}
                </button>
                <button className="btn" onClick={() => void saveCurrent(true)}>
                  Save as new
                </button>
              </>
            ) : (
              <button className="btn primary grow" onClick={() => void saveCurrent(true)}>
                Save as preset
              </button>
            )}
          </div>
          <button className="btn ghost" onClick={() => void shareCode(null)}>
            <Share2 size={15} />
            Share code for this setup
          </button>
        </div>
        <hr className="hr" />
        <div className="section">
          <h2 className="title">Add from a code</h2>
          <textarea className="input code-box" value={code} onChange={(e) => setCode(e.target.value)} placeholder="Paste a share code" rows={4} spellCheck={false} />
          <input className="input" value={codeName} onChange={(e) => setCodeName(e.target.value)} placeholder="Name it (optional)" maxLength={60} />
          <button className="btn" disabled={!code.trim()} onClick={() => void fromCode()}>
            Add to presets
          </button>
        </div>
      </aside>
      {share && <ShareDialog {...share} onClose={() => setShare(null)} />}
    </div>
  );
}

function ShareDialog({ title, code, omits, onClose }: { title: string; code: string; omits: string[]; onClose: () => void }) {
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    const k = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("keydown", k);
    return () => document.removeEventListener("keydown", k);
  }, [onClose]);
  return (
    <div className="scrim" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog wide glass" role="dialog" aria-modal aria-labelledby="share-title">
        <h2 className="title" id="share-title">Share {title}</h2>
        <p>Anyone with Underglow can paste this code to get the same swaps, boost meter, map and plugin choices.</p>
        <textarea className="input code-box" readOnly value={code} rows={5} onFocus={(e) => e.currentTarget.select()} />
        {omits.length > 0 && (
          <Notice kind="info">
            The code leaves out your {omits.join(" and ")}, because those are your own images. Export the preset as a file to share them too.
          </Notice>
        )}
        <div className="row end">
          <button className="btn ghost" onClick={onClose}>
            Close
          </button>
          <button
            className="btn primary"
            autoFocus
            onClick={() => {
              void navigator.clipboard.writeText(code).then(() => setCopied(true));
            }}
          >
            <Copy size={15} />
            {copied ? "Copied" : "Copy code"}
          </button>
        </div>
      </div>
    </div>
  );
}
