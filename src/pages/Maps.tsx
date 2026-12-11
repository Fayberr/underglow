import { useCallback, useEffect, useMemo, useState } from "react";
import { Check, Download, ExternalLink, FileUp, Heart, Map as MapIcon, RefreshCw, Trash2 } from "lucide-react";
import { api, inTauri, listen, ug, type Arena, type LibraryMap, type OnlineMap } from "../api";
import { Notice, SearchBox } from "../components/ui";
import { openLink, pickFile } from "../files";
import { useApp } from "../store";

export function MapsPage() {
  const { setup, updateSetup, toast, confirm } = useApp();
  const [tab, setTab] = useState<"library" | "browse" | "look">("library");
  const [arenas, setArenas] = useState<Arena[] | null>(null);
  const [library, setLibrary] = useState<LibraryMap[] | null>(null);
  const [online, setOnline] = useState<OnlineMap[] | null>(null);
  const [onlineError, setOnlineError] = useState<string | null>(null);
  const [q, setQ] = useState("");
  const [dl, setDl] = useState<{ name: string; done: number; total: number; message: string } | null>(null);

  const loadLibrary = useCallback(async () => {
    try {
      setLibrary(await api.workshopLibrary());
    } catch (e) {
      toast("bad", "Could not read your map library", (e as Error).message);
      setLibrary([]);
    }
  }, [toast]);

  const loadOnline = useCallback(async (force: boolean) => {
    setOnlineError(null);
    if (force) setOnline(null);
    try {
      setOnline(await api.workshopOnline(force));
    } catch (e) {
      setOnlineError((e as Error).message);
    }
  }, []);

  useEffect(() => {
    void loadLibrary();
  }, [loadLibrary]);
  useEffect(() => {
    if (tab === "browse" && online == null) void loadOnline(false);
  }, [tab, online, loadOnline]);
  useEffect(() => {
    if (tab !== "look" || arenas != null) return;
    api
      .arenaLooks()
      .then(setArenas)
      .catch((e) => {
        setArenas([]);
        toast("bad", "Could not list your arenas", (e as Error).message);
      });
  }, [tab, arenas, toast]);
  useEffect(() => {
    let off: (() => void) | undefined;
    void listen<{ name: string; done: number; total: number; message: string }>("workshop-progress", setDl).then((f) => (off = f));
    return () => off?.();
  }, []);

  const have = useMemo(() => new Set((library ?? []).map((m) => m.name.toLowerCase())), [library]);
  const t = q.toLowerCase();
  const libList = (library ?? []).filter((m) => !t || m.name.toLowerCase().includes(t));
  const onList = (online ?? []).filter((m) => !t || m.name.toLowerCase().includes(t) || m.source.toLowerCase().includes(t));
  const lookList = (arenas ?? []).filter((a) => !t || a.name.toLowerCase().includes(t));
  const look = setup.arenaLook ?? null;
  const cage = setup.cage ?? null;

  async function download(m: OnlineMap) {
    if (!m.direct_download) {
      void openLink(m.download_url);
      return;
    }
    setDl({ name: m.name, done: 0, total: 0, message: "Starting" });
    try {
      const entry = await api.workshopDownload(m);
      toast("ok", `${entry.name} downloaded`, "It is in your library now.");
      await loadLibrary();
    } catch (e) {
      toast("bad", `${m.name} did not download`, (e as Error).message);
    } finally {
      setDl(null);
    }
  }

  async function importFile() {
    const path = await pickFile("Choose a map file", [{ name: "Rocket League maps", extensions: ["upk", "udk", "zip"] }]);
    if (!path) {
      if (!inTauri) toast("info", "Files open in the desktop app");
      return;
    }
    try {
      const entry = await api.workshopImport(path);
      toast("ok", `${entry.name} added to your library`);
      await loadLibrary();
    } catch (e) {
      toast("bad", "That map could not be added", (e as Error).message);
    }
  }

  async function remove(m: LibraryMap) {
    const ok = await confirm({ title: `Delete ${m.name}?`, body: <p>The map files are removed from your library. You can download it again later.</p>, confirm: "Delete map", danger: true });
    if (!ok) return;
    try {
      await api.workshopDelete(m.id);
      if (setup.map?.libraryId === m.id) updateSetup((s) => ({ ...s, map: null }));
      await loadLibrary();
    } catch (e) {
      toast("bad", "Could not delete the map", (e as Error).message);
    }
  }

  return (
    <div className="page single">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Maps</h1>
            <p className="lede">Workshop maps load in place of Underpass in free play: pick one, then open Underpass offline. Surroundings and arena can be mixed from two different maps.</p>
          </div>
          <SearchBox value={q} onChange={setQ} placeholder={tab === "library" ? "Search your maps" : tab === "browse" ? "Search the workshop" : "Search arenas"} />
        </div>
        <div className="row" style={{ marginBottom: 14 }}>
          <div className="tabs grow" role="tablist">
            <button role="tab" className="tab" aria-selected={tab === "library"} onClick={() => setTab("library")}>
              Your library
              <span className="count">{library?.length ?? ""}</span>
            </button>
            <button role="tab" className="tab" aria-selected={tab === "browse"} onClick={() => setTab("browse")}>
              Browse workshop
            </button>
            <button role="tab" className="tab" aria-selected={tab === "look"} onClick={() => setTab("look")}>
              Surroundings and arena
              {(look || cage) && <span className="count">on</span>}
            </button>
          </div>
          {tab === "look" ? null : tab === "library" ? (
            <button className="btn sm" onClick={() => void importFile()}>
              <FileUp size={14} />
              Add from file
            </button>
          ) : (
            <button className="btn sm ghost" onClick={() => void loadOnline(true)} disabled={online == null && !onlineError}>
              <RefreshCw size={14} />
              Refresh
            </button>
          )}
        </div>
        {dl && (
          <div className="download-bar" role="status">
            <span className="grow">
              <b>{dl.name}</b>
              <span className="small">{dl.message}</span>
            </span>
            <div className={`progress ${dl.total ? "" : "indeterminate"}`} style={{ width: 200 }}>
              <div style={{ width: `${dl.total ? (dl.done / dl.total) * 100 : 30}%` }} />
            </div>
          </div>
        )}
        <div className="scroll">
          {tab === "look" ? (
            <>
              <p className="small" style={{ marginTop: 0, maxWidth: 640 }}>
                Pick the surroundings (stadium and scenery) and the arena you play in (pitch, walls and goals) from different maps. This changes every normal-size map and the ball plays the same as before. New and experimental: a mix can leave stray pieces or stop the game from loading a map. Restore originals undoes it.
              </p>
              <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(320px, 1fr))", gap: 28, alignItems: "start" }}>
                <div className="section">
                  <h2 className="section-title">Surroundings: {look?.name ?? "each map's own"}</h2>
                  <div className="chips">
                    <button className="chip text" aria-pressed={!look} onClick={() => updateSetup((s) => ({ ...s, arenaLook: null }))}>
                      Each map's own
                    </button>
                    {lookList.map((a) => (
                      <button
                        key={a.file}
                        className="chip text"
                        aria-pressed={look?.file === a.file}
                        onClick={() => updateSetup((s) => ({ ...s, arenaLook: { file: a.file, name: a.name } }))}
                      >
                        {a.name}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="section">
                  <h2 className="section-title">Arena: {cage?.name ?? (look ? "same as the surroundings" : "each map's own")}</h2>
                  <div className="chips">
                    <button className="chip text" aria-pressed={!cage} onClick={() => updateSetup((s) => ({ ...s, cage: null }))}>
                      {look ? "Same as the surroundings" : "Each map's own"}
                    </button>
                    {lookList.map((a) => (
                      <button
                        key={a.file}
                        className="chip text"
                        aria-pressed={cage?.file === a.file}
                        onClick={() => updateSetup((s) => ({ ...s, cage: { file: a.file, name: a.name } }))}
                      >
                        {a.name}
                      </button>
                    ))}
                  </div>
                </div>
              </div>
              {arenas == null && <p className="small">Reading your maps</p>}
              {arenas && !arenas.length && <p className="small">No normal-size maps found in your game folder.</p>}
            </>
          ) : tab === "library" ? (
            library == null ? (
              <p className="small">Reading your library</p>
            ) : libList.length ? (
              <div className="cards">
                {libList.map((m) => {
                  const active = setup.map?.libraryId === m.id;
                  return (
                    <article key={m.id} className={`card ${active ? "active" : ""}`}>
                      <div className="card-art">
                        <MapThumb src={m.thumb_file_rel ? ug("lthumb", m.id) : null} />
                      </div>
                      <div className="card-body">
                        <h3 className="card-title">{m.name}</h3>
                        {m.description && <p className="card-desc">{m.description}</p>}
                        <div className="card-foot">
                          {active ? (
                            <button className="btn sm grow" onClick={() => updateSetup((s) => ({ ...s, map: null }))}>
                              <Check size={14} />
                              In your setup
                            </button>
                          ) : (
                            <button className="btn sm primary grow" onClick={() => updateSetup((s) => ({ ...s, map: { libraryId: m.id, name: m.name } }))}>
                              Use in setup
                            </button>
                          )}
                          <button className="btn sm ghost icon" aria-label={`Delete ${m.name}`} title="Delete map" onClick={() => void remove(m)}>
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
                <b>{q ? `No maps match “${q}”` : "No maps yet"}</b>
                <span>Download one from the workshop, or add a .upk or .zip you already have.</span>
                {!q && (
                  <button className="btn sm" onClick={() => setTab("browse")}>
                    Browse workshop
                  </button>
                )}
              </div>
            )
          ) : onlineError ? (
            <Notice>
              The workshop list did not load: {onlineError}. Check your internet connection and press Refresh.
            </Notice>
          ) : online == null ? (
            <p className="small">Loading workshop maps</p>
          ) : (
            <div className="cards">
              {onList.map((m) => {
                const owned = have.has(m.name.toLowerCase());
                const busy = dl?.name === m.name;
                return (
                  <article key={`${m.source}-${m.name}`} className="card">
                    <div className="card-art">
                      <MapThumb src={m.thumb_url ? ug("wthumb", m.thumb_url) : null} />
                    </div>
                    <div className="card-body">
                      <h3 className="card-title">{m.name}</h3>
                      <p className="card-desc">{m.short_desc}</p>
                      <div className="meta">
                        <span>{m.source}</span>
                        <span className="num">
                          <Download size={12} />
                          {m.downloads.toLocaleString()}
                        </span>
                        <span className="num">
                          <Heart size={12} />
                          {m.likes.toLocaleString()}
                        </span>
                      </div>
                      <div className="card-foot">
                        {owned ? (
                          <button className="btn sm grow" onClick={() => setTab("library")}>
                            <Check size={14} />
                            In your library
                          </button>
                        ) : (
                          <button className="btn sm grow" disabled={!!dl} onClick={() => void download(m)}>
                            {m.direct_download ? <Download size={14} /> : <ExternalLink size={14} />}
                            {busy ? "Downloading" : m.direct_download ? "Download" : "Open download page"}
                          </button>
                        )}
                      </div>
                    </div>
                  </article>
                );
              })}
            </div>
          )}
        </div>
      </section>
    </div>
  );
}

function MapThumb({ src }: { src: string | null }) {
  const [failed, setFailed] = useState(false);
  if (!src || failed)
    return (
      <div className="ph">
        <MapIcon size={22} strokeWidth={1.5} />
      </div>
    );
  return <img src={src} alt="" loading="lazy" onError={() => setFailed(true)} />;
}
