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
/** Walking speed, in head heights per second, and steps per second. */
const WALK_SPEED = 0.3;
const STEPS_PER_SECOND = 1.6;

type Motion = "stretch" | "tilt" | "lean";
const MOTION_LENGTH: Record<Motion, number> = { stretch: 3, tilt: 2.5, lean: 3 };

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
  // Only bone rotations are used: a clip never moves her body around or changes her face.
  const mixer = new THREE.AnimationMixer(vrm.scene);
  let clips: THREE.AnimationClip[] = [];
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
  let walkPhase = 0;
  let stepRemainder = 0;
  let stepInFlight = false;
  let bodyYaw = 0;

  // Sitting on the top edge of another window, legs over the edge.
  let sitting = false;
  let sitWeight = 0;

  const v = new THREE.Vector3();
  const headWorld = new THREE.Vector3();
  const right = new THREE.Vector3();
  const up = new THREE.Vector3();
  const toward = new THREE.Vector3();
  const swingAxis = new THREE.Vector3();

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
      for (const clip of loaded) clip.tracks = clip.tracks.filter((track) => track.name.endsWith(".quaternion"));
      clips = loaded.filter((clip) => clip.tracks.length > 0 && clip.duration > 0);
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
        velocityX += (speed - velocityX) * 0.5;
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
      swingSpeed += (60 * (swingTarget - swing) - 4 * swingSpeed) * dt;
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
      const motionTime = motion ? t - motion.start : 0;
      if (motion && motionTime > MOTION_LENGTH[motion.kind]) motion = null;
      const m = (kind: Motion) => (motion?.kind === kind ? envelope(motionTime, MOTION_LENGTH[kind]) : 0);
      const stretch = m("stretch");
      const tiltMotion = m("tilt");
      const lean = m("lean");

      // Walking: turn toward the way she goes, walk, turn back to you.
      const sideYaw = walk ? Math.atan2(walk.dir * right.x, walk.dir * right.z) * 0.8 : 0;
      bodyYaw += wrapAngle(sideYaw - bodyYaw) * ease(dt, 5);
      vrm.scene.rotation.y = baseYaw + bodyYaw;
      const facing = walk && Math.abs(wrapAngle(sideYaw - bodyYaw)) < 0.15;
      walkWeight += ((facing ? 1 : 0) - walkWeight) * ease(dt, 6);
      if (walkWeight > 0.01) walkPhase += dt * Math.PI * 2 * STEPS_PER_SECOND * 0.5;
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
      const stride = Math.sin(walkPhase) * walkWeight;
      const knee = (side: number) => Math.max(0, side * Math.cos(walkPhase)) * walkWeight;

      holder.position.y = headY + bob + 0.012 * headY * Math.abs(Math.sin(walkPhase)) * walkWeight;

      // ── Body: breathing, sway, and whatever she is doing ──
      const breath = Math.sin((t * Math.PI * 2) / 4);
      const sway = Math.sin((t * Math.PI * 2) / 7);
      spine.rotation.set(s * (-0.012 * breath - 0.1 * stretch), 0, s * (0.015 * sway + 0.08 * lean));
      chest?.rotation.set(s * -0.01 * breath, 0, s * 0.04 * lean);
      shoulders[0]?.rotation.set(0, 0, s * (0.02 * breath + 0.1 * stretch));
      shoulders[1]?.rotation.set(0, 0, s * (-0.02 * breath - 0.1 * stretch));

      // Arms down; lifted a little while carried, overhead in a stretch, swinging while walking.
      // They drift a little with her breathing, and lag behind when she swings.
      armLagSpeed += (60 * (swing - armLag) - 6 * armLagSpeed) * dt;
      armLag += armLagSpeed * dt;
      const trail = THREE.MathUtils.clamp((armLag - swing) * 2.5, -0.35, 0.35);
      const arm = 1.3 - 0.35 * heldWeight - 1.9 * stretch - 0.6 * jumpWeight - 0.02 * breath;
      for (const side of [0, 1]) {
        const mirror = side === 0 ? 1 : -1; // left and right turn opposite ways
        const drift = 0.04 * Math.sin((t * Math.PI * 2) / 5 + side * 2); // forward and back
        const swingFwd = mirror * 0.25 * stride; // opposite to the leg on that side
        // Sitting: hands forward onto her lap; walking: arms swing.
        upperArms[side].rotation.set(s * (swingFwd + drift - 0.35 * sitWeight), 0, s * (-mirror * arm + trail));
        // Elbows bend forward a little at rest, more while carried, walking or sitting.
        const elbow = 0.3 + 0.25 * heldWeight + 0.25 * walkWeight + 0.5 * sitWeight - 0.25 * stretch + 0.03 * breath;
        lowerArms[side]?.rotation.set(0, -mirror * elbow, 0);
        // Wrists hang relaxed, palms toward her legs.
        hands[side]?.rotation.set(0, 0, s * -mirror * (0.15 + 0.1 * heldWeight));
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
      upperLegs[0]?.rotation.set(s * (-0.15 * heldWeight - 0.35 * stride - 1.45 * sitWeight - 0.6 * tuck), 0, 0);
      upperLegs[1]?.rotation.set(s * (-0.15 * heldWeight + 0.35 * stride - 1.45 * sitWeight - 0.6 * tuck), 0, 0);
      lowerLegs[0]?.rotation.set(s * (0.3 * heldWeight + 0.5 * knee(1) + 1.45 * sitWeight + kick(1) + 1.1 * tuck), 0, 0);
      lowerLegs[1]?.rotation.set(s * (0.3 * heldWeight + 0.5 * knee(-1) + 1.45 * sitWeight + kick(-1) + 1.1 * tuck), 0, 0);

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
      } else if (petWeight > 0.3 || stretch > 0) {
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
      const lift = 0.25 * stretch - 0.1 * petWeight; // head back in a stretch, down into a pet
      const headShare = neck ? 0.6 : 1;
      neck?.rotation.set(s * -(headPitch + lift) * 0.4, headYaw * 0.4, 0);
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
        if (t >= playing.end) {
          playing = null;
          mixer.stopAllAction();
        } else {
          const { nodes } = playing;
          nodes.forEach((node, i) => (before[i] = (before[i] ?? new THREE.Quaternion()).copy(node.quaternion)));
          mixer.update(dt);
          nodes.forEach((node, i) => node.quaternion.copy(blended.copy(before[i]).slerp(node.quaternion, weight)));
        }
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

/** An angle in −π..π. */
function wrapAngle(a: number) {
  return Math.atan2(Math.sin(a), Math.cos(a));
}
