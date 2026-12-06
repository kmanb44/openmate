// The avatar viewer, ported from Riko's client/index.html.
// three.js and three-vrm are bundled by Vite, so nothing is loaded from the internet.
import * as THREE from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { VRMLoaderPlugin, VRMUtils, type VRM } from "@pixiv/three-vrm";
import { VRMAnimationLoaderPlugin, createVRMAnimationClip, type VRMAnimation } from "@pixiv/three-vrm-animation";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { bringToLife } from "./life";
import { createPerch, type Behavior } from "./perch";

const appWindow = getCurrentWindow();

// ── Scene: transparent, so only she shows on the desktop ──
const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
renderer.setClearColor(0x000000, 0);
renderer.setPixelRatio(devicePixelRatio);
renderer.setSize(innerWidth, innerHeight);
document.body.appendChild(renderer.domElement);

const scene = new THREE.Scene();
const camera = new THREE.PerspectiveCamera(30, innerWidth / innerHeight, 0.1, 20);
const light = new THREE.DirectionalLight(0xffffff, Math.PI);
light.position.set(1, 1, 1);
scene.add(light);

addEventListener("resize", () => {
  camera.aspect = innerWidth / innerHeight;
  camera.updateProjectionMatrix();
  renderer.setSize(innerWidth, innerHeight);
});

// ── Load her: the character chosen in the tray menu, or the built-in one ──
const loader = new GLTFLoader();
loader.register((parser) => new VRMLoaderPlugin(parser));
async function loadCharacter(): Promise<VRM> {
  try {
    // Rust sends the imported model's file; an empty answer means the built-in character.
    const model = await invoke<ArrayBuffer>("character_model");
    if (model.byteLength > 0) {
      const imported: VRM | undefined = (await loader.parseAsync(model, "")).userData.vrm;
      if (imported) return imported;
    }
  } catch (e) {
    console.error("Could not load the chosen character; showing the default one.", e);
  }
  return (await loader.loadAsync("/avatar.vrm")).userData.vrm;
}
const vrm = await loadCharacter();
VRMUtils.rotateVRM0(vrm); // older VRM 0.x models face away without this
scene.add(vrm.scene);
// Draw both sides of every surface, so the inside of clothing shows when she is seen from below.
// Outlines stay as they are: they only work by drawing the back side.
vrm.scene.traverse((object) => {
  if (!(object instanceof THREE.Mesh)) return;
  for (const material of [object.material].flat() as (THREE.Material & { isOutline?: boolean })[]) {
    if (material.isOutline) continue;
    material.side = THREE.DoubleSide;
    material.needsUpdate = true;
  }
});

// ── Camera: framed by her head height, so short and tall models look the same.
//    Drag her to move her around the desktop, right-drag to turn her, scroll to resize her.
//    She keeps turning a little after you let go. ──
const headY = vrm.humanoid.getNormalizedBoneNode("head")!.getWorldPosition(new THREE.Vector3()).y;
// Whole body in view, head to feet, with room above her hair. The framing never changes;
// resizing changes the window.
camera.position.set(0, headY * 0.6, headY * 2.6);
const controls = new OrbitControls(camera, renderer.domElement);
controls.target.set(0, headY * 0.55, 0);
controls.mouseButtons = { LEFT: null, MIDDLE: null, RIGHT: THREE.MOUSE.ROTATE };
// Tilt at most 30° up or down, so turning her can never push her out of the window.
controls.minPolarAngle = THREE.MathUtils.degToRad(60);
controls.maxPolarAngle = THREE.MathUtils.degToRad(120);
controls.enablePan = false;
controls.enableZoom = false;
controls.enableDamping = true;
controls.dampingFactor = 0.08; // lower = longer glide
// The view from the front, as it is before anyone turns her: she returns to it when she sits.
const frontCamera = camera.clone();
frontCamera.lookAt(controls.target);
frontCamera.updateMatrixWorld();
const front = new THREE.Spherical().setFromVector3(camera.position.clone().sub(controls.target));
const view = new THREE.Spherical();
const offset = new THREE.Vector3();

// Breathing, blinking, looking at the cursor and reacting to clicks and being carried.
const life = bringToLife(vrm, camera, frontCamera, headY, {
  walkBy: (dx) => invoke<boolean>("walk_by", { dx }),
  onLanded: () => perch.landed(),
  say: (trigger) => invoke("voice_trigger", { trigger }),
});
// Rust plays her voicelines and tells us how loud each moment is, for her mouth.
listen<{ envelope: number[]; hop: number; expression: string | null }>("speaking", ({ payload }) =>
  life.speak(payload.envelope, payload.hop, payload.expression),
).then(() => invoke("voice_trigger", { trigger: "start" }));
// Sitting on, falling onto and climbing other windows.
const perch = createPerch(life);
setTimeout(() => perch.landed(), 1000); // sit back down (or fall) where she was left last time
// Tray → Behavior.
const FRAMES_PER_SECOND = { saver: 30, balanced: 60, smoothest: Infinity };
let frameEvery = 1000 / FRAMES_PER_SECOND.balanced; // milliseconds
const applyBehavior = (b: Behavior) => {
  life.setBehavior(b.walk, b.activity);
  perch.setBehavior(b);
  frameEvery = 1000 / FRAMES_PER_SECOND[b.performance];
};
invoke<Behavior>("behavior").then(applyBehavior);
listen<Behavior>("behavior", ({ payload }) => applyBehavior(payload));
// Tray → Move to: she was put on another screen.
listen("placed", () => {
  life.movingWindow();
  perch.placed();
});

