import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Check, Download, ExternalLink, FileUp, Heart, Map as MapIcon, RefreshCw, Star, Trash2 } from "lucide-react";
import { api, inTauri, listen, ug, type LibraryMap, type OnlineMap } from "../api";
import { Notice, SearchBox } from "../components/ui";
import { openLink, pickFile } from "../files";
import { useApp } from "../store";

export function MapsPage() {
  const { setup, updateSetup, toast, confirm } = useApp();
  const [tab, setTab] = useState<"library" | "browse">("library");
  const [library, setLibrary] = useState<LibraryMap[] | null>(null);
  const [online, setOnline] = useState<OnlineMap[] | null>(null);
  const [onlineError, setOnlineError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const requested = useRef(false);
  const refreshingNow = useRef(false);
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
    if (refreshingNow.current) return;
    requested.current = true;
    refreshingNow.current = true;
    setRefreshing(true);
    setOnlineError(null);
    try {
      if (!force) {
        const saved = await api.workshopCached().catch(() => null);
        if (saved?.items.length) {
          setOnline(saved.items);
          if (!saved.stale) return;
        }
      }
      const result = await api.workshopOnline(force);
      setOnline(result.items);
      setOnlineError(result.warning);
    } catch (e) {
      setOnlineError((e as Error).message);
    } finally {
      refreshingNow.current = false;
      setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    void loadLibrary();
  }, [loadLibrary]);
  useEffect(() => {
    if (tab === "browse" && !requested.current) void loadOnline(false);
  }, [tab, loadOnline]);
  useEffect(() => {
    let off: (() => void) | undefined;
    void listen<{ name: string; done: number; total: number; message: string }>("workshop-progress", setDl).then((f) => (off = f));
    return () => off?.();
  }, []);

  const have = useMemo(() => new Set((library ?? []).map((m) => m.name.toLowerCase())), [library]);
  const t = q.toLowerCase();
  const libList = (library ?? []).filter((m) => !t || m.name.toLowerCase().includes(t));
  const onList = (online ?? []).filter((m) => !t || m.name.toLowerCase().includes(t) || m.source.toLowerCase().includes(t) || m.author?.toLowerCase().includes(t));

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
            <p className="lede">Workshop maps load in place of Underpass in free play. Pick one for your setup, then open Underpass offline.</p>
          </div>
          <SearchBox value={q} onChange={setQ} placeholder={tab === "library" ? "Search your maps" : "Search the workshop"} />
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
          </div>
          {tab === "library" ? (
            <button className="btn sm" onClick={() => void importFile()}>
              <FileUp size={14} />
              Add from file
            </button>
          ) : (
            <button className="btn sm ghost" onClick={() => void loadOnline(true)} disabled={refreshing}>
              <RefreshCw size={14} />
              {refreshing ? "Refreshing" : "Refresh"}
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
          {tab === "library" ? (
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
          ) : (
            <>
              {onlineError && <Notice>{onlineError} Press Refresh to retry.</Notice>}
              {online == null && !onlineError && <p className="small">Loading workshop maps</p>}
              {online != null && !onList.length && <div className="empty"><b>{q ? `No maps match “${q}”` : "No workshop maps available"}</b></div>}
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
                          <span>{m.source}{m.author && ` · ${m.author}`}</span>
                          <span className="num">
                            <Download size={12} />
                            {m.downloads.toLocaleString()}
                          </span>
                          {m.rating != null ? (
                            <span className="num"><Star size={12} />{m.rating.toFixed(1)}</span>
                          ) : m.likes > 0 && (
                            <span className="num"><Heart size={12} />{m.likes.toLocaleString()}</span>
                          )}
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
                          {m.direct_download && (m.source === "Modify" || m.source === "BakkesPlugins") && (
                            <button className="btn sm ghost icon" aria-label={`Open ${m.name} on Modify`} title="Open on Modify" onClick={() => void openLink(m.download_url)}>
                              <ExternalLink size={14} />
                            </button>
                          )}
                        </div>
                      </div>
                    </article>
                  );
                })}
              </div>
            </>
          )}
        </div>
      </section>
    </div>
  );
}

function MapThumb({ src }: { src: string | null }) {
  const [failed, setFailed] = useState<string | null>(null);
  if (!src || failed === src)
    return (
      <div className="ph">
        <MapIcon size={22} strokeWidth={1.5} />
      </div>
    );
  return <img src={src} alt="" loading="lazy" onError={() => setFailed(src)} />;
}
