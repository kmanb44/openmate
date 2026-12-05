// The avatar viewer, ported from Riko's client/index.html.
// three.js and three-vrm are bundled by Vite, so nothing is loaded from the internet.
import * as THREE from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { VRMLoaderPlugin, VRMUtils, type VRM } from "@pixiv/three-vrm";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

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

// Arms down. VRM 0.x models are mirrored on this axis, so the angle flips.
const arm = vrm.meta.metaVersion === "0" ? -1.3 : 1.3;
vrm.humanoid.getNormalizedBoneNode("leftUpperArm")!.rotation.z = -arm;
vrm.humanoid.getNormalizedBoneNode("rightUpperArm")!.rotation.z = arm;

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

// Left-drag picks up the whole window, so she moves across the desktop.
// The press is kept from OrbitControls: on Windows the OS drag swallows the release,
// so OrbitControls would think the button is still down and ignore the next right-drag.
renderer.domElement.addEventListener(
  "pointerdown",
  (e) => {
    if (e.button !== 0) return;
    e.stopImmediatePropagation();
    appWindow.startDragging();
  },
  { capture: true },
);

// Scroll resizes the whole window (in Rust), so zooming in never crops her.
renderer.domElement.addEventListener(
  "wheel",
  (e) => {
    e.preventDefault();
    invoke("resize_by", { factor: Math.exp(-e.deltaY * 0.001) });
  },
  { passive: false },
);

// ── Click-through: clicks on empty space go to the apps underneath.
//    A click-through window gets no mouse events, so Rust reports where the cursor is,
//    and we check whether she is drawn on that pixel. ──
let cursor: [number, number] | null = null;
let cursorMoved = false;
let clickThrough = false;
// Some systems (Linux on Wayland) never tell apps where the cursor is.
// There we give up on click-through and keep her clickable everywhere in her window.
const poll = setInterval(async () => {
  try {
    cursor = await invoke<[number, number] | null>("cursor_in_window");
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
  if (cursor) {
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
renderer.setAnimationLoop(() => {
  vrm.update(clock.getDelta());
  controls.update(); // runs the glide
  renderer.render(scene, camera);
  if (cursorMoved) {
    cursorMoved = false;
    updateClickThrough();
  }
});
