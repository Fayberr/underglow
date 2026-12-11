import { useEffect, useRef, useState } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { RoomEnvironment } from "three/examples/jsm/environments/RoomEnvironment.js";
import { api, inTauri } from "../api";

const reducedMotion = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Surface feel for each decal paint finish, by finish id. */
function finishLook(finish: string | null | undefined): { roughness: number; metalness: number; clearcoat: number } {
  const f = (finish ?? "").toLowerCase();
  if (f.includes("matte") || f.includes("toon") || f.includes("fur")) return { roughness: 0.85, metalness: 0, clearcoat: 0 };
  if (f.includes("anod")) return { roughness: 0.12, metalness: 0.9, clearcoat: 0.6 };
  if (f.includes("metal")) return { roughness: 0.3, metalness: 0.7, clearcoat: 0.5 };
  if (f.includes("pearl")) return { roughness: 0.22, metalness: 0.25, clearcoat: 1 };
  if (f.includes("semi")) return { roughness: 0.42, metalness: 0.05, clearcoat: 0.3 };
  return { roughness: 0.18, metalness: 0.05, clearcoat: 1 };
}

interface Scene {
  renderer: THREE.WebGLRenderer;
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  controls: OrbitControls;
  dispose: () => void;
}

/** One renderer per preview, sized to its container, with orbit controls and a slow idle spin. */
function useScene(host: React.RefObject<HTMLDivElement | null>, glow: string): React.RefObject<Scene | null> {
  const ref = useRef<Scene | null>(null);
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    let renderer: THREE.WebGLRenderer;
    try {
      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
    } catch {
      return;
    }
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    el.appendChild(renderer.domElement);

    const scene = new THREE.Scene();
    const pmrem = new THREE.PMREMGenerator(renderer);
    const env = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
    scene.environment = env;
    const camera = new THREE.PerspectiveCamera(32, 1, 0.01, 100);
    camera.position.set(2.7, 1.3, 3.1);
    const key = new THREE.DirectionalLight(0xffffff, 1.4);
    key.position.set(3, 5, 4);
    scene.add(key);
    const under = new THREE.PointLight(new THREE.Color(glow), 6, 6, 1.5);
    under.position.set(0, -0.6, 0);
    under.name = "under";
    scene.add(under);

    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.enablePan = false;
    controls.minDistance = 1.6;
    controls.maxDistance = 6;
    controls.autoRotate = !reducedMotion();
    controls.autoRotateSpeed = 0.9;
    controls.addEventListener("start", () => (controls.autoRotate = false));

    const resize = () => {
      const w = el.clientWidth || 1;
      const h = el.clientHeight || 1;
      renderer.setSize(w, h, false);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
    };
    const ro = new ResizeObserver(resize);
    ro.observe(el);
    resize();

    let raf = 0;
    const tick = () => {
      raf = requestAnimationFrame(tick);
      controls.update();
      renderer.render(scene, camera);
    };
    tick();

    ref.current = {
      renderer,
      scene,
      camera,
      controls,
      dispose: () => {
        cancelAnimationFrame(raf);
        ro.disconnect();
        controls.dispose();
        scene.traverse((o) => {
          const m = o as THREE.Mesh;
          if (m.geometry) m.geometry.dispose();
          const mats = Array.isArray(m.material) ? m.material : m.material ? [m.material] : [];
          for (const mat of mats) {
            const std = mat as THREE.MeshStandardMaterial;
            std.map?.dispose();
            mat.dispose();
          }
        });
        env.dispose();
        pmrem.dispose();
        renderer.dispose();
        renderer.domElement.remove();
      },
    };
    return () => {
      ref.current?.dispose();
      ref.current = null;
    };
    // The glow color is applied in its own effect below; the scene is built once.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [host]);

  useEffect(() => {
    const light = ref.current?.scene.getObjectByName("under") as THREE.PointLight | undefined;
    light?.color.set(glow);
  }, [glow]);
  return ref;
}

