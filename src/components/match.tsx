import type { LiveMatch, MatchPlayer, Session } from "../api";
import { plural } from "../lib";

export function clock(seconds: number, overtime: boolean) {
  const s = Math.max(0, Math.round(seconds));
  return `${overtime ? "+" : ""}${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

export const kmh = (v: number) => `${Math.round(v)} km/h`;

// Modes that end up in the match history. The same numbers as `playlist_name` in underglow-core.
const PLAYLISTS: Record<number, string> = {
  1: "Casual duel", 2: "Casual doubles", 3: "Casual standard", 4: "Casual chaos", 6: "Private match", 7: "Season match",
  8: "Exhibition match", 10: "Ranked duel", 11: "Ranked doubles", 12: "Ranked standard", 13: "Ranked standard",
  15: "Snow Day", 16: "Rocket Labs", 17: "Hoops", 18: "Rumble", 22: "Tournament", 23: "Dropshot", 24: "LAN match",
  27: "Ranked Hoops", 28: "Ranked Rumble", 29: "Ranked Dropshot", 30: "Ranked Snow Day", 31: "Ghost Hunt",
  32: "Beach Ball", 33: "Spike Rush", 34: "Tournament", 35: "Rocket Labs", 37: "Dropshot Rumble", 38: "Heatseeker",
  41: "Boomer Ball", 46: "Gridiron", 50: "Speed Demon", 53: "Honor Duel", 54: "Knockout",
};

export const playlistName = (id: number | null) => (id != null ? PLAYLISTS[id] ?? null : null);

export function streakText(streak: number) {
  if (streak === 0) return "No streak";
  const n = Math.abs(streak);
  return `${n} ${streak > 0 ? (n === 1 ? "win" : "wins") : n === 1 ? "loss" : "losses"} in a row`;
}

/** Live score and players. Boost is only known for your own team, so the bar only shows there. */
export function Scoreboard({ live }: { live: LiveMatch }) {
  const sides = [0, 1] as const;
  const order = live.myTeam === 1 ? [1, 0] : [0, 1];
  return (
    <div className="scoreboard">
      <div className="score-line">
        {order.map((t, i) => (
          <div key={t} className={`score-side ${i ? "right" : ""}`} style={{ ["--team" as string]: live.teams[t].color || (t ? "#c26418" : "#1873ff") }}>
            <span className="score-team">{live.myTeam == null ? (t ? "Orange" : "Blue") : t === live.myTeam ? "Your team" : "Opponents"}</span>
            <span className="score-num num">{live.teams[t].score}</span>
          </div>
        ))}
        <div className="score-clock num">
          {clock(live.timeSeconds, live.overtime)}
          <span>{live.replay ? "Replay" : live.overtime ? "Overtime" : live.arena}</span>
        </div>
      </div>
      <div className="score-players">
        {order.map((t) => (
          <div key={t} className="score-col">
            <div className="score-head small">
              <span className="grow">Player</span>
              <span title="Goals">G</span>
              <span title="Assists">A</span>
              <span title="Saves">S</span>
              <span title="Shots">Sh</span>
              <span title="Score">Pts</span>
            </div>
            {live.players
              .filter((p) => p.team === sides[t])
              .sort((a, b) => b.score - a.score)
              .map((p, i) => (
                <PlayerRow key={`${p.name}-${i}`} p={p} />
              ))}
          </div>
        ))}
      </div>
    </div>
  );
}

function PlayerRow({ p }: { p: MatchPlayer }) {
  return (
    <div className={`score-row ${p.me ? "me" : ""}`}>
      <span className="grow name">
        {p.name || "Player"}
        {p.me && <em>you</em>}
        {p.boost != null && (
          <span className="boost" title={`${p.boost} boost`}>
            <i style={{ width: `${p.boost}%` }} />
          </span>
        )}
      </span>
      <span className="num">{p.goals}</span>
      <span className="num">{p.assists}</span>
      <span className="num">{p.saves}</span>
      <span className="num">{p.shots}</span>
      <span className="num">{p.score}</span>
    </div>
  );
}

export function SessionTiles({ s }: { s: Session }) {
  const played = s.wins + s.losses;
  const tiles: [string, string, string?][] = [
    ["Wins", String(s.wins), played ? `${Math.round((s.wins / played) * 100)}% of ${played}` : undefined],
    ["Losses", String(s.losses)],
    ["Streak", s.streak === 0 ? "0" : `${s.streak > 0 ? "W" : "L"}${Math.abs(s.streak)}`, streakText(s.streak)],
    ["Goals", String(s.goals), plural(s.assists, "assist")],
    ["Saves", String(s.saves), plural(s.shots, "shot")],
    ["Fastest goal", s.fastestGoal != null ? String(Math.round(s.fastestGoal)) : "None", s.fastestGoal != null ? "km/h" : undefined],
  ];
  return (
    <div className="tiles">
      {tiles.map(([label, value, note]) => (
        <div key={label} className={`tile ${label === "Wins" ? "win" : label === "Losses" ? "loss" : ""}`}>
          <span className="tile-label">{label}</span>
          <b className="num">{value}</b>
          {note && <span className="small">{note}</span>}
        </div>
      ))}
    </div>
  );
}
