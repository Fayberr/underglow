import { useCallback, useEffect, useState } from "react";
import { Play, Trash2, Upload } from "lucide-react";
import { api, listen, type Corner, type Cue, type MatchRecord, type Settings, type StatsInfo, type StatsSnapshot } from "../api";
import { kmh, playlistName, Scoreboard, SessionTiles } from "../components/match";
import { Notice, Toggle } from "../components/ui";
import { AUDIO_FILTER, openLink, pickFile } from "../files";
import { plural } from "../lib";
import { useApp } from "../store";

const CUES: { cue: Cue; label: string }[] = [
  { cue: "myGoal", label: "You score" },
  { cue: "teamGoal", label: "A teammate scores" },
  { cue: "theirGoal", label: "The other team scores" },
  { cue: "save", label: "You make a save" },
  { cue: "epicSave", label: "You make an epic save" },
  { cue: "demo", label: "You demolish someone" },
  { cue: "win", label: "You win the match" },
  { cue: "loss", label: "You lose the match" },
];

const CORNERS: { id: Corner; label: string }[] = [
  { id: "top-left", label: "Top left" },
  { id: "top-right", label: "Top right" },
  { id: "bottom-left", label: "Bottom left" },
  { id: "bottom-right", label: "Bottom right" },
];

function ago(secs: number) {
  const d = Date.now() / 1000 - secs;
  if (d < 90) return "just now";
  if (d < 3600) return `${Math.round(d / 60)} min ago`;
  if (d < 86400) return `${Math.round(d / 3600)} h ago`;
  return new Date(secs * 1000).toLocaleDateString();
}

const validDiscordId = (id: string) => /^\d{17,20}$/.test(id.trim());

/** Discord names a status after an application, so the player makes one and pastes its ID here. */
function DiscordId({ value, onSave }: { value: string; onSave: (id: string) => void }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const id = draft.trim();
  const bad = id !== "" && !validDiscordId(id);
  return (
    <div className="discord-id">
      {!validDiscordId(value) && (
        <p className="small">
          Discord shows a status under the name of an application. Make one at{" "}
          <button className="link" onClick={() => void openLink("https://discord.com/developers/applications")}>
            discord.com/developers
          </button>{" "}
          with New Application, name it Underglow, and paste its Application ID here.
        </p>
      )}
      <input
        className="input num"
        value={draft}
        inputMode="numeric"
        maxLength={24}
        placeholder="Application ID"
        aria-label="Discord application ID"
        aria-invalid={bad}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={() => id !== value && (id === "" || validDiscordId(id)) && onSave(id)}
        onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
      />
      {bad && <p className="small bad-text">An Application ID is a number with 17 to 20 digits.</p>}
    </div>
  );
}

