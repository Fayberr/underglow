import { useCallback, useEffect, useState } from "react";
import { Trash2 } from "lucide-react";
import { api, listen, type MatchRecord, type Settings, type StatsInfo, type StatsSnapshot } from "../api";
import { kmh, PEAK_MODES, playlistName, Scoreboard, SessionTiles } from "../components/match";
import { Notice, Toggle } from "../components/ui";
import { plural } from "../lib";
import { useApp } from "../store";

function ago(secs: number) {
  const d = Date.now() / 1000 - secs;
  if (d < 90) return "just now";
  if (d < 3600) return `${Math.round(d / 60)} min ago`;
  if (d < 86400) return `${Math.round(d / 3600)} h ago`;
  return new Date(secs * 1000).toLocaleDateString();
}

export function StatsPage() {
  const { st, patchSettings, refresh, toast, confirm, setPage } = useApp();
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

  async function save(patch: Partial<Settings>) {
    patchSettings(patch);
    try {
      await api.saveSettings({ ...s, ...patch });
    } catch (e) {
      toast("bad", "Could not save the setting", (e as Error).message);
    }
    await refresh();
    // The Peak tags come with the next match update; a switch from the page should show at once.
    if (patch.peakMmr !== undefined || patch.peakMain !== undefined) load();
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
              <Scoreboard live={info.live} peakMain={s.peakMain} />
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
          {feedOff && (
            <Notice>
              Your Rocket League has match data switched off. <button className="link" onClick={() => void enableFeed()}>Switch it on</button>, then start the game.
            </Notice>
          )}
        </div>
        <div className="section">
          <h2 className="title">Player ratings</h2>
          <Toggle
            checked={s.peakMmr}
            disabled={!s.matchStats}
            onChange={(v) => void save({ peakMmr: v })}
            title="Show peak MMR"
            detail="Adds a Peak tag to every player in your match. Hover it to see their highest 1v1, 2v2 and 3v3 rating. To find them, Underglow looks each player up on rlstats.net, so the names in your match are sent there."
          />
          <div className="pad-choice">
            <span className="label">Main MMR</span>
            <div className="segmented" role="group" aria-label="Main MMR">
              {PEAK_MODES.map((m) => (
                <button key={m.id} aria-pressed={s.peakMain === m.id} disabled={!s.peakMmr || !s.matchStats} onClick={() => void save({ peakMain: m.id })}>
                  {m.label}
                </button>
              ))}
            </div>
            <span className="small">The player with the highest peak in this mode gets a crown on their Peak tag. A click on a tag copies this mode's peak.</span>
          </div>
        </div>
        <p className="small" style={{ margin: 0 }}>
          The overlay, your Discord status and sounds for moments are under{" "}
          <button className="link" onClick={() => setPage("misc")}>
            Misc
          </button>
          .
        </p>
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
