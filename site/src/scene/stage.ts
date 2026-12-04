// The hall behind the top half of the page: the wordmark and the real app windows stand on a wet floor,
// each lit from underneath. Scrolling moves the camera through it.
import * as THREE from "three";
import { Reflector } from "three/examples/jsm/objects/Reflector.js";
import { SVGLoader } from "three/examples/jsm/loaders/SVGLoader.js";
import { WORD, WORD_WIDTH } from "./word";

const COUNT = 5; // app windows
const LIGHTS = COUNT + 1; // plus the one under the wordmark
const RADIUS = 15.5, SPREAD = (26 * Math.PI) / 180;
const PW = 6.4, PH = 4, LIFT = 0.42;
const WORD_Z = 5;
const FOV = 28, TALL = 2 * Math.tan((FOV * Math.PI) / 360);

const smooth = (a: number, b: number, x: number) => { const t = Math.min(1, Math.max(0, (x - a) / (b - a))); return t * t * (3 - 2 * t); };
const mix = (a: number, b: number, t: number) => a + (b - a) * t;

const NOISE = /* glsl */ `
  float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
  float noise(vec2 p) {
    vec2 i = floor(p), f = fract(p); f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y);
  }`;
const OUT = "#include <tonemapping_fragment>\n#include <colorspace_fragment>";

function makeFloor(size: number) {
  const shader = {
    name: "WetFloor",
    uniforms: {
      color: { value: null }, tDiffuse: { value: null }, textureMatrix: { value: null },
      uSeg: { value: Array.from({ length: LIGHTS }, () => new THREE.Vector4()) },
      uCol: { value: Array.from({ length: LIGHTS }, () => new THREE.Vector3()) },
      uTime: { value: 0 }, uOn: { value: 0 }, uFar: { value: 46 },
      uWave: { value: new THREE.Vector4(0, 0, 99, 0) }, uWaveCol: { value: new THREE.Color() },
    },
    vertexShader: /* glsl */ `
      uniform mat4 textureMatrix; varying vec4 vUv; varying vec3 vW;
      void main() { vUv = textureMatrix * vec4(position, 1.0); vec4 w = modelMatrix * vec4(position, 1.0); vW = w.xyz; gl_Position = projectionMatrix * viewMatrix * w; }`,
    fragmentShader: /* glsl */ `
      uniform sampler2D tDiffuse; uniform vec4 uSeg[${LIGHTS}]; uniform vec3 uCol[${LIGHTS}]; uniform vec4 uWave; uniform vec3 uWaveCol;
      uniform float uTime, uOn, uFar; varying vec4 vUv; varying vec3 vW;
      ${NOISE}
      float segment(vec2 p, vec4 s) { vec2 a = p - s.xy, b = s.zw - s.xy; return length(a - b * clamp(dot(a, b) / dot(b, b), 0.0, 1.0)); }
      void main() {
        vec2 p = vW.xz;
        // Puddles are almost a mirror, the ground between them is rough.
        float wet = smoothstep(0.36, 0.62, noise(p * 0.42 + 7.0) * 0.65 + noise(p * 1.3) * 0.35);
        float bump = noise(p * 16.0) * 0.6 + noise(p * 43.0) * 0.4;
        // A ring of light that runs outward when something is switched.
        float r = length(p - uWave.xy), k = r - uWave.z;
        float ring = exp(-k * k * 5.0) * uWave.w;
        vec2 uv = vUv.xy / vUv.w + vec2(noise(p * 3.0 + uTime * 0.25) - 0.5, noise(p * 3.0 - uTime * 0.2) - 0.5) * 0.004 * wet + ring * 0.012 * sign(k);
        float rough = mix(0.011 + bump * 0.006, 0.0016, wet);
        float a0 = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715)))) * 6.283;
        vec3 refl = vec3(0.0);
        for (int i = 0; i < 14; i++) {
          float f = (float(i) + 0.5) / 14.0, a = a0 + float(i) * 2.4;
          refl += min(texture2D(tDiffuse, uv + vec2(cos(a) * 0.6, sin(a) * 1.9) * sqrt(f) * rough).rgb, vec3(4.0));
        }
        refl /= 14.0;
        vec3 v = normalize(cameraPosition - vW);
        vec3 col = refl * mix(0.34, 0.8, wet) * mix(0.55, 1.0, pow(1.0 - max(v.y, 0.0), 3.0));
        float grain = mix(0.55 + 0.75 * bump, 0.5, wet);
        for (int i = 0; i < ${LIGHTS}; i++) {
          float d = segment(p, uSeg[i]);
          col += uCol[i] * (exp(-d * 1.9) * 1.2 + exp(-d * 0.6) * 0.34) * grain + min(uCol[i], 1.0) * exp(-d * 11.0) * 0.5;
        }
        col += uWaveCol * ring * (0.25 + 0.5 * bump);
        col *= uOn * smoothstep(uFar, uFar - 24.0, length(vW.xz - cameraPosition.xz));
        gl_FragColor = vec4(col, 1.0);
        ${OUT}
      }`,
  };
  const r = new Reflector(new THREE.PlaneGeometry(90, 90), { textureWidth: size, textureHeight: size, multisample: 4, shader });
  r.rotation.x = -Math.PI / 2;
  const m = r.material as THREE.ShaderMaterial;
  m.transparent = true;
  m.blending = THREE.AdditiveBlending;
  m.depthWrite = false;
  return { mesh: r, u: m.uniforms };
}