export function StatsPage() {
  const { st, patchSettings, refresh, toast, confirm } = useApp();
  const [info, setInfo] = useState<StatsInfo | null>(null);

  const load = useCallback(() => {
    api.statsInfo().then(setInfo, (e) => toast("bad", "Could not read match stats", (e as Error).message));
  }, [toast]);

  useEffect(() => {
    load();
    let off: (() => void) | undefined;
    let gone = false;
    let ended = 0;
    void listen<StatsSnapshot>("stats", (snap) => {
      setInfo((prev) => (prev ? { ...prev, ...snap } : prev));
      // A finished match changes the history too.
      const total = snap.session.wins + snap.session.losses;
      if (total !== ended) {
        ended = total;
        load();
      }
    }).then((f) => (gone ? f() : (off = f)));
    return () => {
      gone = true;
      off?.();
    };
  }, [load]);

  if (!st) return null;
  const s = st.settings;
  const discordReady = st.discordBuiltIn || validDiscordId(s.discordAppId);

  async function save(patch: Partial<Settings>) {
    patchSettings(patch);
    try {
      await api.saveSettings({ ...s, ...patch });
    } catch (e) {
      toast("bad", "Could not save the setting", (e as Error).message);
    }
    await refresh();
  }

  async function chooseSound(cue: Cue) {
    const path = await pickFile("Choose a sound", [AUDIO_FILTER]);
    if (!path) return;
    try {
      const got = await api.importSound(path);
      await save({ cueSounds: { ...s.cueSounds, [cue]: got.id } });
      toast("ok", "Sound set", `${got.name}, ${got.seconds.toFixed(1)} seconds`);
    } catch (e) {
      toast("bad", "That sound could not be used", (e as Error).message);
    }
  }

  async function enableFeed() {
    try {
      await api.statsEnableFeed();
      toast("ok", "Match data switched on", "Start Rocket League to use it.");
      load();
    } catch (e) {
      toast("bad", "Match data was not switched on", (e as Error).message);
    }
  }

  async function clearHistory() {
    const ok = await confirm({ title: "Delete your match history?", body: <p>Every saved match is removed from Underglow. Your session counts start from zero.</p>, confirm: "Delete history", danger: true });
    if (!ok) return;
    try {
      await api.statsClearHistory();
      load();
    } catch (e) {
      toast("bad", "The history was not deleted", (e as Error).message);
    }
  }

  const feedOff = info?.feed != null && info.feed.rate === 0;
  return (
    <div className="page">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Stats</h1>
            <p className="lede">Live score, your session and past matches, read from the match data Rocket League itself shares on your PC.</p>
          </div>
          <button
            className="btn ghost"
            onClick={() => {
              void api.statsNewSession().then(load);
              toast("ok", "New session started");
            }}
          >
            Start new session
          </button>
        </div>
        <div className="scroll stats">
          {!s.matchStats ? (
            <div className="empty">
              <b>Match stats are off</b>
              <span>Switch on "Read match data" on the right to see live matches and your session here.</span>
            </div>
          ) : info?.live ? (
            <section className="panel">
              <Scoreboard live={info.live} />
            </section>
          ) : (
            <div className="empty">
              <b>{info?.connected ? "Waiting for a match" : "No match running"}</b>
              <span>{info?.connected ? "The score shows here as soon as a match starts." : "Start Rocket League and join a match. The live score shows here."}</span>
            </div>
          )}

          <section className="section">
            <div className="section-head">
              <h2 className="title">This session</h2>
              {info && <span className="small">since {new Date(info.sessionStart * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}</span>}
            </div>
            {info && <SessionTiles s={info.session} />}
          </section>

          <section className="section">
            <div className="section-head">
              <h2 className="title">Recent matches</h2>
              {!!info?.history.length && <span className="small num">{info.history.length} saved</span>}
            </div>
            {info?.history.length ? (
              <div className="table">
                {info.history.slice(0, 60).map((r, i) => (
                  <HistoryRow key={`${r.endedAt}-${i}`} r={r} />
                ))}
              </div>
            ) : (
              <p className="small" style={{ margin: 0 }}>Matches you finish while Underglow is open are saved here.</p>
            )}
          </section>
        </div>
      </section>

      <aside className="inspector" aria-label="Stats settings">
        <div className="section">
          <h2 className="title">Match data</h2>
          <Toggle
            checked={s.matchStats}
            onChange={(v) => void save({ matchStats: v })}
            title="Read match data"
            detail="Rocket League shares the score and stats of your match on your own PC. Underglow only reads it and changes nothing in the game."
          />
          <Toggle
            checked={s.discordStatus && discordReady}
            onChange={(v) => void save({ discordStatus: v })}
            disabled={!s.matchStats || !discordReady}
            title="Show what you play on Discord"
            detail="Friends see “Playing Rocket League with Underglow” the whole time the game runs: menus, free play, training, or a match with arena, score and your session record, plus a button to the Underglow website. Needs Discord running on this PC."
          />
          {!st.discordBuiltIn && <DiscordId value={s.discordAppId} onSave={(id) => void save({ discordAppId: id, discordStatus: id !== "" })} />}
          {feedOff && (
            <Notice>
              Your Rocket League has match data switched off. <button className="link" onClick={() => void enableFeed()}>Switch it on</button>, then start the game.
            </Notice>
          )}
        </div>
        <hr className="hr" />
        <div className="section">
          <h2 className="title">Overlay</h2>
          <Toggle
            checked={s.overlay}
            onChange={(v) => void save({ overlay: v })}
            disabled={!s.matchStats}
            title="Show session over the game"
            detail="A small box with wins, losses and your goals while Rocket League runs. Clicks go through it. It shows only while Rocket League is in front, in borderless or windowed mode."
          />
          <Toggle
            checked={s.inputOverlay}
            onChange={(v) => void save({ inputOverlay: v })}
            disabled={!s.matchStats}
            title="Show controller input"
            detail="Sticks, triggers and buttons of your controller in the same box. Works with Xbox controllers and controllers set up through Steam or DS4Windows. Keyboards are not shown."
          />
          <div className="segmented corners" role="group" aria-label="Overlay corner">
            {CORNERS.map((c) => (
              <button key={c.id} aria-pressed={s.overlayCorner === c.id} disabled={!(s.overlay || s.inputOverlay) || !s.matchStats} onClick={() => void save({ overlayCorner: c.id })}>
                {c.label}
              </button>
            ))}
          </div>
        </div>
        <hr className="hr" />
        <div className="section">
          <div className="section-head">
            <h2 className="title">Sounds for moments</h2>
          </div>
          <p className="small" style={{ margin: 0 }}>Plays your own sound through Windows when it happens. The game's sounds stay as they are.</p>
          <div className="table">
            {CUES.map(({ cue, label }) => {
              const id = s.cueSounds[cue];
              return (
                <div key={cue} className="list-row cue-row">
                  <span className="grow">
                    <b>{label}</b>
                    <span className="small">{id ? "Own sound" : "No sound"}</span>
                  </span>
                  {id && (
                    <>
                      <button className="btn ghost sm icon" aria-label={`Play the sound for ${label.toLowerCase()}`} title="Play" onClick={() => void api.statsTestSound(id).catch((e) => toast("bad", "Could not play the sound", (e as Error).message))}>
                        <Play size={14} />
                      </button>
                      <button
                        className="btn ghost sm icon"
                        aria-label={`Remove the sound for ${label.toLowerCase()}`}
                        title="Remove"
                        onClick={() => {
                          const next = { ...s.cueSounds };
                          delete next[cue];
                          void save({ cueSounds: next });
                        }}
                      >
                        <Trash2 size={14} />
                      </button>
                    </>
                  )}
                  <button className="btn ghost sm icon" aria-label={`Choose a sound for ${label.toLowerCase()}`} title="Choose a sound" disabled={!s.matchStats} onClick={() => void chooseSound(cue)}>
                    <Upload size={14} />
                  </button>
                </div>
              );
            })}
          </div>
        </div>
        <hr className="hr" />
        <button className="btn ghost danger" disabled={!info?.history.length} onClick={() => void clearHistory()}>
          <Trash2 size={15} />
          Delete match history
        </button>
      </aside>
    </div>
  );
}

function HistoryRow({ r }: { r: MatchRecord }) {
  const label = r.outcome === "win" ? "Win" : r.outcome === "loss" ? "Loss" : "Left";
  const details = [playlistName(r.playlist), r.arena, r.overtime ? "overtime" : null].filter(Boolean).join(", ");
  return (
    <div className="list-row history-row">
      <span className={`outcome ${r.outcome}`}>{label}</span>
      <span className="num history-score">
        {r.scoreUs}:{r.scoreThem}
      </span>
      <span className="grow">
        <b>{details || "Match"}</b>
        <span className="small num">
          {[plural(r.goals, "goal"), plural(r.assists, "assist"), plural(r.saves, "save"), plural(r.points, "point")].join(", ")}{r.fastestGoal != null ? `, fastest goal ${kmh(r.fastestGoal)}` : ""}
        </span>
      </span>
      <span className="small">{ago(r.endedAt)}</span>
    </div>
  );
}
