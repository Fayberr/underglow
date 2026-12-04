import { useState } from "react";

const HEX = /^#[0-9a-fA-F]{6}$/;

/** Official paints plus a custom hex color. */
export function PaintPicker({
  paints,
  value,
  onChange,
  noneLabel,
  label,
}: {
  paints: { name: string; hex: string }[];
  value: string | null;
  onChange: (v: string | null) => void;
  /** Adds a "no color" swatch with this name. */
  noneLabel?: string;
  label: string;
}) {
  const [hex, setHex] = useState(value?.startsWith("#") ? value : "#");
  return (
    <>
      <div className="swatches">
        {noneLabel && <button className="swatch none" aria-pressed={value == null} onClick={() => onChange(null)} title={noneLabel} aria-label={noneLabel} />}
        {paints.map((p) => (
          <button key={p.name} className="swatch" style={{ background: p.hex }} aria-pressed={value === p.name} onClick={() => onChange(p.name)} title={p.name} aria-label={p.name} />
        ))}
      </div>
      <div className="row">
        <input
          className="input num"
          value={hex}
          maxLength={7}
          onChange={(e) => {
            const v = e.target.value.startsWith("#") ? e.target.value : `#${e.target.value}`;
            setHex(v);
            if (HEX.test(v)) onChange(v.toUpperCase());
          }}
          placeholder="#FF2E4C"
          aria-label={`Custom ${label}`}
        />
        <span className="swatch" style={{ width: 34, flex: "none", background: HEX.test(hex) ? hex : "transparent" }} aria-hidden />
      </div>
    </>
  );
}