/** Solid letters. They start one after the other like tubes, and the light below them follows the pointer. */
function makeWord(glow: THREE.IUniform<THREE.Color>) {
  const group = new THREE.Group();
  const u = { uGlow: glow, uAge: { value: 0 }, uFade: { value: 1 }, uLight: { value: 0.5 }, uTime: { value: 0 } };
  const loader = new SVGLoader();
  WORD.forEach((g, i) => {
    const mat = (side: number) =>
      new THREE.ShaderMaterial({
        transparent: true,
        side: THREE.DoubleSide,
        uniforms: { ...u, uI: { value: i }, uSide: { value: side } },
        vertexShader: "varying vec3 vP; varying vec3 vN; void main() { vP = position; vN = normal; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }",
        fragmentShader: /* glsl */ `
          uniform vec3 uGlow; uniform float uAge, uFade, uLight, uI, uSide, uTime; varying vec3 vP; varying vec3 vN;
          void main() {
            float t = uAge - uI * 0.12;
            float on = smoothstep(0.0, 0.06, t) * (1.0 - 0.8 * smoothstep(0.1, 0.14, t) * smoothstep(0.34, 0.26, t));
            float h = clamp((vP.y + 0.02) / 0.8, 0.0, 1.0);
            float near = exp(-pow((vP.x / ${WORD_WIDTH.toFixed(3)} - uLight) * 4.2, 2.0));
            vec3 low = uGlow * (1.15 + near * 1.7) + 0.06 + near * 0.12;
            vec3 face = mix(low, vec3(0.62 + near * 0.3), smoothstep(0.0, 0.5 + near * 0.28, h));
            // Edges catch the light from below.
            vec3 edge = uGlow * (0.1 + max(-vN.y, 0.0) * (2.2 + near * 3.0) + 0.5 * (1.0 - h));
            gl_FragColor = vec4(mix(face, edge, uSide) * mix(0.025, 1.0, on), uFade);
            ${OUT}
          }`,
      });
    const front = mat(0), sides = mat(1);
    for (const path of loader.parse(`<svg xmlns="http://www.w3.org/2000/svg"><path d="${g.d}"/></svg>`).paths)
      group.add(new THREE.Mesh(new THREE.ExtrudeGeometry(SVGLoader.createShapes(path), { depth: 0.16, bevelEnabled: false, curveSegments: 12 }).translate(g.x, 0, -0.16), [front, sides]));
  });
  for (const m of group.children) m.position.x = -WORD_WIDTH / 2;
  return { group, u };
}

