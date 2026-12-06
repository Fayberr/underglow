import { useId } from "react";
import type { Pad, PadLayout } from "../api";

// XInput button bits. A PlayStation controller mapped by Steam or DS4Windows arrives the same way:
// cross is A, circle is B, square is X, triangle is Y, share is back, options is start.
const BIT = {
  up: 0x0001,
  down: 0x0002,
  left: 0x0004,
  right: 0x0008,
  start: 0x0010,
  back: 0x0020,
  l3: 0x0040,
  r3: 0x0080,
  lb: 0x0100,
  rb: 0x0200,
  a: 0x1000,
  b: 0x2000,
  x: 0x4000,
  y: 0x8000,
} as const;

type Face = "a" | "b" | "x" | "y";
type Glyph = "triangle" | "square" | "circle" | "cross";

interface Shape {
  /** Outline of the controller in a 300 by 196 box. */
  body: string;
  lstick: [number, number];
  rstick: [number, number];
  dpad: [number, number];
  face: [number, number];
  names: { lb: string; rb: string; lt: string; rt: string };
}

const SHAPES: Record<PadLayout, Shape> = {
  // Offset sticks: left stick high on the left, right stick low on the right.
  xbox: {
    body:
      "M100 42C120 37 180 37 200 42C226 46 248 60 258 90C268 120 274 154 262 174C254 186 238 190 228 180C214 168 206 152 196 144C188 138 176 136 168 136L132 136C124 136 112 138 104 144C94 152 86 168 72 180C62 190 46 186 38 174C26 154 32 120 42 90C52 60 74 46 100 42Z",
    lstick: [84, 78],
    rstick: [180, 114],
    dpad: [120, 114],
    face: [216, 78],
    names: { lb: "LB", rb: "RB", lt: "LT", rt: "RT" },
  },
  // Sticks side by side at the bottom, d-pad and face buttons on top.
  playstation: {
    body:
      "M92 44C118 38 182 38 208 44C238 48 258 66 266 98C274 132 276 162 264 180C256 192 238 192 230 180C220 164 214 150 204 144C196 140 186 140 176 140L124 140C114 140 104 140 96 144C86 150 80 164 70 180C62 192 44 192 36 180C24 162 26 132 34 98C42 66 62 48 92 44Z",
    lstick: [118, 116],
    rstick: [182, 116],
    dpad: [80, 74],
    face: [220, 74],
    names: { lb: "L1", rb: "R1", lt: "L2", rt: "R2" },
  },
};

const XBOX_FACE: { key: Face; dx: number; dy: number; text: string }[] = [
  { key: "y", dx: 0, dy: -17, text: "Y" },
  { key: "x", dx: -17, dy: 0, text: "X" },
  { key: "b", dx: 17, dy: 0, text: "B" },
  { key: "a", dx: 0, dy: 17, text: "A" },
];

const PS_FACE: { key: Face; dx: number; dy: number; glyph: Glyph }[] = [
  { key: "y", dx: 0, dy: -17, glyph: "triangle" },
  { key: "x", dx: -17, dy: 0, glyph: "square" },
  { key: "b", dx: 17, dy: 0, glyph: "circle" },
  { key: "a", dx: 0, dy: 17, glyph: "cross" },
];

const IDLE: Pad = { lx: 0, ly: 0, rx: 0, ry: 0, lt: 0, rt: 0, buttons: 0 };

function GlyphMark({ glyph }: { glyph: Glyph }) {
  switch (glyph) {
    case "triangle":
      return <path d="M0-4.6L4.3 2.8H-4.3Z" />;
    case "square":
      return <rect x="-3.6" y="-3.6" width="7.2" height="7.2" rx="0.6" />;
    case "circle":
      return <circle r="3.9" />;
    case "cross":
      return <path d="M-3.6-3.6L3.6 3.6M3.6-3.6L-3.6 3.6" />;
  }
}

function Stick({ at, x, y, pressed }: { at: [number, number]; x: number; y: number; pressed: boolean }) {
  return (
    <g transform={`translate(${at[0]} ${at[1]})`}>
      <circle className={`pd-ring ${pressed ? "on" : ""}`} r="17.5" />
      <circle className={`pd-cap ${pressed ? "on" : ""}`} r="10" transform={`translate(${x * 7} ${-y * 7})`} />
    </g>
  );
}

/** One trigger: an outline that fills from the bottom as it is pulled. */
function Trigger({ id, x, rot, value, label }: { id: string; x: number; rot: number; value: number; label: string }) {
  const [w, h, y] = [44, 15, 5];
  return (
    <g transform={`rotate(${rot} ${x + w / 2} ${y + h / 2})`}>
      <clipPath id={id}>
        <rect x={x} y={y} width={w} height={h} rx="6" />
      </clipPath>
      <rect className="pd-part" x={x} y={y} width={w} height={h} rx="6" />
      <rect className="pd-fill" x={x} y={y + h * (1 - value)} width={w} height={h * value} clipPath={`url(#${id})`} />
      <text className={`pd-text ${value > 0.55 ? "on" : ""}`} x={x + w / 2} y={y + h / 2}>
        {label}
      </text>
    </g>
  );
}

