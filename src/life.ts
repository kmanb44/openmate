// Her body language: breathing, blinking, looking at the cursor, glancing around when you
// are away, a little hop when clicked, swinging while carried, and a bob when set down.
// Everything is procedural, so it works on any VRM model without animation files.
import * as THREE from "three";
import type { VRM, VRMHumanBoneName } from "@pixiv/three-vrm";

/** How long she waits after the window stops moving before she counts as set down, in seconds. */
const LAND_AFTER = 0.3;
/** A press that has not moved the window by then is a click, in seconds. */
const CLICK_AFTER = 0.35;
/** With no cursor movement for this long, she starts glancing around, in seconds. */
const IDLE_AFTER = 6;

export function bringToLife(vrm: VRM, camera: THREE.PerspectiveCamera, headY: number) {
  // rotateVRM0 turns VRM 0.x models around, which flips their bones' x and z axes.
  const s = vrm.meta.metaVersion === "0" ? -1 : 1;
  const bone = (name: VRMHumanBoneName) => vrm.humanoid.getNormalizedBoneNode(name);
  const spine = bone("spine")!;
  const chest = bone("chest");
  const neck = bone("neck");
  const head = bone("head")!;
  const shoulders = [bone("leftShoulder"), bone("rightShoulder")];
  const upperArms = [bone("leftUpperArm")!, bone("rightUpperArm")!];
  const upperLegs = [bone("leftUpperLeg"), bone("rightUpperLeg")];
  const lowerLegs = [bone("leftLowerLeg"), bone("rightLowerLeg")];

  const expressions = vrm.expressionManager;
  const setExpression = (name: string, weight: number) => {
    if (expressions?.getExpression(name)) expressions.setValue(name, weight);
  };

  // She hangs from a point at head height, so she swings like she is held up there.
  const holder = new THREE.Group();
  holder.position.y = headY;
  vrm.scene.parent!.add(holder);
  holder.add(vrm.scene);
  vrm.scene.position.y = -headY;

  // Her eyes follow this point (three-vrm moves them within the model's own limits).
  const lookPoint = new THREE.Object3D();
  holder.parent!.add(lookPoint);
  if (vrm.lookAt) vrm.lookAt.target = lookPoint;

  let t = 0;

  // Blinking: every 2 to 6 seconds, sometimes twice.
  let nextBlink = 2;
  let blinkStart = -1;

  // Looking: at the cursor while it moves, otherwise glancing around.
  let lastCursor: [number, number] | null = null;
  let cursorMovedAt = -Infinity;
  let glance = new THREE.Vector2(); // pixels from her head, while idle
  let nextGlance = 0;
  const smoothLook = new THREE.Vector3(0, headY, 10);
  let headYaw = 0;
  let headPitch = 0;

  // Being carried: the window moves while she is held.
  let held = false;
  let heldWeight = 0; // eases the held pose in and out
  let lastMove = -Infinity;
  let lastPos: [number, number] | null = null;
  let lastPosAt = 0;
  let velocityX = 0; // window speed, logical pixels per second
  let swing = 0;
  let swingSpeed = 0;
  let pressedAt: number | null = null;
  let pressMoved = false;
  let ignoreMovesUntil = 0;

  // A vertical bob for hops and landings, in metres.
  let bob = 0;
  let bobSpeed = 0;
  let happyAt = -Infinity;

  const v = new THREE.Vector3();
  const headWorld = new THREE.Vector3();
  const right = new THREE.Vector3();
  const up = new THREE.Vector3();
  const toward = new THREE.Vector3();
  const swingAxis = new THREE.Vector3();

  return {
    /** The left button went down on her: a click, or the start of carrying her. */
    pressed() {
      pressedAt = t;
      pressMoved = false;
    },

    /** The window is being resized; its position changes too, but she is not being carried. */
    resizing() {
      ignoreMovesUntil = t + 0.4;
    },

    /** The window moved to this position, in logical pixels. */
    windowMoved(x: number, y: number) {
      if (lastPos && t > lastPosAt) {
        const speed = (x - lastPos[0]) / (t - lastPosAt);
        velocityX += (speed - velocityX) * 0.5;
      }
      lastPos = [x, y];
      lastPosAt = t;
      if (t < ignoreMovesUntil) return;
      held = true;
      lastMove = t;
      if (pressedAt !== null) pressMoved = true;
    },

    /** Call every frame before vrm.update. `cursor` is relative to the window, in CSS pixels. */
    update(dt: number, cursor: [number, number] | null) {
      t += dt;
      const ease = (rate: number) => 1 - Math.exp(-dt * rate);

      // ── Reactions ──
      if (pressedAt !== null && !pressMoved && t - pressedAt > CLICK_AFTER) {
        pressedAt = null;
        happyAt = t;
        bobSpeed += headY * 0.3; // a little hop
      }
      if (held && t - lastMove > LAND_AFTER) {
        held = false;
        pressedAt = null;
        bobSpeed -= headY * 0.25; // settles onto her feet
      }
      if (t - lastPosAt > 0.08) velocityX *= Math.exp(-dt * 20);
      heldWeight += ((held ? 1 : 0) - heldWeight) * ease(10);

      // Swing: a damped spring whose rest angle trails the way she is carried.
      const swingTarget = held ? THREE.MathUtils.clamp(-velocityX * 0.0004, -0.25, 0.25) : 0;
      swingSpeed += (60 * (swingTarget - swing) - 4 * swingSpeed) * dt;
      swing = THREE.MathUtils.clamp(swing + swingSpeed * dt, -0.3, 0.3);
      // Around the line of sight, so she swings across the screen from any viewing angle.
      swingAxis.subVectors(camera.position, holder.position).normalize();
      holder.quaternion.setFromAxisAngle(swingAxis, swing);

      bobSpeed += (-120 * bob - 10 * bobSpeed) * dt;
      bob += bobSpeed * dt;
      holder.position.y = headY + bob;

      // ── Breathing and a slow sway ──
      const breath = Math.sin((t * Math.PI * 2) / 4);
      const sway = Math.sin((t * Math.PI * 2) / 7);
      spine.rotation.set(s * -0.012 * breath, 0, s * 0.015 * sway);
      chest?.rotation.set(s * -0.01 * breath, 0, 0);
      shoulders[0]?.rotation.set(0, 0, s * 0.02 * breath);
      shoulders[1]?.rotation.set(0, 0, s * -0.02 * breath);

      // Arms down, lifted a little while she is carried.
      const arm = s * (1.3 - 0.35 * heldWeight);
      upperArms[0].rotation.set(0, 0, -arm);
      upperArms[1].rotation.set(0, 0, arm);
      // Legs dangle forward with bent knees while she is carried.
      for (const leg of upperLegs) leg?.rotation.set(s * -0.15 * heldWeight, 0, 0);
      for (const leg of lowerLegs) leg?.rotation.set(s * 0.3 * heldWeight, 0, 0);

      // ── Where she looks ──
      if (cursor && (!lastCursor || Math.hypot(cursor[0] - lastCursor[0], cursor[1] - lastCursor[1]) > 2)) {
        lastCursor = cursor;
        cursorMovedAt = t;
      }
      head.getWorldPosition(headWorld);
      v.copy(headWorld).project(camera);
      const headPx = [((v.x + 1) / 2) * innerWidth, ((1 - v.y) / 2) * innerHeight];
      let dx: number;
      let dy: number;
      if (cursor && t - cursorMovedAt < IDLE_AFTER) {
        dx = cursor[0] - headPx[0];
        dy = cursor[1] - headPx[1];
      } else {
        // Idle: now and then she glances somewhere, often back at you.
        if (t > nextGlance) {
          nextGlance = t + 2 + Math.random() * 3;
          glance =
            Math.random() < 0.4
              ? new THREE.Vector2()
              : new THREE.Vector2((Math.random() - 0.5) * 600, (Math.random() - 0.5) * 300);
        }
        dx = glance.x;
        dy = glance.y;
      }
      // Treat the screen as a sheet in front of her, as far away as the camera,
      // with pixels at the size they have where her head is.
      const distance = camera.position.distanceTo(headWorld);
      const metresPerPixel = (2 * distance * Math.tan(THREE.MathUtils.degToRad(camera.fov / 2))) / innerHeight;
      camera.matrixWorld.extractBasis(right, up, toward);
      v.copy(headWorld)
        .addScaledVector(right, dx * metresPerPixel)
        .addScaledVector(up, -dy * metresPerPixel)
        .addScaledVector(toward, distance);
      smoothLook.lerp(v, ease(8));
      lookPoint.position.copy(smoothLook);

      // The head turns part of the way; the eyes do the rest.
      v.subVectors(smoothLook, headWorld);
      const yaw = THREE.MathUtils.clamp(Math.atan2(v.x, v.z), -0.8, 0.8) * 0.6;
      const pitch = THREE.MathUtils.clamp(Math.atan2(v.y, Math.hypot(v.x, v.z)), -0.5, 0.5) * 0.6;
      headYaw += (yaw - headYaw) * ease(6);
      headPitch += (pitch - headPitch) * ease(6);
      const happy = happyEnvelope(t - happyAt);
      const tilt = s * (-0.01 * sway + 0.12 * happy);
      const headShare = neck ? 0.6 : 1;
      neck?.rotation.set(s * -headPitch * 0.4, headYaw * 0.4, 0);
      head.rotation.set(s * -headPitch * headShare, headYaw * headShare, tilt);

      // ── Face ──
      setExpression("happy", happy);
      setExpression("surprised", 0.5 * heldWeight * (1 - happy));
      if (t > nextBlink) {
        blinkStart = t;
        nextBlink = t + (Math.random() < 0.15 ? 0.25 : 2 + Math.random() * 4);
      }
      const b = (t - blinkStart) / 0.15; // a blink takes 0.15 s
      setExpression("blink", b >= 0 && b < 1 ? Math.sin(b * Math.PI) : 0);
    },
  };
}

/** 0 → 1 → 0 over about 1.6 seconds after a click. */
function happyEnvelope(since: number) {
  if (since < 0 || since > 1.6) return 0;
  return Math.min(since / 0.15, 1, (1.6 - since) / 0.4);
}
