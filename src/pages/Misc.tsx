import { useEffect, useState } from "react";
import { Play, Trash2, Upload } from "lucide-react";
import { api, type Corner, type Cue, type Rgb, type Settings } from "../api";
import { Notice, Toggle } from "../components/ui";
import { AUDIO_FILTER, openLink, pickFile } from "../files";
import { hexRgb, rgbHex } from "../lib";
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

/** Strong colors for a first try, so it is obvious in game whether the field follows. */
const TEST_COLORS: { blue: Rgb; orange: Rgb } = { blue: [0, 255, 80], orange: [255, 40, 180] };

const validDiscordId = (id: string) => /^\d{17,20}$/.test(id.trim());

/** Only for builds without Underglow's own Discord application: the player pastes the ID of one they made. */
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

/** Extras around the game: Discord status, the overlay, sounds for moments and small game tweaks. */
export function MiscPage() {
  const { st, setup, updateSetup, patchSettings, refresh, toast, playButtons, setPage } = useApp();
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

  return (
    <div className="page single">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Misc</h1>
            <p className="lede">Extras around the game: your Discord status, an overlay, your own sounds and small tweaks.</p>
          </div>
        </div>
        <div className="scroll">
          <div className="settings">
            {!s.matchStats && (
              <Notice>
                Discord status, the overlay and sounds for moments need match data.{" "}
                <button className="link" onClick={() => setPage("stats")}>
                  Switch it on under Stats
                </button>
                .
              </Notice>
            )}

            <section className="panel section">
              <h2 className="title">Discord</h2>
              <Toggle
                checked={s.discordStatus && discordReady}
                onChange={(v) => void save({ discordStatus: v })}
                disabled={!s.matchStats || !discordReady}
                title="Show what you play on Discord"
                detail="Friends see “Playing Rocket League with Underglow” the whole time the game runs: menus, free play, training, or a match with arena, score and your session record, plus a button to the Underglow website. Needs Discord running on this PC."
              />
              {!st.discordBuiltIn && <DiscordId value={s.discordAppId} onSave={(id) => void save({ discordAppId: id, discordStatus: id !== "" })} />}
            </section>

            <section className="panel section">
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
            </section>

            <section className="panel section">
              <h2 className="title">Sounds for moments</h2>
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
            </section>

            <section className="panel section">
              <h2 className="title">Team colors (test)</h2>
              <Toggle
                checked={!!setup.teamColors}
                onChange={(v) => {
                  updateSetup((x) => ({ ...x, teamColors: v ? TEST_COLORS : null }));
                  toast("ok", v ? "Team colors added" : "Team colors removed", v ? "You will see it after Play offline." : undefined);
                }}
                title="Use your own team colors"
                detail="Experimental: whether the arena follows has not been seen yet. It changes the game's main code file, so it is only used for Play offline, left out online, and put back as soon as you close the game."
              />
              {setup.teamColors &&
                (["blue", "orange"] as const).map((side) => (
                  <label key={side} className="row">
                    <b className="grow" style={{ fontSize: 13, fontWeight: 600 }}>
                      {side === "blue" ? "Instead of blue" : "Instead of orange"}
                    </b>
                    <span className="small num">{rgbHex(setup.teamColors![side]).toUpperCase()}</span>
                    <input
                      type="color"
                      className="color-input"
                      value={rgbHex(setup.teamColors![side])}
                      onChange={(e) => updateSetup((x) => ({ ...x, teamColors: { ...(x.teamColors ?? TEST_COLORS), [side]: hexRgb(e.target.value) } }))}
                    />
                  </label>
                ))}
              {setup.teamColors && <Notice>Do not start an online match from the game you opened with Play offline. Close it and use Play online instead.</Notice>}
            </section>

            <section className="panel section">
              <h2 className="title">Game tweaks</h2>
              <Toggle
                checked={setup.hideDemolitions ?? false}
                onChange={(v) => {
                  updateSetup((x) => ({ ...x, hideDemolitions: v }));
                  toast("ok", v ? "Demolition explosions off" : "Demolition explosions back on", `You will see it after ${playButtons}.`);
                }}
                title="Hide demolition explosions"
                detail="No fire and smoke where a car is demolished. The car still blows up and respawns as usual, so you can always tell what happened. Part of your setup, like a swap."
              />
            </section>
          </div>
        </div>
      </section>
    </div>
  );
}