function loadTexture(url: string, flipY: boolean): Promise<THREE.Texture> {
  return new Promise((resolve, reject) => {
    new THREE.TextureLoader().load(
      url,
      (t) => {
        t.colorSpace = THREE.SRGBColorSpace;
        t.flipY = flipY;
        t.anisotropy = 8;
        t.needsUpdate = true;
        resolve(t);
      },
      undefined,
      () => reject(new Error("Could not load the image")),
    );
  });
}

/** Parses the car_mesh blob and converts Unreal axes (X forward, Y right, Z up) to three.js (Y up). */
function parseCarMesh(buf: ArrayBuffer): { geo: THREE.BufferGeometry; skin: [number, number][]; chassis: [number, number][] } {
  const dv = new DataView(buf);
  const n = dv.getUint32(0, true);
  const ni = dv.getUint32(4, true);
  let o = 8;
  const pos = new Float32Array(n * 3);
  const nrm = new Float32Array(n * 3);
  const src = new Float32Array(buf.slice(o, o + n * 32));
  for (let i = 0; i < n; i++) {
    const [x, y, z] = [src[i * 3], src[i * 3 + 1], src[i * 3 + 2]];
    pos.set([y, z, -x], i * 3);
    const [a, b, c] = [src[n * 3 + i * 3], src[n * 3 + i * 3 + 1], src[n * 3 + i * 3 + 2]];
    nrm.set([b, c, -a], i * 3);
  }
  const uv = src.slice(n * 6, n * 8);
  o += n * 32;
  const idx = new Uint32Array(buf.slice(o, o + ni * 4));
  o += ni * 4;
  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.BufferAttribute(pos, 3));
  geo.setAttribute("normal", new THREE.BufferAttribute(nrm, 3));
  geo.setAttribute("uv", new THREE.BufferAttribute(uv, 2));
  geo.setIndex(new THREE.BufferAttribute(idx, 1));
  const skin: [number, number][] = [];
  const chassis: [number, number][] = [];
  if (o + 4 <= buf.byteLength) {
    const count = dv.getUint32(o, true);
    o += 4;
    for (let s = 0; s < count && o + 12 <= buf.byteLength; s++, o += 12) {
      const range: [number, number] = [dv.getUint32(o, true), dv.getUint32(o + 4, true)];
      (dv.getUint32(o + 8, true) ? skin : chassis).push(range);
    }
  }
  if (!skin.length && !chassis.length) skin.push([0, ni]);
  geo.computeBoundingBox();
  const box = geo.boundingBox!;
  const size = box.getSize(new THREE.Vector3());
  const center = box.getCenter(new THREE.Vector3());
  const scale = 2 / Math.max(size.x, size.y, size.z, 1e-6);
  geo.translate(-center.x, -center.y, -center.z);
  geo.scale(scale, scale, scale);
  return { geo, skin, chassis };
}

const meshCache = new Map<string, Promise<ArrayBuffer>>();

