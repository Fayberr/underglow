import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, emptySetup, type AppStateDto, type EditorData, type Item, type Setup } from "./api";

export type Page = "items" | "decals" | "ball" | "boost" | "maps" | "plugins" | "packs" | "presets" | "settings";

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
  reloadCatalog: () => Promise<void>;
  toast: (kind: Toast["kind"], title: string, detail?: string) => void;
  toasts: Toast[];
  dismiss: (id: number) => void;
  confirm: (o: ConfirmOptions) => Promise<boolean>;
  confirmState: (ConfirmOptions & { resolve: (v: boolean) => void }) | null;
  setGlow: (color: string | null) => void;
  busy: string | null;
  setBusy: (b: string | null) => void;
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
  const toastId = useRef(0);
  const loaded = useRef(false);

  const toast = useCallback((kind: Toast["kind"], title: string, detail?: string) => {
    const id = ++toastId.current;
    setToasts((t) => [...t.slice(-3), { id, kind, title, detail }]);
    setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), kind === "bad" ? 9000 : 5200);
  }, []);
  const dismiss = useCallback((id: number) => setToasts((t) => t.filter((x) => x.id !== id)), []);

  const refresh = useCallback(async () => {
    try {
      const s = await api.state();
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
    const t = setInterval(() => void refresh(), 4000);
    return () => clearInterval(t);
  }, [refresh, reloadCatalog, toast]);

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

  const value: Ctx = {
    st, items, byId, editor, setup, activePreset, page, setPage, updateSetup, replaceSetup, refresh, reloadCatalog,
    toast, toasts, dismiss, confirm, confirmState, setGlow, busy, setBusy,
  };
  return <AppCtx.Provider value={value}>{children}</AppCtx.Provider>;
}
