import { useCallback, useEffect, useState } from "react";
import { ExternalLink, FileUp, Layers, Trash2 } from "lucide-react";
import { api, inTauri, ug, type AcPack } from "../api";
import { SearchBox, Toggle } from "../components/ui";
import { openLink, pickFile } from "../files";
import { fmtBytes, plural } from "../lib";
import { useApp } from "../store";

export function PacksPage() {
  const { st, setup, updateSetup, toast, confirm, setPage } = useApp();
  const [packs, setPacks] = useState<AcPack[] | null>(null);
  const [q, setQ] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const installed = !!st?.bakkes.installed;

  const load = useCallback(async () => {
    try {
      setPacks(await api.acList());
    } catch (e) {
      setPacks([]);
      toast("bad", "Could not read your AlphaConsole packs", (e as Error).message);
    }
  }, [toast]);

  useEffect(() => {
    if (installed) void load();
  }, [installed, load]);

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

  const t = q.toLowerCase();
  const list = (packs ?? []).filter((p) => !t || p.name.toLowerCase().includes(t) || p.decals.some((d) => d.toLowerCase().includes(t)));

  return (
    <div className="page single">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Packs</h1>
            <p className="lede">AlphaConsole packs add custom decals you pick in game through the AlphaConsole plugin. They load when you play offline.</p>
          </div>
          {installed && <SearchBox value={q} onChange={setQ} placeholder="Search packs and decals" />}
        </div>
        {!installed ? (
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
