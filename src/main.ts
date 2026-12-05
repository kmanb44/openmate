// The avatar viewer, ported from Riko's client/index.html.
// three.js and three-vrm are bundled by Vite, so nothing is loaded from the internet.
import * as THREE from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { VRMLoaderPlugin, VRMUtils, type VRM } from "@pixiv/three-vrm";

// ── Scene: white background (made transparent in milestone 1) ──
const renderer = new THREE.WebGLRenderer({ antialias: true });
renderer.setPixelRatio(devicePixelRatio);
renderer.setSize(innerWidth, innerHeight);
document.body.appendChild(renderer.domElement);

const scene = new THREE.Scene();
scene.background = new THREE.Color(0xffffff);
const camera = new THREE.PerspectiveCamera(30, innerWidth / innerHeight, 0.1, 20);
const light = new THREE.DirectionalLight(0xffffff, Math.PI);
light.position.set(1, 1, 1);
scene.add(light);

addEventListener("resize", () => {
  camera.aspect = innerWidth / innerHeight;
  camera.updateProjectionMatrix();
  renderer.setSize(innerWidth, innerHeight);
});

// ── Load her ──
const loader = new GLTFLoader();
loader.register((parser) => new VRMLoaderPlugin(parser));
const vrm: VRM = (await loader.loadAsync("/avatar.vrm")).userData.vrm;
VRMUtils.rotateVRM0(vrm); // older VRM 0.x models face away without this
scene.add(vrm.scene);

// Arms down. VRM 0.x models are mirrored on this axis, so the angle flips.
const arm = vrm.meta.metaVersion === "0" ? -1.3 : 1.3;
vrm.humanoid.getNormalizedBoneNode("leftUpperArm")!.rotation.z = -arm;
vrm.humanoid.getNormalizedBoneNode("rightUpperArm")!.rotation.z = arm;

// ── Camera: framed by her head height, so short and tall models look the same.
//    Drag to rotate, right-drag to move her, scroll to zoom. She glides a little after you let go. ──
const headY = vrm.humanoid.getNormalizedBoneNode("head")!.getWorldPosition(new THREE.Vector3()).y;
camera.position.set(0, headY * 0.94, headY * 1.37);
const controls = new OrbitControls(camera, renderer.domElement);
controls.target.set(0, headY * 0.9, 0);
controls.mouseButtons = { LEFT: THREE.MOUSE.ROTATE, MIDDLE: THREE.MOUSE.DOLLY, RIGHT: THREE.MOUSE.PAN };
controls.minDistance = 0.5;
controls.maxDistance = 5;
controls.enableDamping = true;
controls.dampingFactor = 0.08; // lower = longer glide

// ── Every frame ──
const clock = new THREE.Clock();
renderer.setAnimationLoop(() => {
  vrm.update(clock.getDelta());
  controls.update(); // runs the glide
  renderer.render(scene, camera);
});
