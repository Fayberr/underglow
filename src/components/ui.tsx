import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { AlertTriangle, Info, Search, X } from "lucide-react";
import { ug, type Item } from "../api";
import { matches, rarityColor, rarityLabel, rarityRank } from "../lib";

export function Toggle(props: { checked: boolean; onChange: (v: boolean) => void; title: string; detail?: ReactNode; disabled?: boolean }) {
  return (
    <label className="toggle" style={props.disabled ? { opacity: 0.5, cursor: "default" } : undefined}>
      <input type="checkbox" checked={props.checked} disabled={props.disabled} onChange={(e) => props.onChange(e.target.checked)} />
      <span className="track" aria-hidden />
      <span className="text">
        <b>{props.title}</b>
        {props.detail && <span className="small">{props.detail}</span>}
      </span>
    </label>
  );
}

export function Notice({ children, kind = "warn" }: { children: ReactNode; kind?: "warn" | "info" }) {
  return (
    <div className={`notice ${kind === "info" ? "info" : ""}`}>
      {kind === "warn" ? <AlertTriangle size={15} /> : <Info size={15} />}
      <div>{children}</div>
    </div>
  );
}

export function SearchBox({ value, onChange, placeholder, width }: { value: string; onChange: (v: string) => void; placeholder: string; width?: number }) {
  return (
    <div className="search" style={width ? { width } : undefined}>
      <Search size={15} />
      <input className="input" value={value} placeholder={placeholder} onChange={(e) => onChange(e.target.value)} spellCheck={false} aria-label={placeholder} />
    </div>
  );
}

export function Rarity({ quality }: { quality: string }) {
  return (
    <span className="rarity" style={{ ["--rc" as string]: rarityColor(quality) }}>
      {rarityLabel(quality)}
    </span>
  );
}

/** Item art from the game files, with a quiet placeholder when there is none. */
export function ItemArt({ id, alt = "" }: { id: number; alt?: string }) {
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [id]);
  if (failed) return <div className="missing" aria-hidden />;
  return <img src={ug("icon", id)} alt={alt} loading="lazy" decoding="async" draggable={false} onError={() => setFailed(true)} />;
}

export function ItemTile({ item, selected, onClick, flag, sub }: { item: Item; selected: boolean; onClick: () => void; flag?: string; sub?: string }) {
  return (
    <button
      className={`tile ${item.present ? "" : "dim"}`}
      aria-selected={selected}
      onClick={onClick}
      style={{ ["--rc" as string]: rarityColor(item.quality) }}
      title={item.present ? item.product : `${item.product} (not in this game version)`}
    >
      <div className="tile-art">
        <ItemArt id={item.id} />
        {flag && <span className="tile-flag">{flag}</span>}
      </div>
      <div className="tile-rarity" />
      <div className="tile-meta">
        <span className="tile-name">{item.car ? item.product.slice(item.car.length + 1).trim() : item.product}</span>
        <span className="tile-sub">{sub ?? rarityLabel(item.quality)}</span>
      </div>
    </button>
  );
}

export type Sort = "rarity" | "name";

export function sortItems(list: Item[], sort: Sort): Item[] {
  const out = [...list];
  if (sort === "name") out.sort((a, b) => a.product.localeCompare(b.product));
  else out.sort((a, b) => rarityRank(a.quality) - rarityRank(b.quality) || a.product.localeCompare(b.product));
  return out;
}

/** Virtualized grid so 3,000 decals scroll as smoothly as 30. */
export function ItemGrid({ items, selected, onSelect, flags }: { items: Item[]; selected: number | null; onSelect: (i: Item) => void; flags?: Map<number, string> }) {
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(800);
  useLayoutEffect(() => {
    if (!ref.current) return;
    const ro = new ResizeObserver((e) => setWidth(e[0].contentRect.width));
    ro.observe(ref.current);
    return () => ro.disconnect();
  }, []);
  const gap = 10;
  const cols = Math.max(2, Math.floor((width + gap) / (138 + gap)));
  const tileW = (width - gap * (cols - 1)) / cols;
  const rowH = tileW + 2 + 50 + gap;
  const rows = Math.ceil(items.length / cols);
  const v = useVirtualizer({ count: rows, getScrollElement: () => ref.current, estimateSize: () => rowH, overscan: 3 });
  useEffect(() => v.measure(), [rowH, v]);

  return (
    <div className="scroll" ref={ref}>
      <div style={{ height: v.getTotalSize(), position: "relative" }}>
        {v.getVirtualItems().map((r) => (
          <div
            key={r.key}
            style={{ position: "absolute", top: 0, left: 0, right: 0, transform: `translateY(${r.start}px)`, display: "grid", gridTemplateColumns: `repeat(${cols}, 1fr)`, gap }}
          >
            {items.slice(r.index * cols, r.index * cols + cols).map((it) => (
              <ItemTile key={it.id} item={it} selected={it.id === selected} onClick={() => onSelect(it)} flag={flags?.get(it.id)} />
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}

/** A compact searchable item list in a glass popover, for "which item do you own". */
export function ItemPicker({ items, onPick, onClose, title }: { items: Item[]; onPick: (i: Item) => void; onClose: () => void; title: string }) {
  const [q, setQ] = useState("");
  const ref = useRef<HTMLDivElement>(null);
  const list = useMemo(() => sortItems(items.filter((i) => matches(i, q)), "name").slice(0, 200), [items, q]);
  useEffect(() => {
    const onDoc = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose();
    };
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    setTimeout(() => document.addEventListener("mousedown", onDoc), 0);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDoc);
      document.removeEventListener("keydown", onKey);
    };
  }, [onClose]);
  return (
    <div className="popover glass" ref={ref} role="dialog" aria-label={title} style={{ right: 0, top: "calc(100% + 6px)" }}>
      <div className="row">
        <b className="grow" style={{ fontSize: 13, paddingLeft: 4 }}>{title}</b>
        <button className="btn ghost sm icon" onClick={onClose} aria-label="Close"><X size={14} /></button>
      </div>
      <input className="input" autoFocus placeholder="Search by name" value={q} onChange={(e) => setQ(e.target.value)} />
      <div className="popover-list">
        {list.map((i) => (
          <button key={i.id} className="popover-item" onClick={() => onPick(i)}>
            <ItemArt id={i.id} />
            <span>
              <b>{i.product}</b>
              <Rarity quality={i.quality} />
            </span>
          </button>
        ))}
        {!list.length && <span className="small" style={{ padding: 8 }}>Nothing matches “{q}”</span>}
      </div>
    </div>
  );
}

export function Stars({ value }: { value: number | null }) {
  if (value == null) return null;
  return <span className="num" title={`${value.toFixed(1)} out of 5`}>{value.toFixed(1)} rating</span>;
}
