import { useEffect, useMemo, useRef, useState } from "react";
import { FileAudio, Play, Square, Trash2, Volume2 } from "lucide-react";
import { api, inTauri, type Item, type SoundBank, type SoundChange, type SoundOp, type SoundTarget } from "../api";
import { ItemGrid, ItemPicker, Notice, Rarity, SearchBox, sortItems } from "../components/ui";
import { AUDIO_FILTER, pickFile } from "../files";
import { matches, rarityColor, slotNoun, soundKey } from "../lib";
import { useApp } from "../store";

type Kind = "Rocket Boost" | "Goal Explosion" | "announcer" | "crowd";

const KINDS: { kind: Kind; label: string }[] = [
  { kind: "Rocket Boost", label: "Boosts" },
  { kind: "Goal Explosion", label: "Goal explosions" },
  { kind: "announcer", label: "Announcer" },
  { kind: "crowd", label: "Crowd and menus" },
];

const isBankKind = (k: Kind) => k === "announcer" || k === "crowd";

export function SoundsPage() {
  const { items, byId, setup, setGlow, toast } = useApp();
  const [kind, setKind] = useState<Kind>("Rocket Boost");
  const [q, setQ] = useState("");
  const [item, setItem] = useState<Item | null>(null);
  const [bank, setBank] = useState<SoundBank | null>(null);
  const [banks, setBanks] = useState<SoundBank[] | null>(null);
  const ofBanks = isBankKind(kind);

  useEffect(() => {
    api
      .soundBanks()
      .then(setBanks)
      .catch((e) => {
        setBanks([]);
        toast("bad", "Could not list the game's sounds", (e as Error).message);
      });
  }, [toast]);

  useEffect(() => {
    setGlow(item && !ofBanks ? rarityColor(item.quality) : null);
  }, [item, ofBanks, setGlow]);
  useEffect(() => () => setGlow(null), [setGlow]);

  const list = useMemo(() => sortItems(items.filter((i) => i.slot === kind && matches(i, q)), "name"), [items, kind, q]);
  const bankList = (banks ?? []).filter((b) => b.group === kind && b.label.toLowerCase().includes(q.toLowerCase()));
  const changed = new Set(setup.sounds.map(soundKey));
  const flags = useMemo(
    () => new Map(setup.sounds.flatMap((s) => (s.target.kind === "item" ? [[s.target.itemId, "Changed"] as const] : []))),
    [setup.sounds],
  );
  const target: SoundTarget | null = ofBanks ? (bank ? { kind: "bank", file: bank.file } : null) : item ? { kind: "item", itemId: item.id } : null;
  const nameOf = (t: SoundTarget) =>
    t.kind === "item" ? byId.get(t.itemId)?.product ?? `Item ${t.itemId}` : banks?.find((b) => b.file === t.file)?.label ?? t.file;

  const open = (t: SoundTarget) => {
    setQ("");
    if (t.kind === "item") {
      const it = byId.get(t.itemId);
      if (!it) return;
      setKind(it.slot as Kind);
      setItem(it);
    } else {
      const b = banks?.find((x) => x.file === t.file);
      if (!b) return;
      setKind(b.group);
      setBank(b);
    }
  };

  return (
    <div className="page">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Sounds</h1>
            <p className="lede">
              {ofBanks ? "Play your own clip in place of these lines, or silence them." : `Pick the ${slotNoun(kind)} you have equipped and change how it sounds.`}
            </p>
          </div>
          <SearchBox value={q} onChange={setQ} placeholder="Search" />
        </div>
        <div className="segmented" role="group" aria-label="What to change" style={{ alignSelf: "flex-start", marginBottom: 14 }}>
          {KINDS.map((k) => (
            <button
              key={k.kind}
              aria-pressed={k.kind === kind}
              onClick={() => {
                setKind(k.kind);
                setItem(null);
                setBank(null);
                setQ("");
              }}
            >
              {k.label}
            </button>
          ))}
        </div>
        {ofBanks ? (
          <div className="scroll">
            <div className="bank-grid">
              {bankList.map((b) => (
                <button key={b.file} className="bank" aria-pressed={bank?.file === b.file} onClick={() => setBank(b)}>
                  <Volume2 size={15} />
                  <span className="grow">{b.label}</span>
                  {changed.has(`b${b.file}`) && <span className="dot ok" aria-label="changed" />}
                </button>
              ))}
            </div>
            {banks && !bankList.length && (
              <div className="empty">
                <b>Nothing found</b>
              </div>
            )}
          </div>
        ) : list.length ? (
          <ItemGrid items={list} selected={item?.id ?? null} onSelect={setItem} flags={flags} />
        ) : (
          <div className="empty">
            <b>{items.length ? "Nothing found" : "Loading items"}</b>
          </div>
        )}
      </section>
      <aside className="inspector" aria-label="Sound editor">
        {target ? (
          <SoundEditor key={soundKey({ target })} target={target} item={ofBanks ? null : item} title={nameOf(target)} />
        ) : (
          <div className="section">
            <h2 className="title">Change a sound</h2>
            <p className="small" style={{ margin: 0 }}>Select something on the left.</p>
          </div>
        )}
        <hr className="hr" />
        <SoundList nameOf={nameOf} onOpen={open} />
      </aside>
    </div>
  );
}

