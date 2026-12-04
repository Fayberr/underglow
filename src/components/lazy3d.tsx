// three.js is large, so the 3D previews load only when a page needs them.
import { lazy, Suspense, type ComponentProps } from "react";

const Car = lazy(() => import("./preview3d").then((m) => ({ default: m.CarPreview })));
const Ball = lazy(() => import("./preview3d").then((m) => ({ default: m.BallPreview })));

const Fallback = ({ glow }: { glow: string }) => <div className="stage" style={{ ["--rc" as string]: glow }} />;

export function CarPreview(p: ComponentProps<typeof Car>) {
  return (
    <Suspense fallback={<Fallback glow={p.glow} />}>
      <Car {...p} />
    </Suspense>
  );
}

export function BallPreview(p: ComponentProps<typeof Ball>) {
  return (
    <Suspense fallback={<Fallback glow={p.glow} />}>
      <Ball {...p} />
    </Suspense>
  );
}