function makeWindow() {
  const u = { tShot: { value: null as THREE.Texture | null }, uReady: { value: 0 }, uLit: { value: 0 }, uCol: { value: new THREE.Color() }, uShine: { value: new THREE.Vector2() } };
  const mat = new THREE.ShaderMaterial({
    uniforms: u, transparent: true, side: THREE.DoubleSide,
    vertexShader: "varying vec2 vUv; void main() { vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }",
    fragmentShader: /* glsl */ `
      uniform sampler2D tShot; uniform float uReady, uLit; uniform vec3 uCol; uniform vec2 uShine; varying vec2 vUv;
      void main() {
        vec2 size = vec2(${PW.toFixed(1)}, ${PH.toFixed(1)}), p = (vUv - 0.5) * size;
        vec2 q = abs(p) - size * 0.5 + 0.15;
        float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - 0.15;
        float w = fwidth(d);
        float a = smoothstep(w, -w, d);
        // Outside the rounded corners nothing may be drawn, or the square pane still hides the glow behind it.
        if (a * uLit <= 0.0) discard;
        vec3 shot = texture2D(tShot, vUv).rgb * uReady;
        float up = vUv.y;
        vec3 col = shot * (0.02 + uLit * 0.98);
        col += uCol * exp(-up * 9.0) * 0.16 * uLit;
        col += vec3(0.018) * smoothstep(0.5, 0.0, distance(vUv, uShine * 0.5 + 0.5)) * uLit;
        float rim = smoothstep(-0.03 - w, -0.03 + w, d);
        col = mix(col, (uCol * (0.25 + 2.2 * exp(-up * 5.0)) + 0.1) * (0.07 + uLit), rim);
        gl_FragColor = vec4(col, a * smoothstep(0.0, 0.14, uLit));
        #include <colorspace_fragment>
      }`,
  });
  const group = new THREE.Group();
  const pane = new THREE.Mesh(new THREE.PlaneGeometry(PW, PH), mat);
  pane.position.y = LIFT + PH / 2;
  const tube = new THREE.MeshBasicMaterial({ color: 0xffffff });
  const bar = new THREE.Mesh(new THREE.CapsuleGeometry(0.022, PW * 0.84, 6, 12).rotateZ(Math.PI / 2), tube);
  bar.position.y = LIFT - 0.16;
  group.add(pane, bar);
  return { group, pane, tube, u };
}

/** Soft light in the air around a lamp. */
function makeHaze(w: number, h: number) {
  const u = { uCol: { value: new THREE.Color() }, uTime: { value: 0 } };
  const mesh = new THREE.Mesh(
    new THREE.PlaneGeometry(w, h).translate(0, h / 2, 0),
    new THREE.ShaderMaterial({
      uniforms: u, transparent: true, depthWrite: false, blending: THREE.AdditiveBlending, side: THREE.DoubleSide,
      vertexShader: "varying vec2 vUv; void main() { vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }",
      fragmentShader: /* glsl */ `
        uniform vec3 uCol; uniform float uTime; varying vec2 vUv; ${NOISE}
        void main() {
          float x = abs(vUv.x - 0.5) * 2.0;
          float smoke = 0.6 + 0.8 * noise(vec2(vUv.x * 7.0 + uTime * 0.06, vUv.y * 3.0 - uTime * 0.1)) * noise(vec2(vUv.x * 15.0 - uTime * 0.05, vUv.y * 6.0 - uTime * 0.16));
          float f = exp(-vUv.y * 4.6) * pow(max(1.0 - x * x, 0.0), 2.0) * smoothstep(1.0, 0.6, vUv.y) * smoke;
          gl_FragColor = vec4(uCol * f, 1.0);
          ${OUT}
        }`,
    }),
  );
  return { mesh, u };
}

function makeDust(count: number) {
  const g = new THREE.BufferGeometry();
  const pos = new Float32Array(count * 3), seed = new Float32Array(count);
  for (let i = 0; i < count; i++) {
    pos.set([(Math.random() - 0.5) * 30, Math.random() * 6, 14 - Math.random() * 28], i * 3);
    seed[i] = Math.random();
  }
  g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
  g.setAttribute("seed", new THREE.BufferAttribute(seed, 1));
  const u = { uTime: { value: 0 }, uCol: { value: new THREE.Color() }, uPx: { value: 1 } };
  const mesh = new THREE.Points(
    g,
    new THREE.ShaderMaterial({
      uniforms: u, transparent: true, depthWrite: false, blending: THREE.AdditiveBlending,
      vertexShader: /* glsl */ `
        attribute float seed; uniform float uTime, uPx; varying float vA;
        void main() {
          vec3 p = position;
          p.y = mod(p.y + uTime * (0.05 + seed * 0.12), 6.0);
          p.x += sin(uTime * 0.2 + seed * 40.0) * 0.5; p.z += cos(uTime * 0.17 + seed * 70.0) * 0.5;
          vec4 mv = modelViewMatrix * vec4(p, 1.0);
          vA = exp(-p.y * 0.55) * min(1.0, p.y * 3.0) * (0.5 + 0.5 * sin(uTime * (0.4 + seed) + seed * 90.0)) * smoothstep(0.6, 3.0, -mv.z);
          gl_PointSize = uPx * (18.0 + seed * 26.0) / -mv.z; gl_Position = projectionMatrix * mv;
        }`,
      fragmentShader: `uniform vec3 uCol; varying float vA; void main() { float d = length(gl_PointCoord - 0.5) * 2.0; gl_FragColor = vec4((uCol + 0.12) * vA * pow(max(1.0 - d, 0.0), 2.0), 1.0);\n#include <colorspace_fragment>\n}`,
    }),
  );
  mesh.frustumCulled = false;
  return { mesh, u };
}

