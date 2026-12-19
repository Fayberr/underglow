import { useCallback, useEffect, useMemo, useState } from "react";
import { Box, Check, ExternalLink, FileUp, FolderOpen, Layers, Trash2, X } from "lucide-react";
import {
  api,
  inTauri,
  ug,
  type AcImportPreview,
  type AcPack,
  type CustomCarOp,
  type ImportedCarPack,
} from "../api";
import { SearchBox, Toggle } from "../components/ui";
import { openLink, pickFile, pickFolder } from "../files";
import { fmtBytes, plural } from "../lib";
import { useApp } from "../store";

export function PacksPage() {
  const { st, items, setup, updateSetup, toast, confirm, setPage, playButtons } = useApp();
  const [tab, setTab] = useState<"decals" | "cars">("decals");
  const [packs, setPacks] = useState<AcPack[] | null>(null);
  const [q, setQ] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const installed = !!st?.bakkes.installed;

  // Custom 3D car imports state
  const [cars, setCars] = useState<ImportedCarPack[] | null>(null);
  const [pendingPath, setPendingPath] = useState<string | null>(null);
  const [pendingPreview, setPendingPreview] = useState<AcImportPreview | null>(null);
  const [importingCar, setImportingCar] = useState(false);
  const [targetByCar, setTargetByCar] = useState<Record<string, number>>({});

  const bodies = useMemo(
    () => items.filter((i) => i.slot === "Body" && i.present).sort((a, b) => a.product.localeCompare(b.product)),
    [items],
  );

  const load = useCallback(async () => {
    try {
      setPacks(await api.acList());
    } catch (e) {
      setPacks([]);
      toast("bad", "Could not read your AlphaConsole packs", (e as Error).message);
    }
  }, [toast]);

  const loadCars = useCallback(async () => {
    try {
      setCars(await api.acCarsList());
    } catch (e) {
      setCars([]);
      toast("bad", "Could not read imported custom cars", (e as Error).message);
    }
  }, [toast]);

  useEffect(() => {
    if (installed) void load();
  }, [installed, load]);

  useEffect(() => {
    void loadCars();
  }, [loadCars]);

  const remember = setup.acPacks != null;

  async function toggle(p: AcPack, on: boolean) {
    setBusy(p.name);
    try {
      await api.acSetEnabled(p.name, on);
      const next = (packs ?? []).map((x) => (x.name === p.name ? { ...x, enabled: on } : x));
      setPacks(next);
      if (remember) updateSetup((s) => ({ ...s, acPacks: next.filter((x) => x.enabled).map((x) => x.name) }));
    } catch (e) {
      toast("bad", `Could not ${on ? "turn on" : "turn off"} ${p.name}`, (e as Error).message);
    } finally {
      setBusy(null);
    }
  }

  async function remove(p: AcPack) {
    const ok = await confirm({ title: `Delete ${p.name}?`, body: <p>The pack and its images are deleted from AlphaConsole.</p>, confirm: "Delete pack", danger: true });
    if (!ok) return;
    try {
      await api.acDelete(p.name);
      if (remember) updateSetup((s) => ({ ...s, acPacks: (s.acPacks ?? []).filter((n) => n !== p.name) }));
      await load();
    } catch (e) {
      toast("bad", `Could not delete ${p.name}`, (e as Error).message);
    }
  }

  async function importZip() {
    const path = await pickFile("Choose an AlphaConsole pack", [{ name: "Pack zip", extensions: ["zip"] }]);
    if (!path) {
      if (!inTauri) toast("info", "Files open in the desktop app");
      return;
    }
    try {
      const name = await api.acImport(path);
      toast("ok", `${name} added`, "Equip it in game from the AlphaConsole menu.");
      await load();
    } catch (e) {
      toast("bad", "That pack could not be added", (e as Error).message);
    }
  }

  async function pickCarSource(mode: "zip" | "folder") {
    const path =
      mode === "zip"
        ? await pickFile("Choose an AlphaConsole custom car pack", [{ name: "Custom car zip", extensions: ["zip"] }])
        : await pickFolder("Choose an AlphaConsole custom car folder");
    if (!path) {
      if (!inTauri) toast("info", "Files open in the desktop app");
      return;
    }
    try {
      const preview = await api.acImportInspect(path);
      if (preview.kind !== "custom_car") {
        toast("bad", "Not a custom 3D car pack", "That looks like a boost meter pack. Import it on the Boost meter page.");
        return;
      }
      setPendingPath(path);
      setPendingPreview(preview);
    } catch (e) {
      toast("bad", "That pack could not be read", (e as Error).message);
    }
  }

  async function confirmCarImport() {
    if (!pendingPath) return;
    setImportingCar(true);
    try {
      const added = await api.acCarImport(pendingPath);
      setPendingPath(null);
      setPendingPreview(null);
      toast("ok", `${added.name} imported`, "Pick a target body and add it to your setup.");
      await loadCars();
    } catch (e) {
      toast("bad", "Import failed", (e as Error).message);
    } finally {
      setImportingCar(false);
    }
  }

  async function deleteCar(pack: ImportedCarPack) {
    const ok = await confirm({
      title: `Delete ${pack.name}?`,
      body: <p>Removes the imported custom car from Underglow's library and your setup.</p>,
      confirm: "Delete car",
      danger: true,
    });
    if (!ok) return;
    try {
      await api.acCarDelete(pack.id);
      updateSetup((s) => ({ ...s, customCars: (s.customCars ?? []).filter((c) => c.packId !== pack.id) }));
      await loadCars();
    } catch (e) {
      toast("bad", `Could not delete ${pack.name}`, (e as Error).message);
    }
  }

  function defaultTargetBody(pack: ImportedCarPack): number {
    if (targetByCar[pack.id] != null) return targetByCar[pack.id];
    const active = (setup.customCars ?? []).find((c) => c.packId === pack.id);
    if (active) return active.ownedBodyId;
    const hint = pack.entries[0]?.entry.bodyId;
    if (hint != null && bodies.some((b) => b.id === hint)) return hint;
    return bodies[0]?.id ?? hint ?? 23;
  }

  function addCarToSetup(pack: ImportedCarPack) {
    const ownedBodyId = defaultTargetBody(pack);
    const bodyName = bodies.find((b) => b.id === ownedBodyId)?.product ?? `body ${ownedBodyId}`;
    const op: CustomCarOp = {
      ownedBodyId,
      packId: pack.id,
      entryIndex: 0,
      name: pack.entries[0]?.entry.name ?? pack.name,
    };
    updateSetup((s) => ({
      ...s,
      customCars: [...(s.customCars ?? []).filter((c) => c.ownedBodyId !== ownedBodyId && c.packId !== pack.id), op],
    }));
    toast("ok", `${op.name} assigned to ${bodyName}`, `Stages when you click ${playButtons}.`);
  }

  function removeCarFromSetup(packId: string) {
    updateSetup((s) => ({ ...s, customCars: (s.customCars ?? []).filter((c) => c.packId !== packId) }));
  }

  const t = q.toLowerCase();
  const list = (packs ?? []).filter((p) => !t || p.name.toLowerCase().includes(t) || p.decals.some((d) => d.toLowerCase().includes(t)));
  const carList = (cars ?? []).filter((c) => !t || c.name.toLowerCase().includes(t) || c.entries.some((e) => e.entry.name.toLowerCase().includes(t) || e.entry.meshPath.toLowerCase().includes(t)));
  const activeCars = setup.customCars ?? [];

  return (
    <div className="page single">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Packs</h1>
            <p className="lede">
              {tab === "decals"
                ? "AlphaConsole packs add custom decals you pick in game through the AlphaConsole plugin. They load when you play offline."
                : "Import local AlphaConsole custom 3D car packs (.zip or folder) and assign them to an owned body while keeping its hitbox."}
            </p>
          </div>
          {(tab === "cars" || installed) && (
            <SearchBox value={q} onChange={setQ} placeholder={tab === "decals" ? "Search packs and decals" : "Search custom cars"} />
          )}
        </div>
        <div className="ac-tabs" role="tablist" aria-label="AlphaConsole pack type">
          <button role="tab" className="chip" aria-selected={tab === "decals"} aria-pressed={tab === "decals"} onClick={() => setTab("decals")}>
            <Layers size={13} /> Decal packs
          </button>
          <button role="tab" className="chip" aria-selected={tab === "cars"} aria-pressed={tab === "cars"} onClick={() => setTab("cars")}>
            <Box size={13} /> Custom 3D cars
            {activeCars.length > 0 && <span className="small num">({activeCars.length})</span>}
          </button>
        </div>

        {tab === "decals" ? (
          !installed ? (
            <div className="empty">
              <b>AlphaConsole needs BakkesMod</b>
              <span>Install BakkesMod, then add the AlphaConsole plugin from the Plugins page.</span>
              <div className="row">
                <button className="btn sm" onClick={() => void openLink("https://bakkesmod.com")}>
                  <ExternalLink size={14} />
                  Get BakkesMod
                </button>
                <button className="btn sm ghost" onClick={() => setPage("plugins")}>
                  Go to Plugins
                </button>
              </div>
            </div>
          ) : (
            <div className="scroll">
              <div className="split">
                <div>
                  {packs == null ? (
                    <p className="small">Reading your packs</p>
                  ) : list.length ? (
                    <div className="cards">
                      {list.map((p) => (
                        <article key={p.name} className={`card ${p.enabled ? "" : "off"}`}>
                          <div className="card-art">
                            <PackThumb src={p.preview ? ug("acprev", p.name) : null} />
                          </div>
                          <div className="card-body">
                            <h3 className="card-title">{p.name}</h3>
                            <span className="small">
                              {plural(p.decals.length, "decal")}, {fmtBytes(p.size)}
                            </span>
                            <p className="card-desc">{p.decals.join(", ")}</p>
                            <div className="card-foot">
                              <label className="toggle grow">
                                <input type="checkbox" checked={p.enabled} disabled={busy === p.name} onChange={(e) => void toggle(p, e.target.checked)} />
                                <span className="track" aria-hidden />
                                <span className="text">
                                  <b>{p.enabled ? "On" : "Off"}</b>
                                </span>
                              </label>
                              <button className="btn sm ghost icon" aria-label={`Delete ${p.name}`} title="Delete pack" onClick={() => void remove(p)}>
                                <Trash2 size={14} />
                              </button>
                            </div>
                          </div>
                        </article>
                      ))}
                    </div>
                  ) : (
                    <div className="empty">
                      <b>{q ? `No packs match “${q}”` : "No packs yet"}</b>
                      <span>Add a pack zip, or make one from a custom decal on the Decals page.</span>
                    </div>
                  )}
                </div>
                <div className="stack" style={{ gap: 12 }}>
                  <button className="btn" onClick={() => void importZip()}>
                    <FileUp size={15} />
                    Add pack from zip
                  </button>
                  <div className="panel stack" style={{ gap: 12 }}>
                    <Toggle
                      checked={remember}
                      onChange={(on) => updateSetup((s) => ({ ...s, acPacks: on ? (packs ?? []).filter((p) => p.enabled).map((p) => p.name) : null }))}
                      title="Remember packs in this setup"
                      detail="Presets then turn packs on and off for you."
                    />
                    {remember && <span className="small num">{plural(setup.acPacks!.length, "pack")} on in this setup</span>}
                  </div>
                </div>
              </div>
            </div>
          )
        ) : (
          <div className="scroll">
            <div className="split">
              <div className="stack" style={{ gap: 14 }}>
                {pendingPreview && (
                  <div className="panel ac-preview-card">
                    <div className="ac-preview-head">
                      <div className="ac-preview-thumb">
                        {pendingPreview.previewPngB64 ? (
                          <img src={`data:image/png;base64,${pendingPreview.previewPngB64}`} alt="" />
                        ) : (
                          <div className="ph"><Box size={24} strokeWidth={1.5} /></div>
                        )}
                      </div>
                      <div className="grow stack" style={{ gap: 4 }}>
                        <span className="small ac-kind-label">Custom 3D car detected</span>
                        <h3 className="card-title">{pendingPreview.name}</h3>
                        <span className="small">
                          {pendingPreview.author ? `By ${pendingPreview.author} · ` : ""}
                          {fmtBytes(pendingPreview.totalBytes)} · {plural(pendingPreview.entryCount, "file")}
                        </span>
                        {pendingPreview.cars.map((c) => (
                          <div className="small ac-meta-line" key={c.entry.meshPath}>
                            <b>{c.entry.name}</b> — <code>{c.entry.meshPath}</code>
                            {c.entry.bodyId != null ? ` (BodyID ${c.entry.bodyId})` : ""}
                            {" · "}
                            {c.upkInfo.materials.length} mat, {c.upkInfo.textures.length} tex, {c.upkInfo.sockets.length} sockets
                          </div>
                        ))}
                      </div>
                    </div>
                    {pendingPreview.compatibilityNotes.length > 0 && (
                      <ul className="ac-notes small">
                        {pendingPreview.compatibilityNotes.map((n, i) => <li key={i}>{n}</li>)}
                      </ul>
                    )}
                    <div className="row" style={{ gap: 8 }}>
                      <button className="btn primary sm" disabled={importingCar} onClick={() => void confirmCarImport()}>
                        <Check size={14} /> {importingCar ? "Importing..." : "Import custom car"}
                      </button>
                      <button className="btn ghost sm" disabled={importingCar} onClick={() => { setPendingPath(null); setPendingPreview(null); }}>
                        <X size={14} /> Cancel
                      </button>
                    </div>
                  </div>
                )}

                {cars == null ? (
                  <p className="small">Reading imported custom cars</p>
                ) : carList.length ? (
                  <div className="cards">
                    {carList.map((pack) => {
                      const entry = pack.entries[0]?.entry;
                      const info = pack.entries[0]?.upkInfo;
                      const inSetup = activeCars.find((c) => c.packId === pack.id);
                      const chosenBody = defaultTargetBody(pack);
                      return (
                        <article key={pack.id} className="card">
                          <div className="card-art">
                            <CarThumb src={pack.hasPreview ? ug("accarprev", pack.id) : null} />
                          </div>
                          <div className="card-body">
                            <h3 className="card-title">{pack.name}</h3>
                            <span className="small">
                              {pack.author ? `${pack.author} · ` : ""}
                              {fmtBytes(pack.totalBytes)}
                            </span>
                            {entry && (
                              <p className="card-desc">
                                {entry.meshPath}
                                {info ? ` · ${info.materials.length} mat, ${info.textures.length} tex` : ""}
                              </p>
                            )}
                            <label className="stack" style={{ gap: 4, marginTop: 6 }}>
                              <span className="small">Target body (hitbox kept)</span>
                              <select
                                className="input sm"
                                value={chosenBody}
                                onChange={(e) => {
                                  const nextId = Number(e.target.value);
                                  setTargetByCar((m) => ({ ...m, [pack.id]: nextId }));
                                  if (inSetup) {
                                    updateSetup((s) => ({
                                      ...s,
                                      customCars: [
                                        ...(s.customCars ?? []).filter((c) => c.packId !== pack.id && c.ownedBodyId !== nextId),
                                        { ...inSetup, ownedBodyId: nextId },
                                      ],
                                    }));
                                  }
                                }}
                              >
                                {bodies.length ? (
                                  bodies.map((b) => (
                                    <option key={b.id} value={b.id}>{b.product}</option>
                                  ))
                                ) : (
                                  <option value={chosenBody}>Body {chosenBody}</option>
                                )}
                              </select>
                            </label>
                            <div className="card-foot">
                              <button
                                className={`btn sm grow ${inSetup ? "ghost" : "primary"}`}
                                onClick={() => (inSetup ? removeCarFromSetup(pack.id) : addCarToSetup(pack))}
                              >
                                {inSetup ? "Remove from setup" : "Add to setup"}
                              </button>
                              <button className="btn sm ghost icon" aria-label={`Delete ${pack.name}`} title="Delete custom car" onClick={() => void deleteCar(pack)}>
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
                    <b>{q ? `No custom cars match “${q}”` : "No custom 3D cars imported"}</b>
                    <span>Import a local AlphaConsole custom car .zip or folder containing a .json config and cooked .upk.</span>
                  </div>
                )}
              </div>

              <div className="stack" style={{ gap: 10 }}>
                <button className="btn" onClick={() => void pickCarSource("zip")}>
                  <FileUp size={15} />
                  Import car from zip
                </button>
                <button className="btn ghost" onClick={() => void pickCarSource("folder")}>
                  <FolderOpen size={15} />
                  Import car folder
                </button>
                <div className="panel stack" style={{ gap: 6 }}>
                  <b style={{ fontSize: 13 }}>Compatibility</b>
                  <span className="small">
                    Stages validated AlphaConsole <code>.upk</code> files into <code>mods/CustomCars/</code>. Your equipped body's hitbox stays unchanged, and Restore Originals removes staged files cleanly.
                  </span>
                </div>
              </div>
            </div>
          </div>
        )}
      </section>
    </div>
  );
}

function PackThumb({ src }: { src: string | null }) {
  const [failed, setFailed] = useState(false);
  if (!src || failed)
    return (
      <div className="ph">
        <Layers size={22} strokeWidth={1.5} />
      </div>
    );
  return <img src={src} alt="" loading="lazy" onError={() => setFailed(true)} />;
}

function CarThumb({ src }: { src: string | null }) {
  const [failed, setFailed] = useState(false);
  if (!src || failed)
    return (
      <div className="ph">
        <Box size={22} strokeWidth={1.5} />
      </div>
    );
  return <img src={src} alt="" loading="lazy" onError={() => setFailed(true)} />;
}
