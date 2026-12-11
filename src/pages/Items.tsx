import { useEffect, useMemo, useState } from "react";
import { ArrowLeftRight, Trash2 } from "lucide-react";
import { api, type ColorParts, type Item, type SwapOp } from "../api";
import { PaintPicker } from "../components/PaintPicker";
import { ItemArt, ItemGrid, ItemPicker, Notice, Rarity, SearchBox, sortItems, Toggle, type Sort } from "../components/ui";
import { matches, plural, rarityColor, slotLabel, slotNoun, SLOTS } from "../lib";
import { useApp } from "../store";

const UNPAINTED = new Set(["Player Anthem", "Engine Audio", "Player Banner", "Avatar Border", "Paint Finish"]);

export function ItemsPage() {
  const { items, byId, setup, updateSetup, setGlow, toast, playButtons } = useApp();
  const [slot, setSlot] = useState("Body");
  const [q, setQ] = useState("");
  const [sort, setSort] = useState<Sort>("rarity");
  const [sel, setSel] = useState<Item | null>(null);

  const counts = useMemo(() => {
    const m = new Map<string, number>();
    for (const i of items) m.set(i.slot, (m.get(i.slot) ?? 0) + 1);
    return m;
  }, [items]);

  const list = useMemo(() => sortItems(items.filter((i) => i.slot === slot && matches(i, q)), sort), [items, slot, q, sort]);

  const flags = useMemo(() => {
    const m = new Map<number, string>();
    for (const s of setup.swaps) {
      if (s.ownedId === s.shownId) {
        m.set(s.ownedId, "Painted");
        continue;
      }
      m.set(s.ownedId, "Replaced");
      m.set(s.shownId, "Shown");
    }
    return m;
  }, [setup.swaps]);

  useEffect(() => {
    setGlow(sel ? rarityColor(sel.quality) : null);
  }, [sel, setGlow]);
  useEffect(() => () => setGlow(null), [setGlow]);

  return (
    <div className="page">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Items</h1>
            <p className="lede">Pick what you want to see, then the item you own that it should replace. Only you see the change.</p>
          </div>
          <div className="segmented" role="group" aria-label="Sort">
            <button aria-pressed={sort === "rarity"} onClick={() => setSort("rarity")}>Rarest first</button>
            <button aria-pressed={sort === "name"} onClick={() => setSort("name")}>A to Z</button>
          </div>
          <SearchBox value={q} onChange={setQ} placeholder={`Search ${slotLabel(slot).toLowerCase()}`} />
        </div>
        <div className="tabs" role="tablist" style={{ marginBottom: 14 }}>
          {SLOTS.filter((s) => counts.get(s.slot)).map((s) => (
            <button key={s.slot} role="tab" className="tab" aria-selected={slot === s.slot} onClick={() => { setSlot(s.slot); setSel(null); }}>
              {s.label}
              <span className="count">{counts.get(s.slot)}</span>
            </button>
          ))}
        </div>
        {list.length ? (
          <ItemGrid items={list} selected={sel?.id ?? null} onSelect={setSel} flags={flags} />
        ) : (
          <div className="empty">
            <b>{items.length ? `No ${slotLabel(slot).toLowerCase()} match “${q}”` : "Loading the item catalog"}</b>
            {items.length > 0 && <span>Try a shorter name, or search by item id.</span>}
          </div>
        )}
      </section>
      <aside className="inspector" aria-label="Item details">
        {sel ? (
          <SwapEditor key={sel.id} item={sel} candidates={items.filter((i) => i.slot === sel.slot)} />
        ) : (
          <div className="section">
            <h2 className="title">Your swaps</h2>
            <p className="small" style={{ margin: 0 }}>
              Select an item on the left to swap it in. Swaps go into the game when you press {playButtons}.
            </p>
          </div>
        )}
        <hr className="hr" />
        <SwapList
          swaps={setup.swaps}
          byId={byId}
          onSelect={(id) => {
            const it = byId.get(id);
            if (it) {
              setSlot(it.slot);
              setSel(it);
            }
          }}
          onRemove={(owned) => {
            updateSetup((s) => ({ ...s, swaps: s.swaps.filter((x) => x.ownedId !== owned) }));
            toast("ok", "Swap removed");
          }}
        />
      </aside>
    </div>
  );
}