export interface StageOptions {
  /** No motion of its own: the picture only changes when the visitor does something. */
  still: boolean;
  small: boolean;
  shots: string[];
  colors: string[];
  onLost(): void;
}
export type Stage = ReturnType<typeof createStage>;

/** A part of the screen in CSS pixels. */
export interface Box { x: number; y: number; w: number; h: number }
/** Camera place and target, plus how far the picture is shifted right (ox) and up (oy), as parts of the screen. */
interface Pose { p: number[]; t: number[]; ox: number; oy: number }

export function createStage(canvas: HTMLCanvasElement, opts: StageOptions) {
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, powerPreference: "high-performance" });
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.setClearColor(0x0c0c0e, 1);
  canvas.addEventListener("webglcontextlost", opts.onLost);
  const sharpest = () => Math.min(window.devicePixelRatio || 1, opts.small ? 1.6 : 1.75);
  let ratio = window.devicePixelRatio, dpr = sharpest();

  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(FOV, 1, 0.1, 90);
  const glow = { value: new THREE.Color("#a26bff") }, glowTo = new THREE.Color("#a26bff");

  const floor = makeFloor(opts.small ? 512 : 1024);
  const word = makeWord(glow);
  word.group.position.z = WORD_Z;
  const wordHaze = makeHaze(1, 4.5);
  wordHaze.mesh.position.z = WORD_Z - 0.5;
  const dust = makeDust(opts.small ? 90 : 190);
  scene.add(floor.mesh, word.group, wordHaze.mesh, dust.mesh);

  const windows = Array.from({ length: COUNT }, (_, i) => {
    const a = (i - (COUNT - 1) / 2) * SPREAD;
    const w = makeWindow();
    const x = Math.sin(a) * RADIUS, z = -Math.cos(a) * RADIUS;
    w.group.position.set(x, 0, z);
    w.group.rotation.y = -a;
    const haze = makeHaze(PW * 1.7, 5.4);
    haze.mesh.position.z = -0.4;
    w.group.add(haze.mesh);
    scene.add(w.group);
    const hx = Math.cos(a) * PW * 0.42, hz = Math.sin(a) * PW * 0.42;
    (floor.u.uSeg.value as THREE.Vector4[])[i].set(x - hx, z - hz, x + hx, z + hz);
    return { ...w, haze, a, x, z, color: new THREE.Color(opts.colors[i]), power: 0, on: true, delay: 0 };
  });
  const white = new THREE.Color(0.75, 0.77, 0.82);

  let w = 1, h = 1, progress = 0, shown = 0, born = -1, last = 0, raf = 0, running = false, frames = 0, slow = 0;
  let px = 0, py = 0, sx = 0, sy = 0, lightX = 0.5, waveAge = 99, setupOn = true;
  const wave = floor.u.uWave.value as THREE.Vector4;

  /* Where the camera stands and looks for each step: 0 wordmark, 1 to 5 windows, 6 all of them. The page says
     for each step how much room its picture has (boxes), so no screen size can push a picture under the text. */
  let boxes: (Box | undefined)[] = [], poses: Pose[] = [], wordScale = 1;
  const probe = new THREE.PerspectiveCamera(FOV, 1, 0.1, 90);

  /** The corners of each app window and the ends of its light bar. */
  const corners = windows.map((win) => {
    win.group.updateMatrixWorld(true);
    return [[PW / 2, LIFT + PH], [PW / 2, LIFT], [PW * 0.42, LIFT - 0.18]]
      .flatMap(([x, y]) => [new THREE.Vector3(-x, y, 0), new THREE.Vector3(x, y, 0)])
      .map((v) => v.applyMatrix4(win.group.matrixWorld));
  });

  /** Where points land on the screen for a pose, before its shift. */
  function extent(pose: Pose, points: THREE.Vector3[]) {
    probe.aspect = w / h;
    probe.updateProjectionMatrix();
    probe.position.set(pose.p[0], pose.p[1], pose.p[2]);
    probe.lookAt(pose.t[0], pose.t[1], pose.t[2]);
    probe.updateMatrixWorld(true);
    const box = new THREE.Box2();
    const v = new THREE.Vector3(), at = new THREE.Vector2();
    for (const point of points) {
      v.copy(point).project(probe);
      box.expandByPoint(at.set(((v.x + 1) / 2) * w, ((1 - v.y) / 2) * h));
    }
    return box;
  }
  /** The same view from k times as far away. */
  const away = (pose: Pose, k: number): Pose => ({ ...pose, p: [mix(pose.t[0], pose.p[0], k), pose.p[1], mix(pose.t[2], pose.p[2], k)] });

  /** As large as the box allows, in the middle of it. */
  function fill(pose: Pose, points: THREE.Vector3[], box: Box): Pose {
    let at = pose, e = extent(at, points);
    for (let n = 0; n < 6; n++) {
      at = away(at, Math.max((e.max.x - e.min.x) / box.w, (e.max.y - e.min.y) / box.h));
      e = extent(at, points);
    }
    return { ...at, ox: (box.x + box.w / 2 - (e.min.x + e.max.x) / 2) / w, oy: ((e.min.y + e.max.y) / 2 - box.y - box.h / 2) / h };
  }

  /** The pose as designed, unless it would run out of its box: then smaller and higher, no more than needed.
     On a tall screen the picture also comes down, so it does not float far above its text. */
  function keepClear(pose: Pose, points: THREE.Vector3[], box: Box | undefined): Pose {
    if (!box || box.h < 40) return pose;
    let at = pose, e = extent(at, points);
    for (let n = 0; n < 6 && (e.max.y - e.min.y) / box.h > 1.001; n++) {
      at = away(at, (e.max.y - e.min.y) / box.h);
      e = extent(at, points);
    }
    const top = e.min.y - at.oy * h, bottom = e.max.y - at.oy * h;
    let lift = bottom > box.y + box.h ? bottom - box.y - box.h : Math.min(0, top - box.y);
    if (h > w) {
      // Picture and reflection together, in the middle of the room.
      const both = extent(at, [...points, ...points.map((p) => new THREE.Vector3(p.x, -p.y, p.z))]);
      const middle = (both.min.y + both.max.y) / 2 - at.oy * h - box.y - box.h / 2;
      lift = Math.max(bottom - box.y - box.h, Math.min(lift, middle));
    }
    return { ...at, oy: at.oy + lift / h };
  }

  function layout() {
    const aspect = w / h;
    const wide = smooth(0.95, 1.35, aspect);

    const near = mix(11.5, 15, wide);
    wordScale = Math.min(1.95, (near * TALL * aspect * 0.9) / WORD_WIDTH);
    word.group.scale.setScalar(wordScale);
    word.group.position.y = 0.3 + 0.2 * wordScale;
    word.group.updateMatrixWorld(true);
    const { min, max } = new THREE.Box3().setFromObject(word.group);
    const letters = [min.x, max.x].flatMap((x) => [min.y, max.y].map((y) => new THREE.Vector3(x, y, max.z)));
    const hero = keepClear({ p: [0, 2.9, WORD_Z + near], t: [0, 1.1, WORD_Z], ox: 0, oy: mix(0.33, 0.1, wide) }, letters, boxes[0]);

    const apps = windows.map((win, n) => {
      let box = boxes[n + 1];
      if (!box || box.w < 40 || box.h < 40) box = { x: w * 0.05, y: h * 0.1, w: w * 0.9, h: h * 0.65 };
      // Beside its text a window is seen a little from the side, so it has depth.
      const turn = win.a + (box.x > w * 0.15 ? 0.2 : 0);
      const t = [win.x, LIFT + PH / 2 - 0.12, win.z];
      return fill({ p: [win.x - Math.sin(turn) * 12, 2.2, win.z + Math.cos(turn) * 12], t, ox: 0, oy: 0 }, corners[n], box);
    });

    const d = Math.max(25, mix(11.5, 33, wide) / (TALL * aspect));
    const all = keepClear({ p: [0, 3.3, d - 9], t: [0, 1.7, -9], ox: 0, oy: mix(0.23, 0.12, wide) }, corners.flat(), boxes[COUNT + 1]);
    poses = [hero, ...apps, all];
  }

  function resize() {
    w = canvas.clientWidth || 1;
    h = canvas.clientHeight || 1;
    // Moving the window to another monitor can change how many real pixels a CSS pixel has.
    if (window.devicePixelRatio !== ratio) {
      ratio = window.devicePixelRatio;
      dpr = sharpest();
    }
    renderer.setPixelRatio(dpr);
    renderer.setSize(w, h, false);
    camera.aspect = w / h;
    dust.u.uPx.value = (h * dpr) / 800;
    layout();
    if (!running) frame(performance.now(), true);
  }

  function frame(now: number, once = false) {
    if (!once) raf = requestAnimationFrame(frame);
    const dt = Math.min(0.05, last ? (now - last) / 1000 : 0.016);
    if (!once && last) {
      // Weak graphics: lower the resolution step by step while frames take too long.
      frames++;
      if (now - last > 26) slow++;
      if (frames >= 50) {
        if (slow > 25 && dpr > 0.8) { dpr = Math.max(0.8, dpr * 0.8); renderer.setPixelRatio(dpr); renderer.setSize(w, h, false); dust.u.uPx.value = (h * dpr) / 800; }
        frames = slow = 0;
      }
    }
    last = now;
    if (born < 0) born = now;
    const age = opts.still ? 9 : (now - born) / 1000;
    const time = opts.still ? 4 : now / 1000;
    const k = (rate: number) => (opts.still ? 1 : 1 - Math.exp(-rate * dt));

    shown += (progress - shown) * k(6);
    sx += (px - sx) * k(3.5);
    sy += (py - sy) * k(3.5);
    glow.value.lerp(glowTo, k(4));

    /* Camera */
    const i = Math.min(COUNT, Math.max(0, Math.floor(shown)));
    const t = smooth(0.04, 0.96, shown - i);
    const A = poses[i], B = poses[i + 1];
    const at = (a: number[], b: number[], n: number) => mix(a[n], b[n], t);
    const still = opts.still ? 0 : 1;
    camera.position.set(at(A.p, B.p, 0) + sx * 0.4 * still, at(A.p, B.p, 1) - sy * 0.22 * still + Math.sin(time * 0.5) * 0.03 * still, at(A.p, B.p, 2));
    // Between two windows the camera steps back, so the move has a swing.
    if (i > 0 && i < COUNT) camera.position.z += Math.sin(t * Math.PI) * 1.6;
    camera.lookAt(at(A.t, B.t, 0), at(A.t, B.t, 1), at(A.t, B.t, 2));
    camera.setViewOffset(w, h, -mix(A.ox, B.ox, t) * w, mix(A.oy, B.oy, t) * h, w, h);
    camera.updateProjectionMatrix();

    /* Wordmark */
    const span = (camera.position.z - WORD_Z) * TALL * (w / h);
    const ws = wordScale;
    const gone = 1 - smooth(0.3, 0.62, shown);
    const lit = smooth(0.35, 1.9, age);
    word.group.visible = wordHaze.mesh.visible = gone > 0.002;
    word.u.uAge.value = age - 0.35;
    word.u.uFade.value = gone;
    const idle = 0.5 + Math.sin(time * 0.45) * 0.42;
    const aim = opts.small || !px ? idle : 0.5 + (sx * span) / 2 / (WORD_WIDTH * ws);
    lightX += (aim - lightX) * k(4);
    word.u.uLight.value = lightX;
    const half = (WORD_WIDTH * ws) / 2;
    wordHaze.mesh.scale.x = half * 2.7;
    wordHaze.u.uCol.value.copy(glow.value).multiplyScalar(0.5 * lit * gone);
    wordHaze.u.uTime.value = time;
    const seg = floor.u.uSeg.value as THREE.Vector4[], col = floor.u.uCol.value as THREE.Vector3[];
    const lean = (lightX - 0.5) * half * 0.6;
    seg[COUNT].set(-half * 0.8 + lean, WORD_Z, half * 0.8 + lean, WORD_Z);
    col[COUNT].set(glow.value.r, glow.value.g, glow.value.b).multiplyScalar(1.25 * lit * gone);

    /* Windows */
    const all = smooth(COUNT + 0.15, COUNT + 0.8, shown);
    windows.forEach((win, n) => {
      const near = smooth(0.8, 0.25, Math.abs(shown - (n + 1)));
      win.delay -= dt;
      if (win.delay <= 0 || opts.still) win.on = setupOn;
      const want = Math.max(near, all * (win.on ? 1 : 0.26));
      win.power += (want - win.power) * k(win.on ? 7 : 5);
      const tint = win.on || all < 0.5 ? win.color : white;
      win.u.uCol.value.lerp(tint, k(6));
      win.u.uLit.value = win.power;
      const c = win.u.uCol.value;
      win.tube.color.copy(c).multiplyScalar(3 * win.power);
      win.group.visible = win.power > 0.004;
      win.haze.u.uCol.value.copy(c).multiplyScalar(0.34 * win.power);
      win.haze.u.uTime.value = time + n * 9;
      col[n].set(c.r, c.g, c.b).multiplyScalar(1.15 * win.power);
      win.pane.rotation.y = sx * 0.07 * near * still;
      win.pane.rotation.x = sy * 0.04 * near * still;
      win.pane.position.y = LIFT + PH / 2 + Math.sin(time * 0.8 + n) * 0.025 * still;
      win.u.uShine.value.set(sx, -sy);
    });

    /* Floor and air */
    waveAge += dt;
    wave.z = waveAge * 13;
    wave.w = opts.still ? 0 : Math.max(0, 1 - waveAge / 2.2);
    floor.u.uTime.value = time;
    floor.u.uFar.value = Math.max(46, camera.position.z + 36);
    floor.u.uOn.value = smooth(0, 1.2, age);
    dust.u.uTime.value = time;
    dust.u.uCol.value.copy(glow.value).multiplyScalar(0.8 * lit);

    renderer.render(scene, camera);
  }

  function ripple(x: number, z: number, c: THREE.Color) {
    wave.x = x;
    wave.y = z;
    waveAge = 0;
    (floor.u.uWaveCol.value as THREE.Color).copy(c);
  }

  const loader = new THREE.TextureLoader();
  const load = (n: number) =>
    loader.loadAsync(opts.shots[n]).then((tex) => {
      tex.colorSpace = THREE.SRGBColorSpace;
      tex.anisotropy = renderer.capabilities.getMaxAnisotropy();
      renderer.initTexture(tex);
      windows[n].u.tShot.value = tex;
      windows[n].u.uReady.value = 1;
      redraw();
    });
  const redraw = () => { if (!running) frame(performance.now(), true); };

  new ResizeObserver(resize).observe(canvas);

  return {
    /** Compiles everything first, so the opening does not stutter. */
    async ready() { await renderer.compileAsync(scene, camera); resize(); born = -1; },
    /** The app pictures come after the opening, one at a time. */
    async loadShots() { for (let n = 0; n < COUNT; n++) await load(n).catch(() => undefined); },
    start() { if (!running) { running = true; last = 0; raf = requestAnimationFrame(frame); } },
    stop() { running = false; cancelAnimationFrame(raf); },
    redraw,
    setProgress(p: number) { progress = p; },
    /** The room for each step's picture, measured from the page. */
    setBoxes(next: (Box | undefined)[]) {
      boxes = next;
      layout();
      redraw();
    },
    setGlow(hex: string) { glowTo.set(hex); redraw(); },
    pointer(x: number, y: number) { px = x; py = y; },
    /** A ring of light from under the pointer. */
    tap(x: number, y: number) {
      const ray = new THREE.Raycaster();
      ray.setFromCamera(new THREE.Vector2(x, y), camera);
      const hit = ray.ray.intersectPlane(new THREE.Plane(new THREE.Vector3(0, 1, 0), 0), new THREE.Vector3());
      if (hit && hit.distanceTo(camera.position) < 40) ripple(hit.x, hit.z, glow.value);
      else ripple(0, shown < 0.5 ? WORD_Z : -RADIUS * 0.8, glow.value);
    },
    /** Switches all windows between "your setup" and "original files", one after the other. */
    setSetup(on: boolean) {
      setupOn = on;
      windows.forEach((win, n) => (win.delay = (on ? n : COUNT - 1 - n) * 0.13));
      ripple(0, -4, on ? glow.value : white);
      redraw();
    },
  };
}
