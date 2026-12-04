import { useState } from "react";
import { Download, ImagePlus, Trash2, Wand2 } from "lucide-react";
import { api, inTauri, ug } from "../api";
import { BallPreview } from "../components/lazy3d";
import { Toggle } from "../components/ui";
import { IMAGE_FILTER, pickFile, saveFile } from "../files";
import { useApp } from "../store";

const GLOW = "#8fd3ff";

export function BallPage() {
  const { setup, updateSetup, editor, toast, playButtons } = useApp();
  const current = setup.ball;
  const [image, setImage] = useState<string | null>(current?.image ?? null);
  const [look, setLook] = useState<string | null>(null);
  const [allModes, setAllModes] = useState(current?.allModes ?? true);
  const [working, setWorking] = useState<string | null>(null);
  const changed = !current || current.image !== image || current.allModes !== allModes;

  async function run(label: string, f: () => Promise<string>, fail: string) {
    setWorking(label);
    try {
      setImage(await f());
    } catch (e) {
      toast("bad", fail, (e as Error).message);
    } finally {
      setWorking(null);
    }
  }

  async function importImage() {
    const path = await pickFile("Choose your ball image", [IMAGE_FILTER]);
    if (!path) {
      if (!inTauri) toast("info", "Images open in the desktop app");
      return;
    }
    setLook(null);
    await run("Reading the image", () => api.importImage(path), "That image could not be used");
  }

  async function saveImage() {
    if (!image) return;
    const dest = await saveFile("Save the ball image", "Ball.png", [{ name: "PNG image", extensions: ["png"] }]);
    if (!dest) return;
    try {
      await api.saveAssetAs(image, dest);
      toast("ok", "Image saved");
    } catch (e) {
      toast("bad", "Could not save the image", (e as Error).message);
    }
  }

  return (
    <div className="page">
      <section className="page-body">
        <div className="page-head">
          <div className="grow">
            <h1 className="display">Ball</h1>
            <p className="lede">Give the ball a look that is easier to read, or just more fun. It shows in every offline match and in training.</p>
          </div>
        </div>
        <div className="scroll">
          <div className="section">
            <div className="section-head">
              <h2 className="section-title">Ready-made looks</h2>
            </div>
            <div className="look-grid">
              {(editor?.ballLooks ?? []).map((name) => (
                <button
                  key={name}
                  className="look"
                  aria-pressed={look === name}
                  disabled={!!working}
                  onClick={() => {
                    setLook(name);
                    void run(`Making ${name}`, () => api.ballLookImage(name), "Could not make that look");
                  }}
                >
                  <span className="look-ball" style={{ ["--hue" as string]: lookHue(name) }} aria-hidden />
                  {name}
                </button>
              ))}
            </div>
          </div>
          <div className="section" style={{ marginTop: 26 }}>
            <h2 className="section-title">Your own image</h2>
            <p className="small" style={{ margin: 0, maxWidth: "62ch" }}>
              The template shows how the image wraps around the ball. Save it, paint over it, then import it.
            </p>
            <div className="row wrap">
              <button className="btn" onClick={() => void importImage()} disabled={!!working}>
                <ImagePlus size={15} />
                Import image
              </button>
              <button
                className="btn ghost"
                disabled={!!working}
                onClick={() => {
                  setLook(null);
                  void run("Making the template", () => api.ballTemplate(), "Could not make the template");
                }}
              >
                <Wand2 size={15} />
                Start from the template
              </button>
              {image && (
                <button className="btn ghost" onClick={() => void saveImage()}>
                  <Download size={15} />
                  Save image to edit it
                </button>
              )}
            </div>
          </div>
        </div>
      </section>
      <aside className="inspector" aria-label="Ball preview">
        <BallPreview image={image ? ug("asset", image) : null} glow={GLOW} />
        <div className="section" style={{ gap: 6 }}>
          <h2 className="item-name">{look ?? (image ? "Custom ball" : "Standard ball")}</h2>
          <span className="small">{working ?? (current ? "In your setup" : "Not in your setup yet")}</span>
        </div>
        <Toggle checked={allModes} onChange={setAllModes} title="Use in every mode" detail="Also replaces the ball in Hoops, Snow Day and other modes where it fits." />
        <div className="row">
          <button
            className="btn primary grow"
            disabled={!image || !changed}
            onClick={() => {
              updateSetup((s) => ({ ...s, ball: { image: image!, allModes } }));
              toast("ok", current ? "Ball updated" : "Ball added", `You will see it after ${playButtons}.`);
            }}
          >
            {current ? "Update ball" : "Add to setup"}
          </button>
          {current && (
            <button
              className="btn icon danger"
              aria-label="Remove ball"
              title="Remove ball"
              onClick={() => {
                updateSetup((s) => ({ ...s, ball: null }));
                setImage(null);
                setLook(null);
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

/** A stable hue per look name, for the little swatch ball. */
function lookHue(name: string): string {
  const n = name.toLowerCase();
  if (n.includes("gold") || n.includes("solar")) return "#f5d547";
  if (n.includes("mint") || n.includes("cyber")) return "#4fe0b0";
  if (n.includes("oled") || n.includes("stealth") || n.includes("black")) return "#2a2a30";
  if (n.includes("contrast") || n.includes("white")) return "#f2f2f2";
  if (n.includes("red") || n.includes("crimson")) return "#ff4d5e";
  if (n.includes("blue")) return "#4a8cff";
  let h = 0;
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) % 360;
  return `hsl(${h} 70% 60%)`;
}