function SwapEditor({ item, candidates }: { item: Item; candidates: Item[] }) {
  const { setup, updateSetup, byId, editor, toast, playButtons } = useApp();
  const existing = setup.swaps.find((s) => s.shownId === item.id);
  const [owned, setOwned] = useState<Item | null>(existing ? byId.get(existing.ownedId) ?? null : null);
  const [paint, setPaint] = useState<string | null>(existing?.paint ?? null);
  const [strip, setStrip] = useState(existing?.stripOwnedPaint ?? true);
  const [picking, setPicking] = useState(false);
  const [second, setSecond] = useState(existing?.second ?? null);
  const [glow, setGlowAmount] = useState(existing?.glow ?? 1);
  const [parts, setParts] = useState<ColorParts | null>(null);
  const replacedBy = setup.swaps.find((s) => s.ownedId === item.id);
  const paintable = !UNPAINTED.has(item.slot);
  const colored = paint != null || second != null;
  const glows = !!parts?.supportsGlow && colored;

  useEffect(() => {
    if (!paintable || !item.present) return;
    let gone = false;
    // Without the parts the item can still be painted in one color.
    api.colorParts(item.id).then((p) => !gone && setParts(p), () => {});
    return () => {
      gone = true;
    };
  }, [item.id, item.present, paintable]);

  function save() {
    if (!owned) return;
    const op: SwapOp = {
      ownedId: owned.id,
      shownId: item.id,
      paint: paintable ? paint : null,
      stripOwnedPaint: strip,
      second: paintable ? second : null,
      glow: paintable && glows && glow !== 1 ? glow : null,
    };
    updateSetup((s) => ({ ...s, swaps: [...s.swaps.filter((x) => x.ownedId !== owned.id && x.shownId !== item.id), op] }));
    const same = owned.id === item.id;
    toast("ok", same ? (existing ? "Look updated" : "Look added") : (existing ? "Swap updated" : "Swap added"),
      same ? `${item.product} keeps its place in your garage, with the new look, after ${playButtons}.` : `${item.product} shows in place of ${owned.product} after ${playButtons}.`);
  }

  return (
    <>
      <div className="stage" style={{ ["--rc" as string]: rarityColor(item.quality) }}>
        <ItemArt id={item.id} alt={item.product} />
      </div>
      <div className="section" style={{ gap: 6 }}>
        <h2 className="item-name">{item.product}</h2>
        <div className="row">
          <Rarity quality={item.quality} />
          <span className="small">{slotLabel(item.slot)}</span>
          <span className="small num">ID {item.id}</span>
        </div>
        {!item.present && <Notice>This item's file is not in your game version, so it cannot be swapped in.</Notice>}
        {replacedBy && replacedBy.shownId === item.id && (
          <Notice kind="info">
            This is the item itself, so it keeps its name and place in your garage. Only you see the new look.
          </Notice>
        )}
        {replacedBy && replacedBy.shownId !== item.id && (
          <Notice kind="info">
            You own this {slotNoun(item.slot)}. In game it currently shows {byId.get(replacedBy.shownId)?.product ?? "another item"}.
          </Notice>
        )}
      </div>

      <div className="section">
        <div className="section-head">
          <h3 className="section-title">Replace which {slotNoun(item.slot)} you own</h3>
        </div>
        <div style={{ position: "relative" }}>
          <button className="pick" onClick={() => setPicking((p) => !p)} aria-haspopup="dialog">
            {owned ? <ItemArt id={owned.id} /> : <span className="ph" />}
            <span className="pick-text grow">
              <b>{owned ? owned.product : `Choose your ${slotNoun(item.slot)}`}</b>
              <span className="small">{owned ? "Your item, equip it in game" : "The one you have equipped in game"}</span>
            </span>
            <ArrowLeftRight size={15} className="muted" />
          </button>
          {picking && (
            <ItemPicker
              title={`Your ${slotNoun(item.slot)}`}
              items={candidates}
              onClose={() => setPicking(false)}
              onPick={(i) => {
                setOwned(i);
                setPicking(false);
              }}
            />
          )}
        </div>
        {owned && owned.id === item.id && (
          <Notice kind="info">
            Same item. It stays exactly where it is in your garage, only the look changes for you.
          </Notice>
        )}
      </div>

      {paintable && editor && (
        <div className="section">
          <div className="section-head">
            <h3 className="section-title">Paint</h3>
            <span className="small">{paint ?? "Unpainted"}</span>
          </div>
          <PaintPicker paints={editor.paints} value={paint} onChange={setPaint} noneLabel="Unpainted" label="paint color" />
          <Toggle checked={strip} onChange={setStrip} title="Ignore my item's paint" detail="Stops the paint on the item you own from tinting this one." />
        </div>
      )}

      {paintable && editor && !!parts?.others.length && (
        <div className="section">
          <div className="section-head">
            <h3 className="section-title">Second color</h3>
            <span className="small">{second ? `${second.label}, ${second.paint}` : "Off"}</span>
          </div>
          <select
            className="input"
            aria-label="Part for the second color"
            value={second?.param ?? ""}
            onChange={(e) => {
              const part = parts.others.find((p) => p.param === e.target.value);
              setSecond(part ? { param: part.param, label: part.label, paint: second?.paint ?? part.hex } : null);
            }}
          >
            <option value="">No second color</option>
            {parts.others.map((p) => (
              <option key={p.param} value={p.param}>
                {p.label}
              </option>
            ))}
          </select>
          {second && <PaintPicker paints={editor.paints} value={second.paint} onChange={(v) => setSecond(v ? { ...second, paint: v } : null)} label="second color" />}
        </div>
      )}

      {glows && (
        <div className="section">
          <div className="section-head">
            <h3 className="section-title">Glow strength</h3>
            <span className="small num">{Math.round(glow * 100)}%</span>
          </div>
          <input type="range" className="slider" aria-label="Glow strength" min={20} max={300} step={10} value={Math.round(glow * 100)} onChange={(e) => setGlowAmount(Number(e.target.value) / 100)} />
        </div>
      )}

      <div className="row">
        <button className="btn primary grow" disabled={!owned || !item.present} onClick={save}>
          {existing ? "Update swap" : "Add swap"}
        </button>
        {existing && (
          <button
            className="btn icon danger"
            aria-label="Remove swap"
            title="Remove swap"
            onClick={() => {
              updateSetup((s) => ({ ...s, swaps: s.swaps.filter((x) => x.shownId !== item.id) }));
              setOwned(null);
            }}
          >
            <Trash2 size={15} />
          </button>
        )}
      </div>
    </>
  );
}

function SwapList({ swaps, byId, onSelect, onRemove }: { swaps: SwapOp[]; byId: Map<number, Item>; onSelect: (id: number) => void; onRemove: (owned: number) => void }) {
  if (!swaps.length) return <p className="small" style={{ margin: 0 }}>No swaps yet.</p>;
  return (
    <div className="section">
      <div className="section-head">
        <h3 className="section-title">In your setup</h3>
        <span className="small num">{plural(swaps.length, "swap")}</span>
      </div>
      <div className="table">
        {swaps.map((s) => {
          const shown = byId.get(s.shownId);
          const owned = byId.get(s.ownedId);
          return (
            <div className="list-row" key={s.ownedId}>
              <ItemArt id={s.shownId} />
              <button className="grow" style={{ background: "none", border: 0, padding: 0, textAlign: "left", cursor: "pointer" }} onClick={() => onSelect(s.shownId)}>
                <b>{shown?.product ?? `Item ${s.shownId}`}</b>
                <span className="small">
                  {owned && owned.id === s.shownId ? "same item" : `on ${owned?.product ?? `item ${s.ownedId}`}`}
                  {s.paint ? `, ${s.paint}` : ""}
                  {s.second ? `, ${s.second.paint} ${s.second.label.toLowerCase()}` : ""}
                </span>
              </button>
              <button className="btn ghost sm icon" aria-label="Remove swap" title="Remove swap" onClick={() => onRemove(s.ownedId)}>
                <Trash2 size={14} />
              </button>
            </div>
          );
        })}
      </div>
    </div>
  );
}
