import { useEffect, useMemo, useState } from "react";
import { ImagePlus, Trash2 } from "lucide-react";
import { api, ug, type Item, type LoadingOp } from "../api";
import { useImageImport } from "../components/useImageImport";
import { ItemGrid, Notice, Rarity, SearchBox, sortItems, Toggle } from "../components/ui";
import { matches, rarityColor } from "../lib";
import { useApp } from "../store";

type Kind = "Player Banner" | "Avatar Border" | "Antenna" | "loading";

const KINDS: { kind: Kind; label: string; noun: string; hint: string }[] = [
  { kind: "Player Banner", label: "Banners", noun: "banner", hint: "A wide picture works best, about four times as wide as it is tall." },
  { kind: "Avatar Border", label: "Borders", noun: "border", hint: "Your picture sits inside the frame of the border. A square picture works best." },
  { kind: "Antenna", label: "Antenna flags", noun: "antenna", hint: "Your picture flies as a flag on this antenna." },
  { kind: "loading", label: "Loading screen", noun: "loading screen", hint: "A 16:9 picture fills the screen." },
];

export function PicturesPage() {
  const { items, setup, setGlow } = useApp();
  const [kind, setKind] = useState<Kind>("Player Banner");
  const [q, setQ] = useState("");
  const [sel, setSel] = useState<Item | null>(null);
  const info = KINDS.find((k) => k.kind === kind)!;
  const list = useMemo(() => sortItems(items.filter((i) => i.slot === kind && matches(i, q)), "name"), [items, kind, q]);
  const flags = useMemo(() => new Map(setup.pictures.map((p) => [p.itemId, "Custom"])), [setup.pictures]);

  useEffect(() => {
    setGlow(sel ? rarityColor(sel.quality) : null);
  }, [sel, setGlow]);
  useEffect(() => () => setGlow(null), [setGlow]);

  const tabs = (
    <div className="segmented" role="group" aria-label="What gets your picture" style={{ alignSelf: "flex-start", marginBottom: 14 }}>
      {KINDS.map((k) => (
        <button
          key={k.kind}
          aria-pressed={k.kind === kind}
          onClick={() => {
            setKind(k.kind);
            setSel(null);
            setQ("");
          }}
        >
          {k.label}
        </button>
      ))}
    </div>
  );
  const head = (
    <div className="page-head">
      <div className="grow">
        <h1 className="display">Pictures</h1>
        <p className="lede">
          {kind === "loading"
            ? "Show your own picture while the game loads."
            : `Pick the ${info.noun} you have equipped and give it your own picture.`}
        </p>
      </div>
      {kind !== "loading" && <SearchBox value={q} onChange={setQ} placeholder={`Search ${info.label.toLowerCase()}`} />}
    </div>
  );

  if (kind === "loading") return <LoadingScreen head={head} tabs={tabs} />;

  return (
    <div className="page">
      <section className="page-body">
        {head}
        {tabs}
        {list.length ? (
          <ItemGrid items={list} selected={sel?.id ?? null} onSelect={setSel} flags={flags} />
        ) : (
          <div className="empty">
            <b>{items.length ? "Nothing found" : "Loading items"}</b>
          </div>
        )}
      </section>
      <aside className="inspector" aria-label="Picture editor">
        {sel ? (
          <ItemPictureEditor key={sel.id} item={sel} hint={info.hint} />
        ) : (
          <div className="section">
            <h2 className="title">{info.label}</h2>
            <p className="small" style={{ margin: 0 }}>Select the {info.noun} you have equipped in the game. {info.hint}</p>
          </div>
        )}
        <hr className="hr" />
        <PictureList onOpen={(it) => { setKind(it.slot as Kind); setSel(it); }} />
      </aside>
    </div>
  );
}