function Bumper({ x, rot, on, label }: { x: number; rot: number; on: boolean; label: string }) {
  const [w, h, y] = [54, 11, 25];
  return (
    <g transform={`rotate(${rot} ${x + w / 2} ${y + h / 2})`}>
      <rect className={`pd-part ${on ? "on" : ""}`} x={x} y={y} width={w} height={h} rx="5.5" />
      <text className={`pd-text ${on ? "on" : ""}`} x={x + w / 2} y={y + h / 2}>
        {label}
      </text>
    </g>
  );
}

function DPad({ at, pad }: { at: [number, number]; pad: Pad }) {
  const on = (bit: number) => (pad.buttons & bit) !== 0;
  const arm = (cls: string, x: number, y: number, w: number, h: number, bit: number) => (
    <rect className={`pd-part ${cls} ${on(bit) ? "on" : ""}`} x={x} y={y} width={w} height={h} rx="2.6" />
  );
  return (
    <g transform={`translate(${at[0]} ${at[1]})`}>
      {arm("up", -4.8, -17, 9.6, 12.5, BIT.up)}
      {arm("down", -4.8, 4.5, 9.6, 12.5, BIT.down)}
      {arm("left", -17, -4.8, 12.5, 9.6, BIT.left)}
      {arm("right", 4.5, -4.8, 12.5, 9.6, BIT.right)}
    </g>
  );
}

/**
 * A drawing of the controller that shows what it is doing: sticks, triggers, bumpers, d-pad and buttons.
 * `layout` picks the Xbox or the PlayStation drawing. With `pad` null it is drawn idle and dimmed.
 */
export function Controller({ layout, pad }: { layout: PadLayout; pad: Pad | null }) {
  const uid = useId().replace(/:/g, "");
  const s = SHAPES[layout];
  const p = pad ?? IDLE;
  const on = (bit: number) => (p.buttons & bit) !== 0;
  const ps = layout === "playstation";
  return (
    <svg className={`pd pd-${layout} ${pad ? "" : "idle"}`} viewBox="0 0 300 196" role="img" aria-label={ps ? "PlayStation controller" : "Xbox controller"}>
      <Trigger id={`${uid}l`} x={64} rot={-7} value={p.lt} label={s.names.lt} />
      <Trigger id={`${uid}r`} x={192} rot={7} value={p.rt} label={s.names.rt} />
      <Bumper x={62} rot={-9} on={on(BIT.lb)} label={s.names.lb} />
      <Bumper x={184} rot={9} on={on(BIT.rb)} label={s.names.rb} />
      <path className="pd-body" d={s.body} />
      {ps ? (
        <>
          <rect className="pd-pad-touch" x="114" y="48" width="72" height="38" rx="9" />
          <rect className={`pd-part ${on(BIT.back) ? "on" : ""}`} x="97" y="50" width="7" height="14" rx="3.5" transform="rotate(-12 100 57)" />
          <rect className={`pd-part ${on(BIT.start) ? "on" : ""}`} x="196" y="50" width="7" height="14" rx="3.5" transform="rotate(12 200 57)" />
          <circle className="pd-part pd-home" cx="150" cy="116" r="6" />
        </>
      ) : (
        <>
          <circle className="pd-part pd-home" cx="150" cy="60" r="7" />
          <rect className={`pd-part ${on(BIT.back) ? "on" : ""}`} x="124" y="73" width="12" height="7" rx="3.5" />
          <rect className={`pd-part ${on(BIT.start) ? "on" : ""}`} x="164" y="73" width="12" height="7" rx="3.5" />
        </>
      )}
      <DPad at={s.dpad} pad={p} />
      <Stick at={s.lstick} x={p.lx} y={p.ly} pressed={on(BIT.l3)} />
      <Stick at={s.rstick} x={p.rx} y={p.ry} pressed={on(BIT.r3)} />
      <g transform={`translate(${s.face[0]} ${s.face[1]})`}>
        {(ps ? PS_FACE : XBOX_FACE).map((f) => {
          const pressed = on(BIT[f.key]);
          return (
            <g key={f.key} transform={`translate(${f.dx} ${f.dy})`} className={`pd-face ${f.key} ${pressed ? "on" : ""}`}>
              <circle className="pd-face-ring" r="10" />
              {"glyph" in f ? (
                <g className="pd-glyph">
                  <GlyphMark glyph={f.glyph} />
                </g>
              ) : (
                <text className="pd-letter">{f.text}</text>
              )}
            </g>
          );
        })}
      </g>
    </svg>
  );
}
