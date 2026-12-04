import { useCallback, useEffect, useState } from "react";
import { api, type Graphics } from "../api";
import { useApp } from "../store";
import { Notice, Toggle } from "./ui";

export function GraphicsPanel() {
  const { st, toast } = useApp();
  const [info, setInfo] = useState<Graphics | null>(null);
  const [preset, setPreset] = useState("");
  const [lock, setLock] = useState(false);
  const [working, setWorking] = useState(false);

  const load = useCallback(async () => {
    try {
      const g = await api.graphicsInfo();
      setInfo(g);
      setLock(g.status.locked);
    } catch (e) {
      toast("bad", "Could not read the graphics settings", (e as Error).message);
    }
  }, [toast]);

  useEffect(() => {
    void load();
  }, [load]);

  async function set(id: string | null) {
    setWorking(true);
    try {
      toast("ok", await api.graphicsSet(id, lock));
      await load();
    } catch (e) {
      toast("bad", "The graphics settings were not changed", (e as Error).message);
    } finally {
      setWorking(false);
    }
  }

  if (!info) return null;
  const chosen = info.presets.find((p) => p.id === preset);
  const running = !!st?.gameRunning;
  return (
    <section className="panel section">
      <h2 className="title">Game graphics</h2>
      <span className="small">
        Changes the game's own settings file. Your resolution and frame limit stay. This is separate from your setup, so Play online and Restore originals leave it alone.
      </span>
      {!info.status.found && <Notice>The game has not written its settings file yet. Start Rocket League once and close it.</Notice>}
      <select className="input" aria-label="Graphics preset" value={preset} onChange={(e) => setPreset(e.target.value)}>
        <option value="">Choose a preset</option>
        {info.presets.map((p) => (
          <option key={p.id} value={p.id}>
            {p.name}
          </option>
        ))}
      </select>
      {chosen && <span className="small">{chosen.detail}</span>}
      <Toggle
        checked={lock}
        onChange={setLock}
        title="Lock the file after changing it"
        detail="Stops the game from undoing the preset. While locked, video settings you change inside the game are not saved."
      />
      <div className="row wrap">
        <button className="btn" disabled={!chosen || !info.status.found || running || working} onClick={() => void set(preset)}>
          Use this preset
        </button>
        {info.status.changed && (
          <button className="btn ghost" disabled={running || working} onClick={() => void set(null)}>
            Put my own settings back
          </button>
        )}
      </div>
      {running && <span className="small">Close Rocket League to change these.</span>}
    </section>
  );
}