/** Plays one preview at a time and stops it when you move on. */
function usePlayer() {
  const { toast } = useApp();
  const audio = useRef<HTMLAudioElement | null>(null);
  const [playing, setPlaying] = useState<string | null>(null);

  const stop = () => {
    audio.current?.pause();
    if (audio.current) URL.revokeObjectURL(audio.current.src);
    audio.current = null;
    setPlaying(null);
  };
  useEffect(() => stop, []);

  async function play(label: string, load: () => Promise<ArrayBuffer | undefined>) {
    if (playing === label) return stop();
    stop();
    if (!inTauri) {
      toast("info", "Sounds play in the desktop app");
      return;
    }
    setPlaying(label);
    try {
      const bytes = await load();
      if (!bytes) return stop();
      const next = new Audio(URL.createObjectURL(new Blob([bytes], { type: "audio/wav" })));
      next.onended = stop;
      audio.current = next;
      await next.play();
    } catch (e) {
      stop();
      toast("bad", "Could not play that sound", (e as Error).message);
    }
  }
  return { playing, play };
}

type Mode = SoundChange["kind"];

function SoundEditor({ target, item, title }: { target: SoundTarget; item: Item | null; title: string }) {
  const { items, byId, setup, updateSetup, toast, playButtons } = useApp();
  const key = soundKey({ target });
  const existing = setup.sounds.find((s) => soundKey(s) === key)?.change ?? null;
  const [draft, setDraft] = useState<SoundChange | null>(existing);
  const [mode, setMode] = useState<Mode>(existing?.kind ?? (item ? "borrow" : "file"));
  const [picking, setPicking] = useState(false);
  const [working, setWorking] = useState(false);
  const { playing, play } = usePlayer();

  const donors = useMemo(() => (item ? items.filter((i) => i.slot === item.slot && i.id !== item.id && i.present) : []), [items, item]);
  const modes: { mode: Mode; label: string }[] = [
    ...(item ? [{ mode: "borrow" as const, label: `Another ${slotNoun(item.slot)}` }] : []),
    { mode: "file", label: "My file" },
    { mode: "mute", label: "Silence" },
  ];
  // The change being edited, if it matches the chosen way of changing.
  const ready: SoundChange | null = mode === "mute" ? { kind: "mute" } : draft?.kind === mode ? draft : null;
  const same = JSON.stringify(ready) === JSON.stringify(existing);

  async function importFile() {
    const path = await pickFile("Choose your sound", [AUDIO_FILTER]);
    if (!path) {
      if (!inTauri) toast("info", "Sound files open in the desktop app");
      return;
    }
    setWorking(true);
    try {
      const got = await api.importSound(path);
      setDraft({ kind: "file", sound: got.id, name: got.name });
    } catch (e) {
      toast("bad", "That sound could not be used", (e as Error).message);
    } finally {
      setWorking(false);
    }
  }

  const put = (change: SoundChange) => updateSetup((s) => ({ ...s, sounds: [...s.sounds.filter((x) => soundKey(x) !== key), { target, change }] }));
  const remove = () => updateSetup((s) => ({ ...s, sounds: s.sounds.filter((x) => soundKey(x) !== key) }));

  return (
    <>
      <div className="section" style={{ gap: 6 }}>
        <h2 className="item-name">{title}</h2>
        {item && <Rarity quality={item.quality} />}
        {item && !item.present && <Notice>This item's file is not in your game version, so it cannot be changed.</Notice>}
      </div>
      <button
        className="btn ghost"
        onClick={() => void play("game", () => api.gameSound(target.kind === "item" ? target.itemId : null, target.kind === "bank" ? target.file : null))}
      >
        {playing === "game" ? <Square size={14} /> : <Play size={14} />}
        {playing === "game" ? "Stop" : "Hear it as it is now"}
      </button>
      <div className="segmented" role="group" aria-label="New sound" style={{ alignSelf: "flex-start" }}>
        {modes.map((m) => (
          <button key={m.mode} aria-pressed={mode === m.mode} onClick={() => setMode(m.mode)}>
            {m.label}
          </button>
        ))}
      </div>
      {mode === "borrow" && item && (
        <div className="section" style={{ position: "relative" }}>
          <button className="btn" onClick={() => setPicking(true)}>
            <Volume2 size={15} />
            {draft?.kind === "borrow" ? byId.get(draft.itemId)?.product ?? "Chosen" : "Choose whose sound"}
          </button>
          <span className="small">The look stays. Only the sound changes.</span>
          {picking && (
            <ItemPicker
              title={`Sound of which ${slotNoun(item.slot)}`}
              items={donors}
              onClose={() => setPicking(false)}
              onPick={(i) => {
                setDraft({ kind: "borrow", itemId: i.id });
                setPicking(false);
              }}
            />
          )}
        </div>
      )}
      {mode === "file" && (
        <div className="section">
          <div className="row">
            <button className="btn grow" onClick={() => void importFile()} disabled={working}>
              <FileAudio size={15} />
              {working ? "Reading the file" : draft?.kind === "file" ? draft.name : "Import a sound"}
            </button>
            {draft?.kind === "file" && (
              <button className="btn icon" aria-label={playing === "own" ? "Stop" : "Hear your file"} title="Hear your file" onClick={() => void play("own", () => api.ownSound(draft.sound))}>
                {playing === "own" ? <Square size={14} /> : <Play size={14} />}
              </button>
            )}
          </div>
          <span className="small">WAV, MP3, OGG, FLAC or WEM, up to 60 seconds. Short clips work best.</span>
        </div>
      )}
      {mode === "mute" && <span className="small">You will hear nothing here.</span>}
      <div className="row">
        <button
          className="btn primary grow"
          disabled={!ready || same || (!!item && !item.present)}
          onClick={() => {
            put(ready!);
            toast("ok", existing ? "Sound updated" : "Sound added", `You will hear it after ${playButtons}.`);
          }}
        >
          {existing ? "Update sound" : "Add to setup"}
        </button>
        {existing && (
          <button className="btn icon danger" aria-label="Remove sound" title="Remove sound" onClick={() => { remove(); setDraft(null); }}>
            <Trash2 size={15} />
          </button>
        )}
      </div>
    </>
  );
}

function SoundList({ nameOf, onOpen }: { nameOf: (t: SoundTarget) => string; onOpen: (t: SoundTarget) => void }) {
  const { setup, updateSetup, byId } = useApp();
  if (!setup.sounds.length) return <p className="small" style={{ margin: 0 }}>No sounds in your setup yet.</p>;
  const describe = (c: SoundOp["change"]) =>
    c.kind === "mute" ? "Silent" : c.kind === "file" ? c.name : `Sounds like ${byId.get(c.itemId)?.product ?? "another item"}`;
  return (
    <div className="section">
      <h3 className="section-title">In your setup</h3>
      <div className="table">
        {setup.sounds.map((s) => (
          <div className="list-row" key={soundKey(s)}>
            <button className="grow plain" onClick={() => onOpen(s.target)}>
              <b>{nameOf(s.target)}</b>
              <span className="small">{describe(s.change)}</span>
            </button>
            <button
              className="btn ghost sm icon"
              aria-label="Remove sound"
              title="Remove sound"
              onClick={() => updateSetup((x) => ({ ...x, sounds: x.sounds.filter((y) => soundKey(y) !== soundKey(s)) }))}
            >
              <Trash2 size={14} />
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}
