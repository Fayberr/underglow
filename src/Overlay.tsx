import { useEffect, useState } from "react";
import { api, inTauri, listen, type PadState, type StatsSnapshot } from "./api";
import { Controller } from "./components/Controller";
import { clock, kmh } from "./components/match";
import { plural } from "./lib";

/** The small always-on-top window shown during a match. It only reads; clicks pass through it. */
export function Overlay() {
  const [snap, setSnap] = useState<StatsSnapshot | null>(null);
  const [pad, setPad] = useState<PadState | null>(inTauri ? null : previewPad());

  useEffect(() => {
    document.documentElement.classList.add("overlay-window");
    const offs: (() => void)[] = [];
    let gone = false;
    const keep = (f: () => void) => (gone ? f() : offs.push(f));
    void listen<StatsSnapshot>("stats", setSnap).then(keep);
    void listen<PadState>("pad", setPad).then(keep);
    api.statsSnapshot().then((s) => !gone && setSnap(s), () => {});
    return () => {
      gone = true;
      offs.forEach((f) => f());
    };
  }, []);

  if (!snap) return null;
  return (
    <div className="ov-stack">
      {snap.showSession && <SessionBox snap={snap} />}
      {snap.showPad && <PadBox state={pad} />}
    </div>
  );
}

function SessionBox({ snap }: { snap: StatsSnapshot }) {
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

/** In a browser preview there is no controller: show a made-up one. `#overlay` with `?layout=playstation` for the other drawing. */
function previewPad(): PadState {
  const layout = new URLSearchParams(location.search).get("layout") === "playstation" ? "playstation" : "xbox";
  return { layout, pad: { lx: -0.6, ly: 0.35, rx: 0.2, ry: -0.5, lt: 0.3, rt: 0.85, buttons: 0x1000 | 0x0200 | 0x0004 | 0x0080 } };
}

function PadBox({ state }: { state: PadState | null }) {
  const pad = state?.pad ?? null;
  return (
    <div className="ov ov-pad">
      <Controller layout={state?.layout ?? "xbox"} pad={pad} />
      {state && !pad && <span className="ov-pad-note">No controller found</span>}
    </div>
  );
}
