// Her body language: breathing, blinking, looking at the cursor, glancing around when you
// are away, a little hop when clicked, leaning into it when you pet her head, swinging
// while carried, a bob when set down, now and then a stretch or a little walk.
// Everything is procedural, so it works on any VRM model without animation files.
import * as THREE from "three";
import type { VRM, VRMHumanBoneName } from "@pixiv/three-vrm";

/** How long she waits after the window stops moving before she counts as set down, in seconds. */
const LAND_AFTER = 0.3;
/** A press that has not moved the window by then is a click, in seconds. */
const CLICK_AFTER = 0.35;
/** With no cursor movement for this long, she starts glancing around, in seconds. */
const IDLE_AFTER = 6;
/** Time between things she does on her own (a stretch, a walk), in seconds, by activity level. */
export type Activity = "calm" | "normal" | "lively";
const ACT_EVERY: Record<Activity, [number, number]> = { calm: [30, 80], normal: [15, 40], lively: [6, 18] };
/** Time between idle voicelines, in seconds: rarer than her movements, since sound interrupts you. */
const TALK_EVERY: Record<Activity, [number, number]> = { calm: [300, 900], normal: [120, 420], lively: [45, 150] };
/** Walking speed, in head heights per second, and the length of a step, in head heights. */
const WALK_SPEED = 0.34;
const STEP_LENGTH = 0.24;
/** How far before the end of a walk she starts slowing down, in head heights. */
const SLOW_DOWN = 0.12;
/** The part of each step cycle a foot spends on the ground. */
const ON_GROUND = 0.6;
/**
 * One step cycle (0 to 1, starting as the heel touches down), as [time, value] pairs.
 * FOOT_PITCH: toes up at touchdown, flat, then the heel peels off and the toes point down.
 * FOOT_LIFT: the ankle's height, in head heights.
 */
const FOOT_PITCH: Curve = [[0, -0.22], [0.1, 0], [0.36, 0.02], [0.6, 0.6], [0.72, 0.45], [0.88, -0.15]];
const FOOT_LIFT: Curve = [[0, 0.004], [0.1, 0], [0.36, 0], [0.6, 0.04], [0.74, 0.06], [0.9, 0.018]];

type Motion = "stretch" | "tilt" | "lean";
const MOTION_LENGTH: Record<Motion, number> = { stretch: 4.8, tilt: 2.5, lean: 3 };
/**
 * A stretch, as [seconds, value] pairs: she sinks a little, brings her arms up in front of her,
 * reaches up onto her toes, then lets them fall out to the sides.
 */
const STRETCH_SINK: Curve = [[0, 0], [0.35, 1], [0.9, 0], [3.6, 0], [4.1, 0.6], [4.8, 0]];
const STRETCH_ARMS: Curve = [[0, 0], [0.25, 0], [1.5, 0.97], [2.1, 1], [2.9, 1], [4.2, 0.03], [4.8, 0]];
const STRETCH_REACH: Curve = [[0, 0], [1.1, 0], [2, 1], [2.7, 0.9], [3.4, 0], [4.8, 0]];

export interface LifeOptions {
  /** Move her window sideways by whole physical pixels; resolves false at a screen edge. */
  walkBy(dx: number): Promise<boolean>;
  /** She was carried (or fell) and has come to rest. */
  onLanded(): void;
  /** Something happened that she might have a voiceline for. */
  say(trigger: "click" | "pet" | "pickup" | "drop" | "idle"): void;
}

export type Life = ReturnType<typeof bringToLife>;

