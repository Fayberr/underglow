import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Bookmark, Boxes, ChartColumn, Brush, CheckCircle2, CloudSun, Gauge, Image as ImageIcon, Layers, Map as MapIcon, Minus, Plug, RotateCcw, Settings, Square,
  Power, Volleyball, Volume2, X, XCircle, Info, LoaderCircle, Sparkles
} from "lucide-react";
import { api, EPIC_MUST_CLOSE, inTauri, listen, type PlayOutcome } from "../api";
import { setupSummary, gameChangeCount, hasStadiumColors, plural } from "../lib";
import { useApp, type Page } from "../store";

export function Titlebar() {
  const { st, setPage } = useApp();
  const win = inTauri ? getCurrentWindow() : null;
  const install = st?.install;
  const platform = install ? (install.platform === "steam" ? "Steam" : install.platform === "epic" ? "Epic Games" : "Custom folder") : null;
  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="wordmark" data-tauri-drag-region>
        <span className="wordmark-mark" aria-hidden />
        Underglow
      </div>
      <button className="install-chip" onClick={() => setPage("settings")} title={install?.root ?? "Choose your Rocket League folder"}>
        <span className={`dot ${install ? "ok" : "bad"}`} />
        {install ? `Rocket League on ${platform}` : "Rocket League not found"}
      </button>
      <div className="titlebar-spacer" data-tauri-drag-region />
      {win && (
        <div className="win-controls">
          <button className="win-btn" onClick={() => void win.minimize()} aria-label="Minimize"><Minus size={15} /></button>
          <button className="win-btn" onClick={() => void win.toggleMaximize()} aria-label="Maximize"><Square size={12} /></button>
          <button className="win-btn close" onClick={() => void win.close()} aria-label="Close"><X size={16} /></button>
        </div>
      )}
    </header>
  );
}

const NAV: { page: Page; label: string; icon: typeof Boxes }[] = [
  { page: "items", label: "Items", icon: Boxes },
  { page: "decals", label: "Decals", icon: Brush },
  { page: "ball", label: "Ball", icon: Volleyball },
  { page: "boost", label: "Boost", icon: Gauge },
  { page: "pictures", label: "Pictures", icon: ImageIcon },
  { page: "skies", label: "Skies", icon: CloudSun },
  { page: "sounds", label: "Sounds", icon: Volume2 },
  { page: "maps", label: "Maps", icon: MapIcon },
  { page: "plugins", label: "Plugins", icon: Plug },
  { page: "packs", label: "Packs", icon: Layers },
  { page: "presets", label: "Presets", icon: Bookmark },
  { page: "stats", label: "Stats", icon: ChartColumn },
  { page: "misc", label: "Misc", icon: Sparkles },
];

export function Rail() {
  const { page, setPage, setup } = useApp();
  const badge: Partial<Record<Page, number>> = {
    items: setup.swaps.length,
    decals: setup.decals.length,
    pictures: setup.pictures.length,
    skies: (setup.skies.length ? 1 : 0) + (hasStadiumColors(setup) ? 1 : 0),
    sounds: setup.sounds.length,
    packs: setup.customCars?.length ?? 0,
  };
  return (
    <nav className="rail glass" aria-label="Sections">
      {NAV.map(({ page: p, label, icon: Icon }) => (
        <button key={p} className="rail-btn" aria-current={page === p ? "page" : undefined} onClick={() => setPage(p)}>
          <Icon size={19} strokeWidth={1.75} />
          {label}
          {!!badge[p] && <span className="badge num">{badge[p]}</span>}
        </button>
      ))}
      <div className="rail-gap" />
      <button className="rail-btn" aria-current={page === "settings" ? "page" : undefined} onClick={() => setPage("settings")}>
        <Settings size={19} strokeWidth={1.75} />
        Settings
      </button>
    </nav>
  );
}

