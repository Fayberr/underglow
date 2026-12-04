import { useEffect, useMemo, useState } from "react";
import { Download, ImagePlus, PackagePlus, Trash2, Wand2 } from "lucide-react";
import { api, inTauri, ug, type DecalOp, type Item } from "../api";
import { CarPreview } from "../components/lazy3d";
import { ItemArt, ItemGrid, Notice, Rarity, SearchBox, sortItems, Toggle } from "../components/ui";
import { IMAGE_FILTER, pickFile, saveFile } from "../files";
import { matches, plural, rarityColor } from "../lib";
import { useApp } from "../store";

export function DecalsPage() {
  const { items, byId, setup, updateSetup, setGlow, toast } = useApp();
  const decals = useMemo(() => items.filter((i) => i.slot === "Decal" && i.car), [items]);
  const cars = useMemo(() => {
    const m = new Map<string, number>();
    for (const d of decals) m.set(d.car!, (m.get(d.car!) ?? 0) + 1);
    return [...m.entries()].sort((a, b) => b[1] - a[1]);
  }, [decals]);
  const [car, setCar] = useState<string | null>(null);
  const [q, setQ] = useState("");
  const [sel, setSel] = useState<Item | null>(null);
  const activeCar = car ?? cars[0]?.[0] ?? null;

  const list = useMemo(() => sortItems(decals.filter((d) => d.car === activeCar && matches(d, q)), "name"), [decals, activeCar, q]);
  const flags = useMemo(() => new Map(setup.decals.map((d) => [d.decalId, "Custom"])), [setup.decals]);

  useEffect(() => {
    setGlow(sel ? rarityColor(sel.quality) : null);
  }, [sel, setGlow]);
  useEffect(() => () => setGlow(null), [setGlow]);

  return (
    <div className="page">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Decals</h1>
            <p className="lede">Choose a decal you own and paint over it with your own image. Rocket League shows your image wherever you equip that decal.</p>
          </div>
          <SearchBox value={q} onChange={setQ} placeholder={activeCar ? `Search ${activeCar} decals` : "Search decals"} />
        </div>
        <div className="tabs" role="tablist" style={{ marginBottom: 14 }}>
          {cars.map(([c, n]) => (
            <button key={c} role="tab" className="tab" aria-selected={c === activeCar} onClick={() => { setCar(c); setSel(null); }}>
              {c}
              <span className="count">{n}</span>
            </button>
          ))}
        </div>
        {list.length ? (
          <ItemGrid items={list} selected={sel?.id ?? null} onSelect={setSel} flags={flags} />
        ) : (
          <div className="empty">
            <b>{decals.length ? `No ${activeCar} decals match “${q}”` : "Loading decals"}</b>
          </div>
        )}
      </section>
      <aside className="inspector" aria-label="Decal editor">
        {sel ? (
          <DecalEditor key={sel.id} decal={sel} />
        ) : (
          <>
            <CarPreview car={activeCar ?? "Octane"} image={null} glow="#3a3a44" />
            <div className="section">
              <h2 className="title">Custom decals</h2>
              <p className="small" style={{ margin: 0 }}>
                Select a decal on the left. Start from the template to see where each part of the car sits on the image.
              </p>
            </div>
          </>
        )}
        <hr className="hr" />
        {setup.decals.length ? (
          <div className="section">
            <div className="section-head">
              <h3 className="section-title">In your setup</h3>
              <span className="small num">{plural(setup.decals.length, "decal")}</span>
            </div>
            <div className="table">
              {setup.decals.map((d) => {
                const it = byId.get(d.decalId);
                return (
                  <div className="list-row" key={d.decalId}>
                    <img src={ug("asset", d.image)} alt="" />
                    <button
                      className="grow"
                      style={{ background: "none", border: 0, padding: 0, textAlign: "left", cursor: "pointer" }}
                      onClick={() => {
                        if (!it) return;
                        setCar(it.car);
                        setSel(it);
                      }}
                    >
                      <b>{it?.product ?? `Decal ${d.decalId}`}</b>
                      <span className="small">{d.finish ? `${d.finish} finish` : "Default finish"}</span>
                    </button>
                    <button
                      className="btn ghost sm icon"
                      aria-label="Remove decal"
                      title="Remove decal"
                      onClick={() => {
                        updateSetup((s) => ({ ...s, decals: s.decals.filter((x) => x.decalId !== d.decalId) }));
                        toast("ok", "Decal removed");
                      }}
                    >
                      <Trash2 size={14} />
                    </button>
                  </div>
                );
              })}
            </div>
          </div>
        ) : (
          <p className="small" style={{ margin: 0 }}>No custom decals yet.</p>
        )}
      </aside>
    </div>
  );
}

