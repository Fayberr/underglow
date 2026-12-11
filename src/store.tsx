import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, emptySetup, listen, type AppStateDto, type EditorData, type Item, type Settings, type Setup, type UpdateFound } from "./api";

export type Page = "items" | "decals" | "ball" | "boost" | "pictures" | "skies" | "sounds" | "maps" | "plugins" | "packs" | "presets" | "stats" | "misc" | "settings";

export interface Toast {
  id: number;
  kind: "ok" | "bad" | "info";
  title: string;
  detail?: string;
}

export interface ConfirmOptions {
  title: string;
  body: ReactNode;
  confirm: string;
  cancel?: string;
  danger?: boolean;
}

interface Ctx {
  st: AppStateDto | null;
  items: Item[];
  byId: Map<number, Item>;
  editor: EditorData | null;
  setup: Setup;
  activePreset: string | null;
  page: Page;
  setPage: (p: Page) => void;
  updateSetup: (fn: (s: Setup) => Setup) => void;
  replaceSetup: (s: Setup, presetId: string | null) => void;
  refresh: () => Promise<void>;
  /** Shows a changed setting at once, before the app has saved it and read its state again. */
  patchSettings: (patch: Partial<Settings>) => void;
  /** The button or buttons that put the setup into the game, for UI copy. */
  playButtons: string;
  reloadCatalog: () => Promise<void>;
  toast: (kind: Toast["kind"], title: string, detail?: string) => void;
  toasts: Toast[];
  dismiss: (id: number) => void;
  confirm: (o: ConfirmOptions) => Promise<boolean>;
  confirmState: (ConfirmOptions & { resolve: (v: boolean) => void }) | null;
  setGlow: (color: string | null) => void;
  busy: string | null;
  setBusy: (b: string | null) => void;
  /** A newer Underglow, when one was found. */
  update: UpdateFound | null;
  /** Looks now and returns what it found. Throws when it could not look. */
  checkForUpdate: () => Promise<UpdateFound | null>;
  installUpdate: () => Promise<void>;
  updating: boolean;
}

const AppCtx = createContext<Ctx | null>(null);

export function useApp(): Ctx {
  const c = useContext(AppCtx);
  if (!c) throw new Error("useApp outside provider");
  return c;
}