export function Dock() {
  const { st, setup, refresh, toast, confirm, busy, setBusy, activePreset } = useApp();
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);

  useEffect(() => {
    let off: (() => void) | undefined;
    void listen<{ done: number; total: number; label: string }>("apply-progress", (p) => setProgress({ done: p.done, total: p.total })).then((f) => (off = f));
    return () => off?.();
  }, []);

  useEffect(() => {
    let off: (() => void) | undefined;
    let gone = false;
    void listen<{ ok: boolean; message: string }>("auto-restored", (r) => {
      toast(r.ok ? "ok" : "bad", r.ok ? "Originals restored after your game" : "Could not restore after your game", r.message);
      void refresh();
    }).then((f) => (gone ? f() : (off = f)));
    return () => {
      gone = true;
      off?.();
    };
  }, [toast, refresh]);

  const [working, setWorking] = useState<"online" | "offline" | "restore" | null>(null);

  const modified = st?.modifiedFiles ?? 0;
  const running = !!st?.gameRunning;
  const noInstall = st != null && !st.install;
  let dot = "ok";
  let status = "Original game files";
  if (noInstall) {
    dot = "bad";
    status = "Rocket League not found";
  } else if (running) {
    dot = "warn";
    status = "Rocket League is running";
  } else if (modified > 0) {
    dot = "warn";
    status = `${plural(modified, "game file")} changed`;
  }

  function report(out: PlayOutcome, verb: string) {
    const failed = out.apply?.results.filter((r) => !r.ok) ?? [];
    const notes = out.notes.join(" ");
    toast(failed.length || out.restore?.failed.length ? "bad" : "ok", out.message || verb, notes || undefined);
    if (failed.length) {
      void confirm({
        title: `${plural(failed.length, "change")} could not be applied`,
        body: (
          <ul>
            {failed.map((f, i) => (
              <li key={i}>
                <b style={{ color: "var(--text)" }}>{f.label}</b>: {f.message}
              </li>
            ))}
          </ul>
        ),
        confirm: "OK",
        cancel: "",
      });
    }
  }

  async function run(kind: "online" | "offline" | "restore") {
    const label = kind === "online" ? "Starting online" : kind === "offline" ? "Applying your setup" : "Restoring originals";
    setBusy(label);
    setWorking(kind);
    setProgress(null);
    try {
      for (let attempt = 0; attempt < 2; attempt++) {
        try {
          const out = kind === "online" ? await api.playOnline() : kind === "offline" ? await api.playOffline() : await api.restore();
          report(out, label);
          break;
        } catch (e) {
          const msg = (e as Error).message;
          if (msg === EPIC_MUST_CLOSE && attempt === 0) {
            const ok = await confirm({
              title: "Close the Epic Games Launcher?",
              body: (
                <p>
                  {kind === "offline" ? "Playing offline adds" : "Playing online removes"} the -noeac launch option for Rocket League. Epic only accepts that change while
                  it is closed. Underglow closes it, changes the option and starts the game through Epic again. If Epic runs as administrator, Windows asks you to allow this: choose Yes.
                </p>
              ),
              confirm: "Close Epic and continue",
            });
            if (!ok) break;
            try {
              await api.closeEpic();
            } catch (closeError) {
              toast("bad", "The game was not started", (closeError as Error).message);
              break;
            }
            continue;
          }
          const text = msg === EPIC_MUST_CLOSE ? "The Epic Games Launcher is still open. Right-click its icon next to the clock, choose Exit, then try again." : msg;
          toast("bad", kind === "restore" ? "Restore did not finish" : "The game was not started", text);
          break;
        }
      }
    } finally {
      setBusy(null);
      setWorking(null);
      setProgress(null);
      void refresh();
    }
  }

  async function playOffline() {
    if (st && !st.bakkes.installed) {
      const go = await confirm({
        title: "BakkesMod is not installed",
        body: <p>Your item swaps, decals and maps still work offline. Plugins and AlphaConsole packs need BakkesMod, which you can get from bakkesmod.com.</p>,
        confirm: "Play offline anyway",
      });
      if (!go) return;
    }
    await run("offline");
  }

  const [closing, setClosing] = useState(false);
  async function closeGame() {
    setClosing(true);
    try {
      await api.closeGame();
    } catch (e) {
      toast("bad", "Rocket League did not close", (e as Error).message);
    } finally {
      setClosing(false);
      void refresh();
    }
  }

  const disabled = !!busy || noInstall || running;
  const name = setup.name.trim() || (activePreset ? "Preset" : "Your setup");
  const pct = progress && progress.total ? (progress.done / progress.total) * 100 : null;
  return (
    <div className="dock glass" role="region" aria-label="Play">
      <div className="dock-status">
        <span className={`dot ${dot}`} />
        <div className="text">
          <b>{busy ?? status}</b>
          <span>
            {working === "restore" ? "Putting your game files back" : working ? "The game starts when this is done" : `${name}: ${setupSummary(setup)}`}
          </span>
        </div>
      </div>
      <div className="dock-sep" />
      {running ? (
        <button
          className="btn close-game"
          disabled={closing}
          onClick={() => void closeGame()}
          title="Closes Rocket League so you can change things again"
        >
          {closing ? <LoaderCircle size={15} className="spin" /> : <Power size={15} />}
          {closing ? "Closing" : "Close Rocket League"}
        </button>
      ) : (
        <>
        <button
        className={`btn ghost ${working === "restore" ? "working" : ""}`}
        disabled={disabled || modified === 0}
        onClick={() => void run("restore")}
        title="Put every original game file back"
      >
        {working === "restore" ? <LoaderCircle size={15} className="spin" /> : <RotateCcw size={15} />}
        {working === "restore" ? "Restoring" : "Restore originals"}
        </button>
        <button
        className={`btn offline ${working === "offline" ? "working" : ""}`}
        disabled={disabled}
        onClick={() => void playOffline()}
        title={`Applies ${plural(gameChangeCount(setup), "change")} and starts the game without anti-cheat, with BakkesMod`}
      >
        {working === "offline" && <LoaderCircle size={15} className="spin" />}
        {working === "offline" ? "Preparing" : "Play offline"}
        </button>
        <button
        className={`btn primary ${working === "online" ? "working" : ""}`}
        disabled={disabled}
        onClick={() => void run("online")}
        title={st?.settings.keepSwapsOnline ? "Applies your setup and starts the game with anti-cheat on" : "Starts the game with anti-cheat on and the original files"}
      >
        {working === "online" && <LoaderCircle size={15} className="spin" />}
        {working === "online" ? "Preparing" : "Play online"}
        </button>
        </>
      )}
      {busy && (
        <div className={`progress ${pct == null ? "indeterminate" : ""}`}>
          <div style={{ width: `${pct ?? 30}%` }} />
        </div>
      )}
    </div>
  );
}