function DecalEditor({ decal }: { decal: Item }) {
  const { setup, updateSetup, editor, toast, st, playButtons } = useApp();
  const existing = setup.decals.find((d) => d.decalId === decal.id);
  const [image, setImage] = useState<string | null>(existing?.image ?? null);
  const [finish, setFinish] = useState<string | null>(existing?.finish ?? null);
  const [cover, setCover] = useState(existing?.coverGlass ?? false);
  const [working, setWorking] = useState<string | null>(null);
  const car = decal.car ?? "Octane";
  const name = decal.product.slice(car.length + 1).trim();
  const changed = !existing || existing.image !== image || (existing.finish ?? null) !== finish || existing.coverGlass !== cover;

  async function importImage() {
    const path = await pickFile("Choose your decal image", [IMAGE_FILTER]);
    if (!path) {
      if (!inTauri) toast("info", "Images open in the desktop app");
      return;
    }
    setWorking("Reading the image");
    try {
      setImage(await api.importImage(path));
    } catch (e) {
      toast("bad", "That image could not be used", (e as Error).message);
    } finally {
      setWorking(null);
    }
  }

  async function useTemplate() {
    setWorking("Making the template");
    try {
      setImage(await api.decalTemplate(car));
    } catch (e) {
      toast("bad", "No template for this car", (e as Error).message);
    } finally {
      setWorking(null);
    }
  }

  async function saveImage() {
    if (!image) return;
    const dest = await saveFile("Save the image", `${car} ${name}.png`, [{ name: "PNG image", extensions: ["png"] }]);
    if (!dest) return;
    try {
      await api.saveAssetAs(image, dest);
      toast("ok", "Image saved", "Edit it in any paint program, then import it again.");
    } catch (e) {
      toast("bad", "Could not save the image", (e as Error).message);
    }
  }

  function save() {
    if (!image) return;
    const op: DecalOp = { decalId: decal.id, image, finish, coverGlass: cover };
    updateSetup((s) => ({ ...s, decals: [...s.decals.filter((d) => d.decalId !== decal.id), op] }));
    toast("ok", existing ? "Decal updated" : "Decal added", `Equip ${name} on your ${car} to see it after ${playButtons}.`);
  }

  async function exportPack() {
    if (!existing) return;
    const pack = `${name} (${car})`;
    try {
      const made = await api.acExportDecal(decal.id, pack);
      toast("ok", "AlphaConsole pack made", `${made} is in your Packs list.`);
    } catch (e) {
      toast("bad", "Could not make the pack", (e as Error).message);
    }
  }

  const glow = rarityColor(decal.quality);
  return (
    <>
      <CarPreview car={car} image={image ? ug("asset", image) : null} finish={finish} glow={glow} />
      <div className="section" style={{ gap: 6 }}>
        <h2 className="item-name">{name}</h2>
        <div className="row">
          <Rarity quality={decal.quality} />
          <span className="small">{car} decal</span>
        </div>
        {!decal.present && <Notice>This decal's file is not in your game version, so it cannot be changed.</Notice>}
      </div>

      <div className="section">
        <div className="section-head">
          <h3 className="section-title">Image</h3>
          {working && <span className="small">{working}</span>}
        </div>
        <div className="row">
          <div className="thumb-sq">{image ? <img src={ug("asset", image)} alt="Your decal image" /> : <ItemArt id={decal.id} />}</div>
          <div className="stack grow">
            <button className="btn" onClick={() => void importImage()} disabled={!!working}>
              <ImagePlus size={15} />
              Import image
            </button>
            <button className="btn ghost" onClick={() => void useTemplate()} disabled={!!working}>
              <Wand2 size={15} />
              Start from the template
            </button>
          </div>
        </div>
        {image && (
          <button className="btn ghost sm" style={{ alignSelf: "flex-start" }} onClick={() => void saveImage()}>
            <Download size={14} />
            Save image to edit it
          </button>
        )}
      </div>

      {editor && (
        <div className="section">
          <label className="section-title" htmlFor="finish">Paint finish</label>
          <select id="finish" className="input" value={finish ?? ""} onChange={(e) => setFinish(e.target.value || null)}>
            <option value="">Keep the decal's finish</option>
            {editor.finishes.map((f) => (
              <option key={f.id} value={f.id}>
                {f.label}
              </option>
            ))}
          </select>
          <Toggle checked={cover} onChange={setCover} title="Paint over the windows" detail="Some cars have glass in the decal area. Turn this on to cover it too." />
        </div>
      )}

      <div className="row">
        <button className="btn primary grow" disabled={!image || !changed || !decal.present} onClick={save}>
          {existing ? "Update decal" : "Add decal"}
        </button>
        {existing && (
          <button
            className="btn icon danger"
            aria-label="Remove decal"
            title="Remove decal"
            onClick={() => updateSetup((s) => ({ ...s, decals: s.decals.filter((d) => d.decalId !== decal.id) }))}
          >
            <Trash2 size={15} />
          </button>
        )}
      </div>
      {existing && (
        <button
          className="btn ghost"
          onClick={() => void exportPack()}
          disabled={!st?.bakkes.installed}
          title={st?.bakkes.installed ? "Adds this decal to AlphaConsole as its own pack" : "Needs BakkesMod"}
        >
          <PackagePlus size={15} />
          Make an AlphaConsole pack
        </button>
      )}
    </>
  );
}