export function AppProvider({ children }: { children: ReactNode }) {
  const [st, setSt] = useState<AppStateDto | null>(null);
  const [items, setItems] = useState<Item[]>([]);
  const [editor, setEditor] = useState<EditorData | null>(null);
  const [setup, setSetup] = useState<Setup>(emptySetup());
  const [activePreset, setActivePreset] = useState<string | null>(null);
  const [page, setPage] = useState<Page>("items");
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirmState, setConfirmState] = useState<Ctx["confirmState"]>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [update, setUpdate] = useState<UpdateFound | null>(null);
  const [updating, setUpdating] = useState(false);
  const toastId = useRef(0);
  const loaded = useRef(false);

  const toast = useCallback((kind: Toast["kind"], title: string, detail?: string) => {
    const id = ++toastId.current;
    setToasts((t) => [...t.slice(-3), { id, kind, title, detail }]);
    setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), kind === "bad" ? 9000 : 5200);
  }, []);
  const dismiss = useCallback((id: number) => setToasts((t) => t.filter((x) => x.id !== id)), []);

  // Only the newest state read counts, so a slow older one cannot undo a newer change.
  const latest = useRef(0);
  const polling = useRef(false);

  const refresh = useCallback(async () => {
    const mine = ++latest.current;
    try {
      const s = await api.state();
      if (mine !== latest.current) return;
      setSt(s);
      if (!loaded.current) {
        loaded.current = true;
        setSetup(s.setup);
        setActivePreset(s.activePreset);
      }
    } catch (e) {
      toast("bad", "Could not read the app state", (e as Error).message);
    }
  }, [toast]);

  const reloadCatalog = useCallback(async () => {
    const [c, e] = await Promise.all([api.catalog(), api.editorData()]);
    setItems(c);
    setEditor(e);
  }, []);

  useEffect(() => {
    void refresh();
    reloadCatalog().catch((e) => toast("bad", "Could not load the item catalog", (e as Error).message));
    // Never stack polls, and do nothing while the window is out of sight (for example in game).
    const t = setInterval(() => {
      if (polling.current || document.hidden) return;
      polling.current = true;
      void refresh().finally(() => {
        polling.current = false;
      });
    }, 4000);
    return () => clearInterval(t);
  }, [refresh, reloadCatalog, toast]);

  // The game opening or closing is worth knowing within a second, so Play and the update prompt
  // do not wait for the slower state read above. Only the process list is asked for.
  useEffect(() => {
    let inFlight = false;
    const look = async () => {
      if (inFlight || document.hidden) return;
      inFlight = true;
      try {
        const running = await api.gameRunning();
        setSt((prev) => (prev && prev.gameRunning !== running ? { ...prev, gameRunning: running } : prev));
      } catch {
        // A failed look changes nothing; the next one tries again.
      } finally {
        inFlight = false;
      }
    };
    const t = setInterval(() => void look(), 1000);
    // The backend watches every 200 ms and says so the moment the game starts or ends.
    let offEvent: (() => void) | undefined;
    void listen<boolean>("game-running", (running) => {
      setSt((prev) => (prev && prev.gameRunning !== running ? { ...prev, gameRunning: running } : prev));
    }).then((f) => (offEvent = f));
    // Coming back to the window: read right away instead of at the next tick.
    const wake = () => {
      if (document.hidden) return;
      void look();
      void refresh();
    };
    document.addEventListener("visibilitychange", wake);
    window.addEventListener("focus", wake);
    return () => {
      clearInterval(t);
      offEvent?.();
      document.removeEventListener("visibilitychange", wake);
      window.removeEventListener("focus", wake);
    };
  }, [refresh]);

  const checkForUpdate = useCallback(async () => {
    const found = await api.updateCheck();
    setUpdate(found);
    return found;
  }, []);

  // At start and every few hours. Quiet when it fails: being offline is normal.
  const autoUpdates = st?.settings.checkUpdates;
  useEffect(() => {
    if (!autoUpdates) return;
    const look = () => void checkForUpdate().catch(() => undefined);
    const first = setTimeout(look, 2500);
    const again = setInterval(look, 3 * 60 * 60 * 1000);
    return () => {
      clearTimeout(first);
      clearInterval(again);
    };
  }, [autoUpdates, checkForUpdate]);

  const installUpdate = useCallback(async () => {
    setUpdating(true);
    try {
      // On success the installer takes over and this window closes.
      await api.updateInstall();
    } catch (e) {
      toast("bad", "The update was not installed", (e as Error).message);
      setUpdating(false);
    }
  }, [toast]);

  const patchSettings = useCallback((patch: Partial<Settings>) => {
    latest.current++;
    setSt((prev) => (prev ? { ...prev, settings: { ...prev.settings, ...patch } } : prev));
  }, []);

  const persist = useCallback(
    (s: Setup, preset: string | null) => {
      api.saveSetup(s, preset).catch((e) => toast("bad", "Could not save your setup", (e as Error).message));
    },
    [toast],
  );

  const updateSetup = useCallback(
    (fn: (s: Setup) => Setup) => {
      setSetup((prev) => {
        const next = fn(prev);
        persist(next, activePreset);
        return next;
      });
    },
    [persist, activePreset],
  );

  const replaceSetup = useCallback(
    (s: Setup, presetId: string | null) => {
      setSetup(s);
      setActivePreset(presetId);
      persist(s, presetId);
    },
    [persist],
  );

  const confirm = useCallback(
    (o: ConfirmOptions) =>
      new Promise<boolean>((resolve) => {
        setConfirmState({
          ...o,
          resolve: (v) => {
            setConfirmState(null);
            resolve(v);
          },
        });
      }),
    [],
  );

  const setGlow = useCallback((color: string | null) => {
    document.documentElement.style.setProperty("--glow", color ?? "#3a3a44");
  }, []);

  const byId = useMemo(() => new Map(items.map((i) => [i.id, i])), [items]);

  const playButtons = st?.settings.keepSwapsOnline ? "Play offline or Play online" : "Play offline";

  const value: Ctx = {
    playButtons,
    st, items, byId, editor, setup, activePreset, page, setPage, updateSetup, replaceSetup, refresh, patchSettings, reloadCatalog,
    toast, toasts, dismiss, confirm, confirmState, setGlow, busy, setBusy,
    update, checkForUpdate, installUpdate, updating,
  };
  return <AppCtx.Provider value={value}>{children}</AppCtx.Provider>;
}