/** Offers a found update once per start. It waits while the game runs or another dialog or change is open. */
function UpdatePrompt() {
  const { st, update, installUpdate, updating, busy, confirmState } = useApp();
  const [later, setLater] = useState<string | null>(null);
  if (!st || !update || (!updating && (later === update.version || st.gameRunning || busy || confirmState))) return null;
  return (
    <div className="scrim">
      <div className="dialog glass" role="alertdialog" aria-modal aria-labelledby="update-title">
        <h2 className="title" id="update-title">Underglow {update.version} is available</h2>
        <p>You have {st.version}. Underglow closes, updates itself and opens again. Your setup, presets and settings stay.</p>
        {update.notes && <p className="update-notes">{update.notes}</p>}
        <div className="row end">
          <button className="btn ghost" disabled={updating} onClick={() => setLater(update.version)}>
            Later
          </button>
          <button className="btn primary" autoFocus disabled={updating} onClick={() => void installUpdate()}>
            {updating ? "Downloading" : "Install and restart"}
          </button>
        </div>
      </div>
    </div>
  );
}

export function Overlays() {
  const { toasts, dismiss, confirmState } = useApp();
  return (
    <>
      <UpdatePrompt />
      <div className="toasts" aria-live="polite">
        {toasts.map((t) => (
          <div key={t.id} className={`toast glass ${t.kind}`} onClick={() => dismiss(t.id)}>
            {t.kind === "ok" ? <CheckCircle2 size={16} /> : t.kind === "bad" ? <XCircle size={16} /> : <Info size={16} />}
            <div className="text">
              <b>{t.title}</b>
              {t.detail && <span>{t.detail}</span>}
            </div>
          </div>
        ))}
      </div>
      {confirmState && (
        <div className="scrim" onMouseDown={(e) => e.target === e.currentTarget && confirmState.resolve(false)}>
          <div className="dialog glass" role="alertdialog" aria-modal aria-labelledby="dlg-title">
            <h2 className="title" id="dlg-title">{confirmState.title}</h2>
            <div>{confirmState.body}</div>
            <div className="row end">
              {confirmState.cancel !== "" && (
                <button className="btn ghost" onClick={() => confirmState.resolve(false)}>
                  {confirmState.cancel ?? "Cancel"}
                </button>
              )}
              <button className={`btn ${confirmState.danger ? "danger" : "primary"}`} autoFocus onClick={() => confirmState.resolve(true)}>
                {confirmState.confirm}
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