/** The car body with the decal image wrapped on it. Drag to turn it. */
export function CarPreview({ car, image, finish, glow }: { car: string; image: string | null; finish?: string | null; glow: string }) {
  const host = useRef<HTMLDivElement>(null);
  const sc = useScene(host, glow);
  const [state, setState] = useState<"loading" | "ok" | "nomodel">("loading");
  const matRef = useRef<THREE.MeshPhysicalMaterial | null>(null);

  useEffect(() => {
    if (!inTauri) {
      setState("nomodel");
      return;
    }
    let cancelled = false;
    setState("loading");
    let p = meshCache.get(car);
    if (!p) {
      p = api.carMesh(car);
      meshCache.set(car, p);
      p.catch(() => meshCache.delete(car));
    }
    p.then((buf) => {
      const s = sc.current;
      if (cancelled || !s) return;
      const { geo, skin, chassis } = parseCarMesh(buf);
      for (const r of skin) geo.addGroup(r[0], r[1], 0);
      for (const r of chassis) geo.addGroup(r[0], r[1], 1);
      const paint = new THREE.MeshPhysicalMaterial({ color: 0x9a9aa2, ...finishLook(finish), side: THREE.DoubleSide });
      const dark = new THREE.MeshStandardMaterial({ color: 0x1b1b1f, roughness: 0.6, metalness: 0.2, side: THREE.DoubleSide });
      matRef.current = paint;
      const mesh = new THREE.Mesh(geo, [paint, dark]);
      mesh.name = "car";
      const old = s.scene.getObjectByName("car");
      if (old) s.scene.remove(old);
      s.scene.add(mesh);
      setState("ok");
    }).catch(() => !cancelled && setState("nomodel"));
    return () => {
      cancelled = true;
    };
  }, [car, sc]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const m = matRef.current;
    if (!m || state !== "ok") return;
    Object.assign(m, finishLook(finish));
    m.needsUpdate = true;
  }, [finish, state]);

  useEffect(() => {
    const m = matRef.current;
    if (!m || state !== "ok") return;
    if (!image) {
      m.map?.dispose();
      m.map = null;
      m.color.set(0x9a9aa2);
      m.needsUpdate = true;
      return;
    }
    let cancelled = false;
    loadTexture(image, false)
      .then((t) => {
        if (cancelled) return t.dispose();
        m.map?.dispose();
        m.map = t;
        m.color.set(0xffffff);
        m.needsUpdate = true;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [image, state]);

  return (
    <div className="stage stage-3d" ref={host} style={{ ["--rc" as string]: glow }}>
      {state === "nomodel" && image && <img src={image} alt="" />}
      {state !== "ok" && (
        <span className="stage-note">
          {state === "loading" ? `Loading the ${car}` : image ? `No 3D model for the ${car}, showing the flat image` : `No 3D model for the ${car}`}
        </span>
      )}
      {state === "ok" && <span className="stage-note">Drag to turn</span>}
    </div>
  );
}

/** A ball with the chosen texture. */
export function BallPreview({ image, glow, seeThrough }: { image: string | null; glow: string; seeThrough?: boolean }) {
  const host = useRef<HTMLDivElement>(null);
  const sc = useScene(host, glow);
  const matRef = useRef<THREE.MeshPhysicalMaterial | null>(null);

  useEffect(() => {
    const s = sc.current;
    if (!s) return;
    const mat = new THREE.MeshPhysicalMaterial({ color: 0x6b6b73, roughness: 0.45, clearcoat: 0.4 });
    const ball = new THREE.Mesh(new THREE.SphereGeometry(0.95, 96, 64), mat);
    s.scene.add(ball);
    s.camera.position.set(0, 0.9, 4.4);
    matRef.current = mat;
    return () => {
      s.scene.remove(ball);
      ball.geometry.dispose();
      mat.map?.dispose();
      mat.dispose();
    };
  }, [sc]);

  useEffect(() => {
    const m = matRef.current;
    if (!m) return;
    if (!image) {
      m.map?.dispose();
      m.map = null;
      m.color.set(0x6b6b73);
      m.needsUpdate = true;
      return;
    }
    let cancelled = false;
    loadTexture(image, true)
      .then((t) => {
        if (cancelled) return t.dispose();
        m.map?.dispose();
        m.map = t;
        m.color.set(0xffffff);
        m.needsUpdate = true;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [image]);

  // Same constant shell strength the game gets, so the preview matches what it will look like.
  useEffect(() => {
    const m = matRef.current;
    if (!m) return;
    m.transparent = !!seeThrough;
    m.opacity = seeThrough ? 0.4 : 1;
    m.side = seeThrough ? THREE.DoubleSide : THREE.FrontSide;
    m.depthWrite = !seeThrough;
    m.needsUpdate = true;
  }, [seeThrough, image]);

  return (
    <div className="stage stage-3d" ref={host} style={{ ["--rc" as string]: glow }}>
      <span className="stage-note">Drag to turn</span>
    </div>
  );
}
