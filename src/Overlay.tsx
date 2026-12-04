import { useEffect, useState } from "react";
import { api, inTauri, listen, type Pad, type StatsSnapshot } from "./api";
import { clock, kmh } from "./components/match";
import { plural } from "./lib";

/** The small always-on-top window shown during a match. It only reads; clicks pass through it. */
export function Overlay() {
  const [snap, setSnap] = useState<StatsSnapshot | null>(null);
  const [pad, setPad] = useState<Pad | null>(inTauri ? null : { lx: -0.6, ly: 0.35, rx: 0, ry: 0, lt: 0, rt: 0.85, buttons: 0x1000 | 0x0200 });

  useEffect(() => {
    document.documentElement.classList.add("overlay-window");
    const offs: (() => void)[] = [];
    let gone = false;
    const keep = (f: () => void) => (gone ? f() : offs.push(f));
    void listen<StatsSnapshot>("stats", setSnap).then(keep);
    void listen<Pad | null>("pad", setPad).then(keep);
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
      {snap.showPad && <PadBox pad={pad} />}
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

// XInput button bits.
const FACE: [string, number, string][] = [
  ["Y", 0x8000, "top"],
  ["X", 0x4000, "left"],
  ["B", 0x2000, "right"],
  ["A", 0x1000, "bottom"],
];

function Stick({ x, y, pressed }: { x: number; y: number; pressed: boolean }) {
  return (
    <div className={`ov-stick ${pressed ? "on" : ""}`}>
      <i style={{ transform: `translate(${x * 15}px, ${-y * 15}px)` }} />
    </div>
  );
}

function Trigger({ label, value }: { label: string; value: number }) {
  return (
    <div className="ov-trigger">
      <div className="ov-trigger-bar">
        <i style={{ height: `${value * 100}%` }} />
      </div>
      <span>{label}</span>
    </div>
  );
}

function PadBox({ pad }: { pad: Pad | null }) {
  if (!pad) {
    return (
      <div className="ov ov-pad-none">
        <span>No controller found</span>
      </div>
    );
  }
  const on = (bit: number) => (pad.buttons & bit) !== 0;
  return (
    <div className="ov ov-pad">
      <Stick x={pad.lx} y={pad.ly} pressed={on(0x0040)} />
      <Trigger label="LT" value={pad.lt} />
      <div className="ov-bumpers">
        <span className={on(0x0100) ? "on" : ""}>LB</span>
        <span className={on(0x0200) ? "on" : ""}>RB</span>
      </div>
      <Trigger label="RT" value={pad.rt} />
      <div className="ov-face">
        {FACE.map(([label, bit, place]) => (
          <span key={label} className={`${place} ${on(bit) ? "on" : ""}`}>
            {label}
          </span>
        ))}
      </div>
      <Stick x={pad.rx} y={pad.ry} pressed={on(0x0080)} />
    </div>
  );
}
