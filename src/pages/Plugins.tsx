import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Check, Download, ExternalLink, FileUp, Plug, RefreshCw, Trash2 } from "lucide-react";
import { api, inTauri, ug, type InstalledPlugin, type OnlinePlugin } from "../api";
import { Notice, SearchBox, Stars, Toggle } from "../components/ui";
import { openLink, pickFile } from "../files";
import { fmtBytes, plural } from "../lib";
import { useApp } from "../store";

const norm = (s: string) => s.toLowerCase().replace(/[^a-z0-9]/g, "");

export function PluginsPage() {
  const { st, setup, updateSetup, toast, confirm } = useApp();
  const [tab, setTab] = useState<"installed" | "browse">("installed");
  const [installed, setInstalled] = useState<InstalledPlugin[] | null>(null);
  const [online, setOnline] = useState<OnlinePlugin[] | null>(null);
  const [onlineError, setOnlineError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const requested = useRef(false);
  const refreshingNow = useRef(false);
  const [q, setQ] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const bakkes = st?.bakkes;

  const load = useCallback(async () => {
    try {
      setInstalled(await api.pluginsInstalled());
    } catch (e) {
      setInstalled([]);
      toast("bad", "Could not read your plugins", (e as Error).message);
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
        const saved = await api.pluginsCached().catch(() => null);
        if (saved) {
          setOnline(saved.plugins);
          if (!saved.stale) return;
        }
      }
      setOnline(await api.pluginsOnline(force));
    } catch (e) {
      setOnlineError((e as Error).message);
    } finally {
      refreshingNow.current = false;
      setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    if (bakkes?.installed) void load();
  }, [bakkes?.installed, load]);
  useEffect(() => {
    if (tab === "browse" && !requested.current) void loadOnline(false);
  }, [tab, loadOnline]);

  const remember = setup.plugins != null;
  const haveNames = useMemo(() => new Set((installed ?? []).map((p) => norm(p.name))), [installed]);

  function rememberNow(list: InstalledPlugin[]) {
    updateSetup((s) => ({ ...s, plugins: list.filter((p) => p.enabled).map((p) => p.name) }));
  }

  async function toggle(p: InstalledPlugin, on: boolean) {
    setBusy(p.name);
    try {
      await api.pluginSetEnabled(p.name, on);
      const next = (installed ?? []).map((x) => (x.name === p.name ? { ...x, enabled: on } : x));
      setInstalled(next);
      if (remember) rememberNow(next);
    } catch (e) {
      toast("bad", `Could not ${on ? "turn on" : "turn off"} ${p.name}`, (e as Error).message);
    } finally {
      setBusy(null);
    }
  }

  async function uninstall(p: InstalledPlugin) {
    const ok = await confirm({
      title: `Uninstall ${p.name}?`,
      body: <p>The plugin file is deleted. Its settings stay, so they come back if you install it again.</p>,
      confirm: "Uninstall",
      danger: true,
    });
    if (!ok) return;
    try {
      await api.pluginUninstall(p.name);
      if (remember) updateSetup((s) => ({ ...s, plugins: (s.plugins ?? []).filter((n) => n !== p.name) }));
      await load();
    } catch (e) {
      toast("bad", `Could not uninstall ${p.name}`, (e as Error).message);
    }
  }

  async function install(p: OnlinePlugin) {
    setBusy(p.id);
    try {
      const names = await api.pluginInstall(p.id);
      toast("ok", `${p.title} installed`, names.length ? names.join(", ") : undefined);
      await load();
    } catch (e) {
      toast("bad", `${p.title} did not install`, (e as Error).message);
    } finally {
      setBusy(null);
    }
  }

  async function installZip() {
    const path = await pickFile("Choose a plugin zip", [{ name: "Plugin zip", extensions: ["zip"] }]);
    if (!path) {
      if (!inTauri) toast("info", "Files open in the desktop app");
      return;
    }
    try {
      const names = await api.pluginInstallZip(path);
      toast("ok", names.length ? `Installed ${names.join(", ")}` : "Zip installed");
      await load();
    } catch (e) {
      toast("bad", "That zip could not be installed", (e as Error).message);
    }
  }

  const t = q.toLowerCase();
  const inList = (installed ?? []).filter((p) => !t || p.name.toLowerCase().includes(t));
  const onList = (online ?? []).filter((p) => !t || p.title.toLowerCase().includes(t) || p.author.toLowerCase().includes(t));

  if (bakkes && !bakkes.installed)
    return (
      <div className="page single">
        <section className="page-body">
          <div className="page-head">
            <div className="grow">
              <h1 className="display">Plugins</h1>
              <p className="lede">Plugins add training tools, overlays and stats to Rocket League. They run inside BakkesMod.</p>
            </div>
          </div>
          <div className="empty">
            <b>BakkesMod is not installed</b>
            <span>Install BakkesMod first, start it once, and your plugins show up here.</span>
            <button className="btn sm" onClick={() => void openLink("https://bakkesmod.com")}>
              <ExternalLink size={14} />
              Get BakkesMod
            </button>
          </div>
        </section>
      </div>
    );

  return (
    <div className="page single">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Plugins</h1>
            <p className="lede">BakkesMod plugins only load when you press Play offline. Online, Rocket League starts with anti-cheat and no plugins.</p>
          </div>
          <SearchBox value={q} onChange={setQ} placeholder={tab === "installed" ? "Search your plugins" : "Search Modify"} />
        </div>
        <div className="row" style={{ marginBottom: 14 }}>
          <div className="tabs grow" role="tablist">
            <button role="tab" className="tab" aria-selected={tab === "installed"} onClick={() => setTab("installed")}>
              Installed
              <span className="count">{installed?.length ?? ""}</span>
            </button>
            <button role="tab" className="tab" aria-selected={tab === "browse"} onClick={() => setTab("browse")}>
              Browse Modify
            </button>
          </div>
          {tab === "installed" ? (
            <button className="btn sm" onClick={() => void installZip()}>
              <FileUp size={14} />
              Install from zip
            </button>
          ) : (
            <button className="btn sm ghost" onClick={() => void loadOnline(true)} disabled={refreshing}>
              <RefreshCw size={14} />
              {refreshing ? "Refreshing" : "Refresh"}
            </button>
          )}
        </div>
        <div className="scroll">
          {tab === "installed" ? (
            <div className="split">
              <div className="table">
                {installed == null ? (
                  <p className="small">Reading your plugins</p>
                ) : inList.length ? (
                  inList.map((p) => (
                    <div className="list-row plugin-row" key={p.name}>
                      <span className="plug-icon" aria-hidden>
                        <Plug size={16} />
                      </span>
                      <span className="grow">
                        <b>{p.name}</b>
                        <span className="small">
                          {fmtBytes(p.size)}
                          {p.hasSettings ? ", has settings" : ""}
                        </span>
                      </span>
                      <label className="toggle" title={p.enabled ? "Loads when you play offline" : "Does not load"}>
                        <input type="checkbox" checked={p.enabled} disabled={busy === p.name} onChange={(e) => void toggle(p, e.target.checked)} aria-label={`Load ${p.name}`} />
                        <span className="track" aria-hidden />
                      </label>
                      <button className="btn ghost sm icon" aria-label={`Uninstall ${p.name}`} title="Uninstall" onClick={() => void uninstall(p)}>
                        <Trash2 size={14} />
                      </button>
                    </div>
                  ))
                ) : (
                  <div className="empty">
                    <b>{q ? `No plugins match “${q}”` : "No plugins installed"}</b>
                    {!q && (
                      <button className="btn sm" onClick={() => setTab("browse")}>
                        Browse Modify
                      </button>
                    )}
                  </div>
                )}
              </div>
              <div className="panel stack" style={{ gap: 12 }}>
                <Toggle
                  checked={remember}
                  onChange={(on) => {
                    if (on && installed) rememberNow(installed);
                    else updateSetup((s) => ({ ...s, plugins: null }));
                  }}
                  title="Remember plugin choices in this setup"
                  detail="Presets then switch plugins on and off for you. Turn it off to leave plugins as they are."
                />
                {remember && <span className="small num">{plural(setup.plugins!.length, "plugin")} on in this setup</span>}
              </div>
            </div>
          ) : (
            <>
              {onlineError && <Notice>{onlineError} Press Refresh to retry.</Notice>}
              {online == null && !onlineError && <p className="small">Loading plugins from Modify</p>}
              {online != null && !onList.length && <div className="empty"><b>{q ? `No plugins match “${q}”` : "No plugins available"}</b></div>}
              <div className="cards">
                {onList.map((p) => {
                  const have = haveNames.has(norm(p.title)) || [...haveNames].some((n) => n.length > 4 && norm(p.title).startsWith(n));
                  const pageUrl = p.pageUrl ?? `https://bakkesplugins.com/plugin/${p.id}`;
                  return (
                    <article key={p.id} className="card">
                      <div className="card-art">
                        <PluginThumb src={p.thumb ? ug("wthumb", p.thumb) : null} />
                      </div>
                      <div className="card-body">
                        <h3 className="card-title">{p.title}</h3>
                        {p.author && <span className="small">by {p.author}{p.version && `, ${p.version}`}</span>}
                        <p className="card-desc">{p.description}</p>
                        <div className="meta">
                          <Stars value={p.rating} />
                          <span className="num">
                            <Download size={12} />
                            {p.downloads}
                          </span>
                          {p.updated && <span>Updated {p.updated}</span>}
                        </div>
                        <div className="card-foot">
                          {p.directDownload ? (
                            <button className="btn sm grow" disabled={busy != null} onClick={() => void install(p)}>
                              {have ? <Check size={14} /> : <Download size={14} />}
                              {busy === p.id ? "Installing" : have ? "Reinstall" : "Install"}
                            </button>
                          ) : <span className="small grow">Open on Modify to install</span>}
                          <button
                            className="btn sm ghost icon"
                            aria-label={`Open ${p.title} on Modify`}
                            title="Open on Modify"
                            onClick={() => void openLink(pageUrl)}
                          >
                            <ExternalLink size={14} />
                          </button>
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

function PluginThumb({ src }: { src: string | null }) {
  const [failed, setFailed] = useState<string | null>(null);
  if (!src || failed === src)
    return (
      <div className="ph">
        <Plug size={22} strokeWidth={1.5} />
      </div>
    );
  return <img src={src} alt="" loading="lazy" onError={() => setFailed(src)} />;
}