function ItemPictureEditor({ item, hint }: { item: Item; hint: string }) {
  const { setup, updateSetup, toast, playButtons } = useApp();
  const existing = setup.pictures.find((p) => p.itemId === item.id);
  const [image, setImage] = useState<string | null>(existing?.image ?? null);
  const { working, importImage } = useImageImport(setImage);

  const remove = () => updateSetup((s) => ({ ...s, pictures: s.pictures.filter((p) => p.itemId !== item.id) }));

  return (
    <>
      <PicturePreview item={item} image={image} />
      <div className="section" style={{ gap: 6 }}>
        <h2 className="item-name">{item.product}</h2>
        <Rarity quality={item.quality} />
        <span className="small">{working ?? hint}</span>
        {!item.present && <Notice>This item's file is not in your game version, so it cannot be changed.</Notice>}
      </div>
      <button className="btn" onClick={() => void importImage("Choose your picture")} disabled={!!working}>
        <ImagePlus size={15} />
        Import picture
      </button>
      <div className="row">
        <button
          className="btn primary grow"
          disabled={!image || image === existing?.image || !item.present}
          onClick={() => {
            updateSetup((s) => ({ ...s, pictures: [...s.pictures.filter((p) => p.itemId !== item.id), { itemId: item.id, image: image! }] }));
            toast("ok", existing ? "Picture updated" : "Picture added", `Equip ${item.product} to see it after ${playButtons}.`);
          }}
        >
          {existing ? "Update picture" : "Add to setup"}
        </button>
        {existing && (
          <button className="btn icon danger" aria-label="Remove picture" title="Remove picture" onClick={() => { remove(); setImage(null); }}>
            <Trash2 size={15} />
          </button>
        )}
      </div>
    </>
  );
}

/** The picture in the shape the game will show it. Borders are drawn by the app from the game's own art. */
function PicturePreview({ item, image }: { item: Item; image: string | null }) {
  const [framed, setFramed] = useState<string | null>(null);
  const border = item.slot === "Avatar Border";

  useEffect(() => {
    setFramed(null);
    if (!border || !image) return;
    let url: string | null = null;
    let gone = false;
    api
      .borderPreview(item.id, image)
      .then((bytes) => {
        if (gone || !bytes) return;
        url = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
        setFramed(url);
      })
      .catch(() => {});
    return () => {
      gone = true;
      if (url) URL.revokeObjectURL(url);
    };
  }, [border, image, item.id]);

  const art = image ? ug("asset", image) : null;
  return (
    <div className="stage" style={{ ["--rc" as string]: rarityColor(item.quality) }}>
      {!art ? (
        <img src={ug("icon", item.id)} alt="" />
      ) : item.slot === "Player Banner" ? (
        <div className="shape banner">
          <img src={art} alt="Your banner" />
        </div>
      ) : item.slot === "Antenna" ? (
        <div className="shape flag">
          <img src={art} alt="Your flag" />
        </div>
      ) : (
        <div className="shape avatar">
          <img src={framed ?? art} alt="Your picture in the border" />
        </div>
      )}
    </div>
  );
}

function PictureList({ onOpen }: { onOpen: (item: Item) => void }) {
  const { setup, updateSetup, byId } = useApp();
  if (!setup.pictures.length) return <p className="small" style={{ margin: 0 }}>No pictures in your setup yet.</p>;
  return (
    <div className="section">
      <h3 className="section-title">In your setup</h3>
      <div className="table">
        {setup.pictures.map((p) => {
          const it = byId.get(p.itemId);
          return (
            <div className="list-row" key={p.itemId}>
              <img src={ug("asset", p.image)} alt="" />
              <button className="grow plain" onClick={() => it && onOpen(it)}>
                <b>{it?.product ?? `Item ${p.itemId}`}</b>
                <span className="small">{it?.slot ?? ""}</span>
              </button>
              <button
                className="btn ghost sm icon"
                aria-label="Remove picture"
                title="Remove picture"
                onClick={() => updateSetup((s) => ({ ...s, pictures: s.pictures.filter((x) => x.itemId !== p.itemId) }))}
              >
                <Trash2 size={14} />
              </button>
            </div>
          );
        })}
      </div>
    </div>
  );
}

function LoadingScreen({ head, tabs }: { head: React.ReactNode; tabs: React.ReactNode }) {
  const { setup, updateSetup, toast, playButtons } = useApp();
  const current = setup.loading;
  const [draft, setDraft] = useState<LoadingOp>(current ?? { image: "", mapScreens: true, startup: false });
  const { working, importImage } = useImageImport((image) => setDraft((d) => ({ ...d, image })));
  const changed = JSON.stringify(draft) !== JSON.stringify(current);

  return (
    <div className="page">
      <section className="page-body">
        {head}
        {tabs}
        <div className="scroll">
          <div className="screen-preview">
            {draft.image ? <img src={ug("asset", draft.image)} alt="Your loading screen" /> : <span className="small">No picture chosen</span>}
            <i aria-hidden />
          </div>
        </div>
      </section>
      <aside className="inspector" aria-label="Loading screen settings">
        <div className="section">
          <h2 className="title">Loading screen</h2>
          <span className="small">{working ?? (current ? "In your setup" : "Not in your setup yet")}</span>
        </div>
        <button className="btn" onClick={() => void importImage("Choose your loading screen picture")} disabled={!!working}>
          <ImagePlus size={15} />
          Import picture
        </button>
        <Toggle checked={draft.mapScreens} onChange={(v) => setDraft((d) => ({ ...d, mapScreens: v }))} title="Arena pictures too" detail="Also replaces the picture each arena shows while it loads." />
        <Toggle checked={draft.startup} onChange={(v) => setDraft((d) => ({ ...d, startup: v }))} title="Startup window too" detail="The small square window shown while the game starts." />
        <div className="row">
          <button
            className="btn primary grow"
            disabled={!draft.image || !changed}
            onClick={() => {
              updateSetup((s) => ({ ...s, loading: draft }));
              toast("ok", current ? "Loading screen updated" : "Loading screen added", `You will see it after ${playButtons}.`);
            }}
          >
            {current ? "Update" : "Add to setup"}
          </button>
          {current && (
            <button
              className="btn icon danger"
              aria-label="Remove loading screen"
              title="Remove loading screen"
              onClick={() => {
                updateSetup((s) => ({ ...s, loading: null }));
                setDraft((d) => ({ ...d, image: "" }));
              }}
            >
              <Trash2 size={15} />
            </button>
          )}
        </div>
      </aside>
    </div>
  );
}