export function bringToLife(
  vrm: VRM,
  camera: THREE.PerspectiveCamera,
  frontCamera: THREE.PerspectiveCamera,
  headY: number,
  options: LifeOptions,
) {
  // rotateVRM0 turns VRM 0.x models around, which flips their bones' x and z axes.
  const s = vrm.meta.metaVersion === "0" ? -1 : 1;
  const v = new THREE.Vector3();
  const bone = (name: VRMHumanBoneName) => vrm.humanoid.getNormalizedBoneNode(name);
  const spine = bone("spine")!;
  const chest = bone("chest");
  const neck = bone("neck");
  const head = bone("head")!;
  const shoulders = [bone("leftShoulder"), bone("rightShoulder")];
  const upperArms = [bone("leftUpperArm")!, bone("rightUpperArm")!];
  const lowerArms = [bone("leftLowerArm"), bone("rightLowerArm")];
  const hands = [bone("leftHand"), bone("rightHand")];
  // Finger joints, [left, right], from the knuckle out; thumbs bend differently and are left alone.
  const fingers = (["Index", "Middle", "Ring", "Little"] as const).flatMap((f) =>
    (["Proximal", "Intermediate", "Distal"] as const).map((j, k) => ({
      joint: k,
      finger: f,
      bones: [bone(`left${f}${j}` as VRMHumanBoneName), bone(`right${f}${j}` as VRMHumanBoneName)],
    })),
  );
  const upperLegs = [bone("leftUpperLeg"), bone("rightUpperLeg")];
  const lowerLegs = [bone("leftLowerLeg"), bone("rightLowerLeg")];
  const feet = [bone("leftFoot"), bone("rightFoot")];
  const toes = [bone("leftToes"), bone("rightToes")];
  const hips = bone("hips")!;
  const hipsAtRest = hips.position.clone();
  const ankleHeight = () => Math.min(...feet.map((foot) => foot?.getWorldPosition(v).y ?? Infinity));
  // How long her legs and feet are, in metres, measured once in the rest pose.
  const apart = (a: THREE.Object3D | null, b: THREE.Object3D | null, otherwise: number) =>
    a && b ? a.getWorldPosition(new THREE.Vector3()).distanceTo(b.getWorldPosition(new THREE.Vector3())) : otherwise;
  const thigh = apart(upperLegs[0], lowerLegs[0], 0.28 * headY);
  const shin = apart(lowerLegs[0], feet[0], 0.28 * headY);
  const footLength = apart(feet[0], toes[0], 0.08 * headY);
  const ankleAtRest = ankleHeight();

  const expressions = vrm.expressionManager;
  const hasExpression = (name: string) => !!expressions?.getExpression(name);
  const setExpression = (name: string, weight: number) => {
    if (hasExpression(name)) expressions!.setValue(name, weight);
  };
  // Eyes closed in contentment while petted; models without "relaxed" smile instead.
  const petFace = hasExpression("relaxed") ? "relaxed" : "happy";
  // Models often let these faces shut the mouth, which would stop her lips moving as she speaks.
  for (const face of ["happy", "angry", "sad", "relaxed", "surprised"]) {
    const expression = expressions?.getExpression(face);
    if (expression) expression.overrideMouth = "none";
  }

  // She hangs from a point at head height, so she swings like she is held up there.
  const holder = new THREE.Group();
  holder.position.y = headY;
  vrm.scene.parent!.add(holder);
  holder.add(vrm.scene);
  vrm.scene.position.y = -headY;
  const baseYaw = vrm.scene.rotation.y; // VRM 0.x models are already turned around

  // Where she sits: just under her hip joints, measured once in the rest pose.
  const seatY = upperLegs[0] ? upperLegs[0].getWorldPosition(new THREE.Vector3()).y - 0.04 * headY : headY * 0.45;

  // Her eyes follow this point (three-vrm moves them within the model's own limits).
  const lookPoint = new THREE.Object3D();
  holder.parent!.add(lookPoint);
  if (vrm.lookAt) vrm.lookAt.target = lookPoint;

  let t = 0;
  const ease = (dt: number, rate: number) => 1 - Math.exp(-dt * rate);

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

  // Petting: the cursor strokes back and forth over her head.
  let strokeDir = 0;
  let strokeX = 0;
  const strokes: number[] = []; // times the stroke changed direction
  let petWeight = 0;

  // Being carried: the window moves while she is held.
  let held = false;
  let heldWeight = 0; // eases the held pose in and out
  let lastMove = -Infinity;
  let lastPos: [number, number] | null = null;
  let lastPosAt = 0;
  let velocityX = 0; // window speed, logical pixels per second
  let swing = 0;
  let swingSpeed = 0;
  let armLag = 0; // the arms follow the swing a little late
  let armLagSpeed = 0;
  let pressedAt: number | null = null;
  let pressMoved = false;
  let ignoreMovesUntil = 0;
  let buttonHeld = false; // Rust has seen the mouse button down since she was pressed
  let released = false; // and has now seen it come back up, while she was carried

  // A vertical bob for hops and landings, in metres.
  let bob = 0;
  let bobSpeed = 0;
  let happyAt = -Infinity;

  // Speaking: her mouth follows how loud the voiceline is, and her face holds its expression.
  // Timed by the real clock: the sound keeps going even if frames are dropped.
  let speech: { envelope: number[]; hop: number; start: number } | null = null;
  let mouth = 0;
  let voiceFace: string | null = null;
  let voiceFaceWeight = 0;
  let wasPetting = false;
  let carried = false; // picked up by hand, as opposed to the window moving some other way
  let nextTalk = TALK_EVERY.normal[0];

  // Things she does on her own.
  let walkAllowed = true;
  let activity: Activity = "normal";
  let nextAct = ACT_EVERY.normal[0];
  let motion: { kind: Motion; start: number } | null = null;
  // left: CSS pixels still to go; done: told whether she got there (false: an edge, or interrupted).
  let walk: { dir: 1 | -1; left: number; done?: (arrived: boolean) => void } | null = null;
  const endWalk = (arrived: boolean) => {
    const ended = walk;
    walk = null;
    ended?.done?.(arrived);
  };
  // Jumping onto or off a window: a crouch, then tucked legs in the air (the window moves).
  let jumping = false;
  let jumpWeight = 0;

  // Animation clips (.vrma) from her character pack, played now and then while she stands idle.
  // Only bone rotations and how high her hips are get used (so a crouch keeps her feet on the
  // ground): a clip never moves her away or changes her face.
  const mixer = new THREE.AnimationMixer(vrm.scene);
  let clips: THREE.AnimationClip[] = [];
  let greeting: THREE.AnimationClip | null = null; // `start.vrma`, played once when she appears
  let playing: { start: number; end: number; nodes: THREE.Object3D[] } | null = null;
  const before: THREE.Quaternion[] = [];
  const blended = new THREE.Quaternion();
  const playClip = (clip: THREE.AnimationClip) => {
    mixer.stopAllAction();
    const action = mixer.clipAction(clip);
    action.reset().setLoop(THREE.LoopOnce, 1).play();
    action.clampWhenFinished = true;
    const names = new Set(clip.tracks.map((track) => THREE.PropertyBinding.parseTrackName(track.name).nodeName));
    const nodes = [...names].flatMap((name) => vrm.scene.getObjectByName(name) ?? []);
    playing = { start: t, end: t + clip.duration, nodes };
  };
  let walkWeight = 0;
  let walkPhase = 0; // in step cycles: two steps each
  let turnWeight = 0; // small steps on the spot while she turns
  let stepRemainder = 0;
  let stepInFlight = false;
  let bodyYaw = 0;
  let bodyYawSpeed = 0;

  // Sitting on the top edge of another window, legs over the edge.
  let sitting = false;
  let sitWeight = 0;

  const headWorld = new THREE.Vector3();
  const right = new THREE.Vector3();
  const up = new THREE.Vector3();
  const toward = new THREE.Vector3();
  const swingAxis = new THREE.Vector3();
  const twist = new THREE.Quaternion();
  const alongArm = new THREE.Vector3(1, 0, 0);

  /** Screen pixel of a world point. */
  const toPixel = (p: THREE.Vector3, from = camera): [number, number] => {
    v.copy(p).project(from);
    return [((v.x + 1) / 2) * innerWidth, ((1 - v.y) / 2) * innerHeight];
  };

  return {
    /** The left button went down on her: a click, or the start of carrying her. */
    pressed() {
      pressedAt = t;
      pressMoved = false;
      buttonHeld = false;
      endWalk(false);
      motion = null;
      jumping = false;
      if (playing) playing.end = Math.min(playing.end, t + 0.3);
    },

    /** Whether the mouse button matters right now. */
    watchingButton() {
      return pressedAt !== null || buttonHeld;
    },

    /**
     * Whether the mouse button is down; null if this system cannot tell (Wayland). There, or if
     * the button was never seen down, she counts as set down once the window stops moving.
     */
    button(down: boolean | null) {
      if (down) {
        buttonHeld = true;
      } else if (buttonHeld) {
        buttonHeld = false;
        released = held;
      }
    },

    isSitting() {
      return sitting;
    },

    /** The app is about to move or resize her window: she is not being carried. */
    movingWindow() {
      ignoreMovesUntil = t + 0.4;
    },

    /** Sit down (legs over a window edge) or stand up. */
    setSitting(on: boolean) {
      sitting = on;
      if (on) endWalk(false);
    },

    /** Crouch and jump (the app moves the window), or come down: a bob on landing. */
    setJumping(on: boolean) {
      if (jumping && !on) bobSpeed -= headY * 0.3;
      jumping = on;
      if (on) {
        endWalk(false);
        motion = null;
      }
    },

    /** Walk sideways by this many CSS pixels; resolves whether she got there. */
    walkTo(pixels: number): Promise<boolean> {
      endWalk(false);
      if (Math.abs(pixels) < 2) return Promise.resolve(true);
      motion = null;
      return new Promise((done) => {
        walk = { dir: pixels < 0 ? -1 : 1, left: Math.abs(pixels), done };
      });
    },

    /** Not busy with anything: no walk, motion, clip, jump, carrying, petting or click reaction. */
    isIdle() {
      return (
        !held &&
        !buttonHeld &&
        !walk &&
        !motion &&
        !playing &&
        !jumping &&
        pressedAt === null &&
        petWeight < 0.1 &&
        t - happyAt > 2
      );
    },

    /** Her character's animation clips; she plays them now and then instead of a stretch or tilt. */
    setClips(loaded: THREE.AnimationClip[]) {
      const used = (track: THREE.KeyframeTrack) =>
        track.name.endsWith(".quaternion") || track.name === `${hips.name}.position`;
      for (const clip of loaded) clip.tracks = clip.tracks.filter(used);
      const usable = loaded.filter((clip) => clip.tracks.length > 0 && clip.duration > 0);
      greeting = usable.find((clip) => clip.name.toLowerCase() === "start.vrma") ?? null;
      clips = usable.filter((clip) => clip !== greeting);
    },

    /** Where her seat, her feet and her middle are in the window, in CSS pixels. */
    body() {
      const seat = toPixel(v.set(0, seatY, 0));
      const feet = toPixel(v.set(0, 0, 0));
      return { centerX: seat[0], seatY: seat[1], feetY: feet[1] };
    },

    /** A voiceline started (`envelope`: loudness every `hop` seconds), or stopped if it is empty. */
    speak(envelope: number[], hop: number, expression: string | null) {
      speech = envelope.length ? { envelope, hop, start: performance.now() / 1000 } : null;
      if (speech) voiceFace = expression;
    },

    /** Where her seat is in the window when seen from the front, as she is once sitting, in CSS pixels. */
    frontSeatY() {
      return toPixel(v.set(0, seatY, 0), frontCamera)[1];
    },

    /** Tray → Behavior: whether she walks on her own, and how often she does things. */
    setBehavior(allowed: boolean, level: Activity) {
      walkAllowed = allowed;
      if (!allowed) endWalk(false);
      if (level !== activity) {
        activity = level;
        nextAct = Math.min(nextAct, t + ACT_EVERY[level][1]);
        nextTalk = Math.min(nextTalk, t + TALK_EVERY[level][1]);
      }
    },

    /** The window moved to this position, in logical pixels. */
    windowMoved(x: number, y: number) {
      if (lastPos && t > lastPosAt) {
        const speed = (x - lastPos[0]) / (t - lastPosAt);
        velocityX += (speed - velocityX) * 0.65;
      }
      lastPos = [x, y];
      lastPosAt = t;
      // Moves while walking or sitting come from the app (or the window she sits on), not from you.
      if (t < ignoreMovesUntil || walk || sitting || jumping) return;
      // Only your hand counts as picking her up, not a window restored at startup.
      if (!held && (pressedAt !== null || buttonHeld)) {
        carried = true;
        options.say("pickup");
      }
      held = true;
      lastMove = t;
      if (pressedAt !== null) pressMoved = true;
    },

    /** Call every frame before vrm.update. `cursor` is relative to the window, in CSS pixels. */
    update(dt: number, cursor: [number, number] | null) {
      t += dt;

      // ── Clicks, carrying, landing ──
      if (pressedAt !== null && !pressMoved && t - pressedAt > CLICK_AFTER) {
        pressedAt = null;
        happyAt = t;
        bobSpeed += headY * 0.3; // a little hop
        options.say("click");
      }
      if (held && (released || (!buttonHeld && t - lastMove > LAND_AFTER))) {
        if (released) ignoreMovesUntil = t + 0.15; // the last moves of the drag may still arrive
        released = false;
        held = false;
        pressedAt = null;
        bobSpeed -= headY * 0.25; // settles onto her feet
        if (carried) options.say("drop");
        carried = false;
        options.onLanded();
      }
      sitWeight += ((sitting && !held ? 1 : 0) - sitWeight) * ease(dt, 6);
      jumpWeight += ((jumping ? 1 : 0) - jumpWeight) * ease(dt, 12);
      if (t - lastPosAt > 0.08) velocityX *= Math.exp(-dt * 20);
      heldWeight += ((held ? 1 : 0) - heldWeight) * ease(dt, 10);

      // Swing: a damped spring whose rest angle trails the way she is carried.
      const swingTarget = held ? THREE.MathUtils.clamp(-velocityX * 0.0004, -0.25, 0.25) : 0;
      swingSpeed += (90 * (swingTarget - swing) - 5 * swingSpeed) * dt;
      swing = THREE.MathUtils.clamp(swing + swingSpeed * dt, -0.3, 0.3);
      // Around the line of sight, so she swings across the screen from any viewing angle.
      swingAxis.subVectors(camera.position, holder.position).normalize();
      holder.quaternion.setFromAxisAngle(swingAxis, swing);

      bobSpeed += (-120 * bob - 10 * bobSpeed) * dt;
      bob += bobSpeed * dt;

      // ── Where things are on screen ──
      head.getWorldPosition(headWorld);
      const headPx = toPixel(headWorld);
      const distance = camera.position.distanceTo(headWorld);
      const metresPerPixel = (2 * distance * Math.tan(THREE.MathUtils.degToRad(camera.fov / 2))) / innerHeight;
      camera.matrixWorld.extractBasis(right, up, toward);

      // ── Petting: two or more changes of direction within a second, over the top of her head ──
      const happy = happyEnvelope(t - happyAt);
      if (cursor && !held) {
        const onHead =
          Math.hypot(cursor[0] - headPx[0], cursor[1] - (headPx[1] - (0.06 * headY) / metresPerPixel)) <
          (0.1 * headY) / metresPerPixel;
        const moved = cursor[0] - strokeX;
        if (onHead && Math.abs(moved) > 3) {
          const dir = Math.sign(moved);
          if (strokeDir !== 0 && dir !== strokeDir) strokes.push(t);
          strokeDir = dir;
          strokeX = cursor[0];
        } else if (!onHead) {
          strokeDir = 0;
          strokeX = cursor[0];
        }
      }
      while (strokes.length && t - strokes[0] > 1) strokes.shift();
      const petting = strokes.length >= 2;
      petWeight += ((petting ? 1 : 0) - petWeight) * ease(dt, petting ? 4 : 1.5);
      if (petting && !wasPetting) options.say("pet");
      wasPetting = petting;

      // ── Things she does on her own ──
      const busy = held || buttonHeld || happy > 0 || petWeight > 0.1 || pressedAt !== null || jumping;
      if (busy) nextAct = Math.max(nextAct, t + 5);
      if (!busy && !walk && !motion && !playing && t > nextTalk) {
        const [least, most] = TALK_EVERY[activity];
        nextTalk = t + least + Math.random() * (most - least);
        options.say("idle");
      }
      if (!busy && !walk && !motion && !playing && t > nextAct) {
        const [least, most] = ACT_EVERY[activity];
        nextAct = t + least + Math.random() * (most - least);
        // Walking needs the cursor too: without it (Wayland) the window cannot be moved either.
        if (walkAllowed && !sitting && lastCursor && Math.random() < 0.5) {
          walk = { dir: Math.random() < 0.5 ? -1 : 1, left: 150 + Math.random() * 350 };
        } else if (clips.length && !sitting && Math.random() < 0.6) {
          playClip(clips[Math.floor(Math.random() * clips.length)]);
        } else {
          const kinds: Motion[] = ["stretch", "tilt", "lean"];
          motion = { kind: kinds[Math.floor(Math.random() * kinds.length)], start: t };
        }
      }
      // Her greeting waits until she has landed or sat down (see `landed` in main.ts), and is
      // dropped if something else comes first.
      if (greeting && t > 1.5) {
        if (!busy && !walk && !motion && !sitting) playClip(greeting);
        greeting = null;
      }
      const motionTime = motion ? t - motion.start : 0;
      if (motion && motionTime > MOTION_LENGTH[motion.kind]) motion = null;
      const m = (kind: Motion) => (motion?.kind === kind ? envelope(motionTime, MOTION_LENGTH[kind]) : 0);
      const stretching = (curve: Curve, late = 0) => (motion?.kind === "stretch" ? at(curve, motionTime - late) : 0);
      const stretch = stretching(STRETCH_ARMS);
      const reach = stretching(STRETCH_REACH);
      const sink = stretching(STRETCH_SINK);
      const tiltMotion = m("tilt");
      const lean = m("lean");

      // Walking: turn toward the way she goes, walk, turn back to you.
      const sideYaw = walk ? Math.atan2(walk.dir * right.x, walk.dir * right.z) * 0.8 : 0;
      // A spring without overshoot: she starts and stops turning gently.
      bodyYawSpeed += (36 * wrapAngle(sideYaw - bodyYaw) - 12 * bodyYawSpeed) * dt;
      bodyYaw += bodyYawSpeed * dt;
      vrm.scene.rotation.y = baseYaw + bodyYaw;
      const facing = walk && Math.abs(wrapAngle(sideYaw - bodyYaw)) < 0.15;
      const pace = facing ? THREE.MathUtils.clamp((walk!.left * metresPerPixel) / (SLOW_DOWN * headY), 0.15, 1) : 0;
      walkWeight += (pace - walkWeight) * ease(dt, 6);
      turnWeight += (THREE.MathUtils.clamp(Math.abs(bodyYawSpeed) - 0.2, 0, 1) - turnWeight) * ease(dt, 10);
      // Her feet move back exactly as fast as she moves forward, so they do not slide.
      if (walkWeight > 0.01 || turnWeight > 0.01) walkPhase += (dt * WALK_SPEED) / (2 * STEP_LENGTH);
      if (walk && facing) {
        const pixels = ((WALK_SPEED * headY) / metresPerPixel) * dt * walkWeight;
        walk.left -= pixels;
        stepRemainder += walk.dir * pixels * devicePixelRatio;
        const step = Math.trunc(stepRemainder);
        if (walk.left <= 0) endWalk(true);
        else if (step !== 0 && !stepInFlight) {
          stepRemainder -= step;
          stepInFlight = true;
          ignoreMovesUntil = t + 0.5;
          const going = walk;
          options.walkBy(step).then(
            (free) => {
              stepInFlight = false;
              if (!free && walk === going) endWalk(false); // reached the edge of the screen
            },
            () => {
              stepInFlight = false;
              endWalk(false);
            },
          );
        }
      }
      if (!walk) stepRemainder = 0;
      // 1 as her left foot is farthest forward, -1 as her right foot is.
      const stride = Math.cos(walkPhase * Math.PI * 2) * walkWeight;
      const stepping = Math.max(walkWeight, 0.6 * turnWeight);
      // Her hips are lowest with both feet on the ground, highest as one leg passes the other.
      const hipDrop =
        headY * (walkWeight * (0.011 + 0.007 * Math.cos((walkPhase - 0.05) * Math.PI * 4)) + 0.012 * sink);
      const tiptoe = 0.25 * reach;
      holder.position.y = headY + bob - hipDrop + footLength * Math.sin(tiptoe);

      // A clip may move bones that nothing below sets: put them back first, so it blends in and out.
      if (playing && t >= playing.end) {
        playing = null;
        mixer.stopAllAction();
      }
      if (playing) {
        playing.nodes.forEach((node) => node.quaternion.identity());
        hips.position.copy(hipsAtRest);
      }

      // ── Body: breathing, sway, and whatever she is doing ──
      const breath = Math.sin((t * Math.PI * 2) / 4);
      const sway = Math.sin((t * Math.PI * 2) / 7);
      // Walking: the hips turn with the leading leg and dip over the lifted one; the chest turns back.
      const dip = 0.03 * walkWeight * Math.cos((walkPhase - 0.8) * Math.PI * 2);
      hips.rotation.set(0, -0.09 * stride, s * -dip);
      // Stretching: she leans slowly from one side to the other at the top.
      const sideways = 0.07 * reach * Math.sin((motionTime - 1.2) * 1.9);
      spine.rotation.set(
        s * (-0.012 * breath - 0.09 * reach + 0.07 * sink + 0.035 * walkWeight),
        0.08 * stride,
        s * (0.015 * sway + 0.08 * lean + dip + sideways),
      );
      chest?.rotation.set(s * (-0.01 * breath - 0.07 * reach + 0.04 * sink), 0.07 * stride, s * (0.04 * lean + sideways));
      const shrug = 0.02 * breath + 0.16 * stretch + 0.08 * reach;
      shoulders[0]?.rotation.set(0, 0, s * shrug);
      shoulders[1]?.rotation.set(0, 0, s * -shrug);

      // Arms down; lifted a little while carried, overhead in a stretch, swinging while walking.
      // They drift a little with her breathing, and lag behind when she swings.
      armLagSpeed += (60 * (swing - armLag) - 6 * armLagSpeed) * dt;
      armLag += armLagSpeed * dt;
      const trail = THREE.MathUtils.clamp((armLag - swing) * 2.5, -0.35, 0.35);
      for (const side of [0, 1]) {
        const mirror = side === 0 ? 1 : -1; // left and right turn opposite ways
        const drift = 0.04 * Math.sin((t * Math.PI * 2) / 5 + side * 2); // forward and back
        // Arms swing opposite to the leg on that side, farther forward than back, forearms a little late.
        const swingBack = (late: number) => mirror * Math.cos((walkPhase - late) * Math.PI * 2) * walkWeight;
        const swingFwd = 0.24 * swingBack(0.03) - 0.05 * walkWeight;
        // Stretching: up in front of her with bent elbows, one arm just behind the other, and down
        // again out to the sides.
        const raised = stretching(STRETCH_ARMS, side * 0.1);
        const halfway = 4 * raised * (1 - raised);
        const inFront = motionTime < 2.2 ? halfway : 0;
        const arm = 1.3 - 0.35 * heldWeight - 1.65 * raised - 0.08 * reach - 0.6 * jumpWeight - 0.02 * breath;
        // Sitting: hands forward onto her lap; walking: arms swing.
        upperArms[side].rotation.set(
          s * (swingFwd + drift * (1 - raised) - 0.35 * sitWeight - 0.7 * inFront),
          0,
          s * (-mirror * arm + trail),
        );
        // Overhead, her arms turn so that the elbows bend toward each other, above her head.
        upperArms[side].quaternion.multiply(twist.setFromAxisAngle(alongArm, s * -1.35 * raised));
        // Elbows bend forward a little at rest, more while carried, walking or sitting.
        const elbow =
          0.3 +
          0.25 * heldWeight +
          (0.12 - 0.14 * swingBack(0.1)) * walkWeight +
          0.5 * sitWeight +
          1.6 * raised -
          0.15 * reach +
          0.5 * inFront +
          0.25 * (halfway - inFront) +
          0.03 * breath;
        lowerArms[side]?.rotation.set(0, -mirror * elbow, 0);
        // Wrists hang relaxed, palms toward her legs, and trail behind as her arms swing.
        hands[side]?.rotation.set(0, -mirror * 0.1 * swingBack(0.2), s * -mirror * (0.15 + 0.1 * heldWeight));
      }
      // Fingers curl loosely, more toward the little finger; they open up in a stretch.
      for (const { joint, finger, bones } of fingers) {
        const base = { Index: 0.2, Middle: 0.28, Ring: 0.36, Little: 0.42 }[finger];
        const curl = (base + 0.1 * joint) * (1 - 0.7 * stretch) + 0.02 * breath;
        bones[0]?.rotation.set(0, 0, s * -curl);
        bones[1]?.rotation.set(0, 0, s * curl);
      }
      // Legs dangle forward with bent knees while carried, step while walking, and hang
      // over the edge, kicking gently, while she sits.
      const kick = (side: number) => sitWeight * 0.15 * Math.sin(t * 2.2 + side * 1.6);
      // Jumping tucks the knees up.
      const tuck = jumpWeight * (1 - sitWeight);
      for (const side of [0, 1]) {
        const cycle = walkPhase + side * 0.5; // her right foot is half a cycle behind
        const [hip, knee] = reachFoot(
          footForward(cycle) * STEP_LENGTH * headY * walkWeight,
          thigh + shin - hipDrop - at(FOOT_LIFT, cycle, 1) * headY * stepping,
          thigh,
          shin,
        );
        const pitch = at(FOOT_PITCH, cycle, 1) * walkWeight;
        upperLegs[side]?.rotation.set(s * (-hip - 0.15 * heldWeight - 1.45 * sitWeight - 0.6 * tuck), 0, s * dip);
        lowerLegs[side]?.rotation.set(
          s * (knee + 0.3 * heldWeight + 1.45 * sitWeight + kick(side === 0 ? 1 : -1) + 1.1 * tuck),
          0,
          0,
        );
        // The sole stays level whatever the leg does, apart from the roll of each step and tiptoes.
        feet[side]?.rotation.set(s * (hip - knee + pitch + tiptoe), 0, 0);
        toes[side]?.rotation.set(s * -(tiptoe + Math.max(0, cycle % 1 < ON_GROUND ? pitch : 0)), 0, 0);
      }

      // ── Where she looks ──
      if (cursor && (!lastCursor || Math.hypot(cursor[0] - lastCursor[0], cursor[1] - lastCursor[1]) > 2)) {
        lastCursor = cursor;
        cursorMovedAt = t;
      }
      let dx: number;
      let dy: number;
      if (walk) {
        // Where she is going.
        dx = walk.dir * 600;
        dy = 150;
      } else if (petWeight > 0.3 || stretch > 0.05) {
        dx = 0; // at you, eyes mostly closed anyway
        dy = 0;
      } else if (cursor && t - cursorMovedAt < IDLE_AFTER) {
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
      v.copy(headWorld)
        .addScaledVector(right, dx * metresPerPixel)
        .addScaledVector(up, -dy * metresPerPixel)
        .addScaledVector(toward, distance);
      smoothLook.lerp(v, ease(dt, 8));
      lookPoint.position.copy(smoothLook);

      // The head turns part of the way; the eyes do the rest.
      v.subVectors(smoothLook, headWorld);
      const yaw = THREE.MathUtils.clamp(wrapAngle(Math.atan2(v.x, v.z) - bodyYaw), -0.8, 0.8) * 0.6;
      const pitch = THREE.MathUtils.clamp(Math.atan2(v.y, Math.hypot(v.x, v.z)), -0.5, 0.5) * 0.6;
      headYaw += (yaw - headYaw) * ease(dt, 6);
      headPitch += (pitch - headPitch) * ease(dt, 6);
      // Tilts: a sway, a happy tilt after a click, leaning into a petting hand, an idle tilt.
      const tilt = s * (-0.01 * sway + 0.12 * happy + 0.15 * petWeight + 0.2 * tiltMotion - 0.06 * lean);
      const lift = 0.08 * stretch + 0.2 * reach - 0.12 * sink - 0.1 * petWeight; // head back in a stretch, down into a pet
      const headShare = neck ? 0.6 : 1;
      const steady = -0.06 * stride; // her head does not turn along with her chest as she walks
      neck?.rotation.set(s * -(headPitch + lift) * 0.4, headYaw * 0.4 + steady, 0);
      head.rotation.set(s * -(headPitch + lift) * headShare, headYaw * headShare, tilt);

      // ── Face ──
      const content = Math.max(petWeight, 0.8 * stretch);
      setExpression("happy", Math.max(happy, 0.4 * tiltMotion, petFace === "happy" ? content : 0));
      if (petFace === "relaxed") setExpression("relaxed", content * (1 - happy));
      setExpression("surprised", 0.5 * heldWeight * (1 - happy));
      if (t > nextBlink) {
        blinkStart = t;
        nextBlink = t + (Math.random() < 0.15 ? 0.25 : 2 + Math.random() * 4);
      }
      const b = (t - blinkStart) / 0.15; // a blink takes 0.15 s
      setExpression("blink", b >= 0 && b < 1 ? Math.sin(b * Math.PI) : 0);

      // ── Speaking: the mouth opens fast and closes a little slower, like a real one ──
      const moment = speech ? Math.floor((performance.now() / 1000 - speech.start) / speech.hop) : 0;
      if (speech && moment >= speech.envelope.length) speech = null;
      const loudness = speech ? (speech.envelope[moment] ?? 0) : 0;
      mouth += (0.9 * loudness - mouth) * ease(dt, 0.9 * loudness > mouth ? 30 : 14);
      setExpression("aa", mouth);
      voiceFaceWeight += ((speech ? 1 : 0) - voiceFaceWeight) * ease(dt, 6);
      if (voiceFace) setExpression(voiceFace, Math.max(expressions?.getValue(voiceFace) ?? 0, voiceFaceWeight));

      // ── An animation clip, blended over everything above (fading in and out over 0.4 s) ──
      if (playing) {
        // Anything that needs her body (carrying, walking, sitting, jumping, petting) ends it.
        if (busy || walk || sitting) playing.end = Math.min(playing.end, t + 0.3);
        const weight = Math.max(0, Math.min((t - playing.start) / 0.4, 1, (playing.end - t) / 0.4));
        const { nodes } = playing;
        nodes.forEach((node, i) => (before[i] = (before[i] ?? new THREE.Quaternion()).copy(node.quaternion)));
        mixer.update(dt);
        nodes.forEach((node, i) => node.quaternion.copy(blended.copy(before[i]).slerp(node.quaternion, weight)));
        const { x, y, z } = hipsAtRest;
        hips.position.set(x, THREE.MathUtils.lerp(y, hips.position.y, weight), z);
        // Half way into a crouch her legs are still too straight for it: keep her feet out of the floor.
        const sunk = ankleAtRest + holder.position.y - headY - ankleHeight();
        if (Number.isFinite(sunk)) hips.position.y += Math.max(0, sunk);
      }
    },
  };
}

/** 0 → 1 → 0 over about 1.6 seconds after a click. */
function happyEnvelope(since: number) {
  if (since < 0 || since > 1.6) return 0;
  return Math.min(since / 0.15, 1, (1.6 - since) / 0.4);
}

/** 0 → 1 → 0 over `length` seconds, easing in and out over the first and last 30%. */
function envelope(time: number, length: number) {
  const x = Math.min(time / (length * 0.3), 1, (length - time) / (length * 0.3));
  return x <= 0 ? 0 : x * x * (3 - 2 * x);
}

/** [time, value] pairs, in order. */
type Curve = [number, number][];

/** A smooth line through a curve's points. With a `period` it repeats; otherwise it holds its ends. */
function at(curve: Curve, time: number, period = 0) {
  const n = curve.length;
  if (period) time = ((time % period) + period) % period;
  else if (time <= curve[0][0]) return curve[0][1];
  else if (time >= curve[n - 1][0]) return curve[n - 1][1];
  const point = (i: number): [number, number] => {
    if (!period) return curve[Math.min(Math.max(i, 0), n - 1)];
    const [x, y] = curve[((i % n) + n) % n];
    return [x + Math.floor(i / n) * period, y];
  };
  let i = 0;
  while (point(i + 1)[0] <= time) i++;
  const [a, b, c, d] = [point(i - 1), point(i), point(i + 1), point(i + 2)];
  const width = c[0] - b[0];
  // Flat at peaks and ends, so it never swings past a point.
  const slope = (p: [number, number], q: [number, number], r: [number, number]) =>
    (q[1] - p[1]) * (r[1] - q[1]) <= 0 ? 0 : (r[1] - p[1]) / (r[0] - p[0]);
  const u = (time - b[0]) / width;
  const start = slope(a, b, c) * width;
  const end = slope(b, c, d) * width;
  const rise = c[1] - b[1];
  return b[1] + u * (start + u * (3 * rise - 2 * start - end + u * (start + end - 2 * rise)));
}

/** How far forward a foot is in its step cycle, in step lengths: steadily back while down, then a swing forward. */
function footForward(cycle: number) {
  const x = cycle - Math.floor(cycle);
  if (x < ON_GROUND) return ON_GROUND - 2 * x;
  // Leaves and meets the ground moving at the ground's speed.
  const air = 1 - ON_GROUND;
  const u = (x - ON_GROUND) / air;
  const speed = -2 * air;
  return -ON_GROUND + u * (speed + u * (6 * ON_GROUND - 3 * speed + u * (2 * speed - 4 * ON_GROUND)));
}

/** Hip and knee bend that put the ankle `forward` of and `down` from the hip joint. */
function reachFoot(forward: number, down: number, thigh: number, shin: number): [number, number] {
  const length = Math.min(Math.hypot(forward, down), thigh + shin);
  const angle = (near: number, other: number, far: number) =>
    Math.acos(THREE.MathUtils.clamp((near * near + other * other - far * far) / (2 * near * other), -1, 1));
  return [Math.atan2(forward, down) + angle(thigh, length, shin), Math.PI - angle(thigh, shin, length)];
}

/** An angle in −π..π. */
function wrapAngle(a: number) {
  return Math.atan2(Math.sin(a), Math.cos(a));
}