// Animation clips from her character pack (`animations/*.vrma`), played now and then.
async function loadClips(): Promise<THREE.AnimationClip[]> {
  const names = await invoke<string[]>("character_animations").catch(() => [] as string[]);
  const clipLoader = new GLTFLoader();
  clipLoader.register((parser) => new VRMAnimationLoaderPlugin(parser));
  const clips: THREE.AnimationClip[] = [];
  for (const name of names) {
    try {
      const file = await invoke<ArrayBuffer>("character_animation", { name });
      const animation: VRMAnimation | undefined = (await clipLoader.parseAsync(file, "")).userData.vrmAnimations?.[0];
      if (!animation) throw new Error("not a VRM animation");
      const clip = createVRMAnimationClip(animation, vrm);
      clip.name = name;
      clips.push(clip);
    } catch (e) {
      console.error(`Could not load the animation ${name}; skipping it.`, e);
    }
  }
  return clips;
}
loadClips().then(life.setClips);
appWindow.onMoved(({ payload }) => life.windowMoved(payload.x / devicePixelRatio, payload.y / devicePixelRatio));

// While she is pressed or carried, ask Rust about the mouse button: the OS drag hides the
// release from the page, and only the release should set her down.
setInterval(async () => {
  if (life.watchingButton()) life.button(await invoke<boolean | null>("primary_button_down").catch(() => null));
}, 50);

// Left-drag picks up the whole window, so she moves across the desktop.
// The press is kept from OrbitControls: on Windows the OS drag swallows the release,
// so OrbitControls would think the button is still down and ignore the next right-drag.
renderer.domElement.addEventListener(
  "pointerdown",
  (e) => {
    if (e.button !== 0) return;
    e.stopImmediatePropagation();
    life.pressed();
    perch.pressed();
    appWindow.startDragging();
  },
  { capture: true },
);

// Scroll resizes the whole window (in Rust), so zooming in never crops her.
renderer.domElement.addEventListener(
  "wheel",
  (e) => {
    e.preventDefault();
    life.movingWindow();
    invoke("resize_by", { factor: Math.exp(-e.deltaY * 0.001) });
  },
  { passive: false },
);

// ── Click-through: clicks on empty space go to the apps underneath.
//    A click-through window gets no mouse events, so Rust reports where the cursor is,
//    and we check whether she is drawn on that pixel. She also looks at it. ──
let cursor: [number, number] | null = null; // relative to the window, may be outside it
let cursorMoved = false;
let clickThrough = false;
// Some systems (Linux on Wayland) never tell apps where the cursor is.
// There we give up on click-through and keep her clickable everywhere in her window.
const poll = setInterval(async () => {
  try {
    cursor = await invoke<[number, number]>("cursor_position");
    cursorMoved = true;
  } catch {
    clearInterval(poll);
    cursor = null;
    clickThrough = false;
    appWindow.setIgnoreCursorEvents(false);
  }
}, 50);

const gl = renderer.getContext();
const pixel = new Uint8Array(4);
function updateClickThrough() {
  let onHer = false;
  if (cursor && cursor[0] >= 0 && cursor[1] >= 0 && cursor[0] < innerWidth && cursor[1] < innerHeight) {
    // Must run right after render(): the drawing is only readable until the frame ends.
    const ratio = renderer.getPixelRatio();
    const x = Math.floor(cursor[0] * ratio);
    const y = renderer.domElement.height - 1 - Math.floor(cursor[1] * ratio);
    gl.readPixels(x, y, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel);
    onHer = pixel[3] > 0;
  }
  if (clickThrough === onHer) {
    clickThrough = !onHer;
    appWindow.setIgnoreCursorEvents(clickThrough);
  }
}

// ── Every frame ──
const clock = new THREE.Clock();
let nextFrame = 0;
renderer.setAnimationLoop((now) => {
  // Tray → Performance: skip screen refreshes to stay under the limit. The small margin keeps a
  // 60 Hz screen at 60 fps, and stepping from the last target keeps the average right on others.
  if (now < nextFrame - 2) return;
  nextFrame = Math.max(nextFrame + frameEvery, now);
  const dt = Math.min(clock.getDelta(), 0.1); // no jump after the window was hidden
  life.update(dt, cursor);
  vrm.update(dt);
  // No turning her while she sits on a window, and she turns back to face you.
  const sitting = life.isSitting();
  controls.enabled = !sitting;
  if (sitting) {
    view.setFromVector3(offset.subVectors(camera.position, controls.target));
    const rate = 1 - Math.exp(-dt * 6);
    view.theta += Math.atan2(Math.sin(front.theta - view.theta), Math.cos(front.theta - view.theta)) * rate;
    view.phi += (front.phi - view.phi) * rate;
    camera.position.setFromSpherical(view).add(controls.target);
  }
  controls.update(); // runs the glide
  renderer.render(scene, camera);
  if (cursorMoved) {
    cursorMoved = false;
    updateClickThrough();
  }
});
