import { useState } from "react";
import { FolderOpen, RefreshCw } from "lucide-react";
import { api, type Install, type Settings } from "../api";
import { GraphicsPanel } from "../components/GraphicsPanel";
import { Notice, Toggle } from "../components/ui";
import { openLink, pickFile, pickFolder, reveal } from "../files";
import { useApp } from "../store";

const platformName = (p: Install["platform"]) => (p === "steam" ? "Steam" : p === "epic" ? "Epic Games" : "Custom folder");

export function SettingsPage() {
  const { st, refresh, patchSettings, reloadCatalog, toast, update, checkForUpdate, installUpdate, updating } = useApp();
  const [found, setFound] = useState<Install[] | null>(null);
  const [looking, setLooking] = useState(false);
  /** Set after a look that found nothing, so "newest" is only said when it was checked. */
  const [newest, setNewest] = useState(false);
  if (!st) return null;
  const s = st.settings;

  async function save(patch: Partial<Settings>) {
    patchSettings(patch);
    try {
      await api.saveSettings({ ...s, ...patch });
      await refresh();
      if ("onlineIcons" in patch) await reloadCatalog();
    } catch (e) {
      toast("bad", "Could not save the setting", (e as Error).message);
      await refresh();
    }
  }

  async function choose(path: string) {
    try {
      const i = await api.setInstall(path);
      toast("ok", `Using Rocket League on ${platformName(i.platform)}`);
      setFound(null);
      await refresh();
      await reloadCatalog();
    } catch (e) {
      toast("bad", "That folder is not a Rocket League install", (e as Error).message);
    }
  }

  async function chooseFolder() {
    const path = await pickFolder("Choose your Rocket League folder");
    if (path) await choose(path);
  }

  async function scan() {
    try {
      const list = await api.findInstalls();
      setFound(list);
      if (!list.length) toast("info", "No Rocket League install found", "Choose the folder yourself.");
    } catch (e) {
      toast("bad", "The search did not finish", (e as Error).message);
    }
  }

  async function lookForUpdate() {
    setLooking(true);
    try {
      setNewest(!(await checkForUpdate()));
    } catch (e) {
      toast("bad", "Could not check for updates", (e as Error).message);
    }
    setLooking(false);
  }

  async function chooseBakkes() {
    const path = await pickFile("Find BakkesMod.exe", [{ name: "BakkesMod", extensions: ["exe"] }]);
    if (path) await save({ bakkesExe: path });
  }

  return (
    <div className="page single">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Settings</h1>
          </div>
        </div>
        <div className="scroll">
          <div className="settings">
            <section className="panel section">
              <h2 className="title">Rocket League</h2>
              {st.install ? (
                <dl className="kv">
                  <dt>Store</dt>
                  <dd>{platformName(st.install.platform)}</dd>
                  <dt>Folder</dt>
                  <dd>{st.install.root}</dd>
                </dl>
              ) : (
                <Notice>Rocket League was not found. Choose its folder, the one with TAGame and Binaries inside.</Notice>
              )}
              <div className="row wrap">
                <button className="btn" onClick={() => void chooseFolder()}>
                  <FolderOpen size={15} />
                  Choose folder
                </button>
                <button className="btn ghost" onClick={() => void scan()}>
                  <RefreshCw size={15} />
                  Search again
                </button>
              </div>
              {found && found.length > 0 && (
                <div className="table">
                  {found.map((i) => (
                    <div className="list-row" key={i.root}>
                      <span className="grow">
                        <b>{platformName(i.platform)}</b>
                        <span className="small">{i.root}</span>
                      </span>
                      {st.install?.root === i.root ? (
                        <span className="small">In use</span>
                      ) : (
                        <button className="btn sm" onClick={() => void choose(i.root)}>
                          Use this
                        </button>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </section>

            <section className="panel section">
              <h2 className="title">Playing</h2>
              <Toggle
                checked={s.keepSwapsOnline}
                onChange={(v) => void save({ keepSwapsOnline: v })}
                title="Keep my changes when playing online"
                detail="Play online then puts your item swaps, decals, ball, boost meter and pictures into the game before starting it. Maps and arenas always go back to original online, because the server checks their version and refuses the match otherwise."
              />
              {s.keepSwapsOnline && (
                <Notice>
                  Changed game files online are against Psyonix's rules and can get an account banned. Switch this off if you do not want that risk.
                </Notice>
              )}
              <Toggle
                checked={s.restoreAfterGame}
                onChange={(v) => void save({ restoreAfterGame: v })}
                title="Restore originals when I close the game"
                detail="After a game you started here, your original files come back by themselves. Underglow has to stay open."
              />
              <Toggle
                checked={s.startBakkesOffline}
                onChange={(v) => void save({ startBakkesOffline: v })}
                title="Start BakkesMod with Play offline"
                detail="BakkesMod loads your plugins and AlphaConsole packs."
              />
              <div className="row">
                <span className="grow small">{s.bakkesExe ?? st.bakkes.injector ?? "BakkesMod.exe was not found"}</span>
                <button className="btn sm" onClick={() => void chooseBakkes()}>
                  Find BakkesMod.exe
                </button>
                {s.bakkesExe && (
                  <button className="btn sm ghost" onClick={() => void save({ bakkesExe: null })}>
                    Use the default
                  </button>
                )}
              </div>
              {st.install?.platform === "epic" && (
                <span className="small">
                  Epic launch option -noeac is {st.epicNoeac ? "on, set by Play offline" : "off"}.
                </span>
              )}
            </section>

            <GraphicsPanel />

            <section className="panel section">
              <h2 className="title">Item pictures</h2>
              <Toggle
                checked={s.onlineIcons}
                onChange={(v) => void save({ onlineIcons: v })}
                title="Download missing item pictures"
                detail="Some items have no picture in the game files. Underglow can fetch those once and keep them."
              />
            </section>

            <section className="panel section">
              <h2 className="title">About</h2>
              <dl className="kv">
                <dt>Version</dt>
                <dd className="num">{st.version}</dd>
                <dt>Data folder</dt>
                <dd>
                  <button className="link" onClick={() => void reveal(st.dataDir)}>
                    {st.dataDir}
                  </button>
                </dd>
              </dl>
              <div className="row">
                <span className="grow small" aria-live="polite">
                  {update ? `Version ${update.version} is available.` : newest ? "You have the newest version." : ""}
                </span>
                {update ? (
                  <button className="btn sm primary" disabled={updating} onClick={() => void installUpdate()}>
                    {updating ? "Downloading" : "Install and restart"}
                  </button>
                ) : (
                  <button className="btn sm" disabled={looking} onClick={() => void lookForUpdate()}>
                    {looking ? "Checking" : "Check for updates"}
                  </button>
                )}
              </div>
              <Toggle
                checked={s.checkUpdates}
                onChange={(v) => void save({ checkUpdates: v })}
                title="Check for updates by itself"
                detail="Underglow asks GitHub for a newer version when it starts and every few hours. Nothing is installed without your OK."
              />
              <p className="small" style={{ margin: 0 }}>
                Underglow changes game files only on your PC and only for you. Restore originals puts every file back. The file engine is based on{" "}
                <button className="link" onClick={() => void openLink("https://github.com/c1yq/RL-Swapper")}>
                  RL Swapper by c1ya
                </button>
                , used under the MIT license.
              </p>
            </section>
          </div>
        </div>
      </section>
    </div>
  );
}
