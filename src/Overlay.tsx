import { useEffect, useState } from "react";
import { api, listen, type StatsSnapshot } from "./api";
import { clock, kmh } from "./components/match";
import { plural } from "./lib";

/** The small always-on-top window shown during a match. It only reads; clicks pass through it. */
export function Overlay() {
  const [snap, setSnap] = useState<StatsSnapshot | null>(null);

  useEffect(() => {
    document.documentElement.classList.add("overlay-window");
    let off: (() => void) | undefined;
    let gone = false;
    void listen<StatsSnapshot>("stats", setSnap).then((f) => (gone ? f() : (off = f)));
    api.statsSnapshot().then((s) => !gone && setSnap(s), () => {});
    return () => {
      gone = true;
      off?.();
    };
  }, []);

  if (!snap) return null;
  const { session: s, live } = snap;
  const me = live?.players.find((p) => p.me);
  const us = live?.myTeam ?? null;
  return (
    <div className="ov">
      <div className="ov-top">
        <span className="ov-wl num">
          <b className="w">{s.wins}</b>
          <span>W</span>
          <b className="l">{s.losses}</b>
          <span>L</span>
        </span>
        {s.streak !== 0 && <span className={`ov-streak num ${s.streak > 0 ? "w" : "l"}`}>{s.streak > 0 ? `W${s.streak}` : `L${-s.streak}`}</span>}
        {live && us != null && (
          <span className="ov-score num">
            {live.teams[us].score}:{live.teams[1 - us].score} <span>{clock(live.timeSeconds, live.overtime)}</span>
          </span>
        )}
      </div>
      <div className="ov-row num">
        <span>{plural(me ? me.goals : s.goals, "goal")}</span>
        <span>{plural(me ? me.saves : s.saves, "save")}</span>
        <span>{plural(me ? me.assists : s.assists, "assist")}</span>
      </div>
      {live?.lastGoal && (
        <div className="ov-goal">
          {live.lastGoal.mine ? "Your goal" : `Goal by ${live.lastGoal.scorer || "a player"}`}
          <b className="num">{kmh(live.lastGoal.speed)}</b>
        </div>
      )}
    </div>
  );
}
