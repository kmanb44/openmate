// Where she is in the world of windows:
// - Sitting: drop her with her seat or feet near the top edge of another app's window and she
//   sits on it, legs over the edge. Rust moves her along with that window (`follow` in lib.rs).
// - Falling: when that window closes, is minimized or maximized, or another window covers the
//   edge under her, or (with "Fall when dropped") when you let go of her in mid-air, she falls
//   onto the first window edge below her or the bottom of the screen.
// - Climbing: now and then she walks under a nearby window, jumps up onto its edge and sits;
//   from an edge she sometimes hops down.
// Rust lists the windows (Windows and macOS; elsewhere there are none, so she only falls).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Activity, Life } from "./life";

interface Rect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}
type Ledge = { id: number; left: number; right: number; top: number };
interface Surroundings {
  windows: { id: number; rect: Rect }[];
  ledges: Ledge[];
  ceiling: number;
  floor: number;
}
export interface Behavior {
  walk: boolean;
  gravity: boolean;
  activity: Activity;
  performance: "saver" | "balanced" | "smoothest";
}

/** How far from an edge she can be dropped and still sit on it, in CSS pixels. */
const SNAP = 50;
/** Falling acceleration, in CSS pixels per second squared. */
const GRAVITY = 3000;
/** Time between climbs or hops, in seconds, by activity level. */
const ADVENTURE_EVERY: Record<Activity, [number, number]> = { calm: [90, 180], normal: [40, 90], lively: [15, 40] };
/** Farthest she walks to reach a window she wants to climb, in CSS pixels. */
const CLIMB_REACH = 1200;

const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));
const between = ([least, most]: [number, number]) => (least + Math.random() * (most - least)) * 1000;

export function createPerch(life: Life) {
  const appWindow = getCurrentWindow();
  const look = () => invoke<Surroundings>("surroundings");
  const moveTo = (x: number, y: number) => invoke("move_to", { x: Math.round(x), y: Math.round(y) });

  let behavior: Behavior = { walk: true, gravity: true, activity: "normal", performance: "balanced" };
  // The window she sits on. Rust keeps her on it.
  let seat: { id: number } | null = null;
  let moveId = 0; // each fall or jump; a new one, or picking her up, ends the one before
  let inAir = false;
  let adventuring = false;
  let nextAdventure = performance.now() + between(ADVENTURE_EVERY.normal);

  function standUp() {
    seat = null;
    invoke("unfollow");
    life.setSitting(false);
  }

  /** Have Rust keep her seat on the top edge of window `id`, wherever it goes. */
  async function sitOn(id: number) {
    const around = await look();
    const under = around.windows.find((w) => w.id === id);
    if (!under || seat?.id !== id) return;
    const pos = await appWindow.outerPosition();
    const dy = -Math.round(life.frontSeatY() * devicePixelRatio);
    await invoke("follow", { id, dx: pos.x - under.rect.left, dy, ceiling: around.ceiling });
  }

  // The window under her closed, was minimized, maximized or covered: she falls.
  listen("perch-lost", async () => {
    if (!seat) return;
    const fromId = seat.id;
    standUp();
    const [around, pos] = await Promise.all([look(), appWindow.outerPosition()]);
    fall(pos.x, pos.y, around, fromId);
  });

  // Resizing her moves her seat; sit back down on the same edge.
  appWindow.onResized(() => {
    if (seat) sitOn(seat.id);
  });

  /**
   * She came to rest: sit on a window edge close to her seat or feet, or fall if in mid-air.
   * `skip` is a window she just hopped down from, so she does not sit straight back on it.
   */
  async function landed(skip = -1) {
    if (seat || inAir) return;
    const [around, pos] = await Promise.all([look(), appWindow.outerPosition()]);
    const scale = devicePixelRatio;
    const body = life.body();
    const centerX = pos.x + body.centerX * scale;
    const seatY = pos.y + body.seatY * scale;
    const feetY = pos.y + body.feetY * scale;
    const margin = 20 * scale;
    let best: Ledge | null = null;
    for (const l of around.ledges) {
      if (l.id === skip || centerX < l.left + margin || centerX > l.right - margin) continue;
      // Anywhere from a little above her seat to a little below her feet.
      if (l.top < seatY - SNAP * scale || l.top > feetY + SNAP * scale) continue;
      // Sitting there must not push her head off the top of the screen.
      if (l.top - life.frontSeatY() * scale < around.ceiling) continue;
      if (!best || Math.abs(l.top - seatY) < Math.abs(best.top - seatY)) best = l;
    }
    if (best) {
      seat = { id: best.id };
      life.setSitting(true); // from here on, window moves are the window under her moving
      await moveTo(pos.x, best.top - life.frontSeatY() * scale);
      await sitOn(best.id);
    } else if (behavior.gravity && feetY < around.floor - 3 * scale) {
      fall(pos.x, pos.y, around, -1);
    }
  }

  /**
   * Fall straight down onto the first window edge below her feet (not `fromId`'s), or the
   * bottom of the screen. `speed` < 0 starts with a hop up. A plain fall looks like being
   * carried and lands by itself; a hop (`jump`) uses the jump pose and lands here.
   */
  function fall(x: number, y: number, around: Surroundings, fromId: number, speed = 0, jump = false) {
    const id = ++moveId;
    const scale = devicePixelRatio;
    const body = life.body();
    const centerX = x + body.centerX * scale;
    let last = performance.now();
    inAir = true;
    const step = async (now: number) => {
      if (id !== moveId) return;
      const dt = Math.min((now - last) / 1000, 0.05);
      last = now;
      speed += GRAVITY * scale * dt;
      let next = y + speed * dt;
      const feet = y + body.feetY * scale;
      const nextFeet = next + body.feetY * scale;
      let done = false;
      if (speed > 0) {
        for (const l of around.ledges) {
          const crossed = feet <= l.top && l.top < nextFeet;
          if (l.id !== fromId && centerX >= l.left && centerX <= l.right && crossed) {
            next = Math.min(next, l.top - body.feetY * scale);
            done = true;
          }
        }
      }
      if (nextFeet >= around.floor) {
        next = Math.min(next, around.floor - body.feetY * scale);
        done = true;
      }
      y = next;
      await moveTo(x, y);
      if (!done) return requestAnimationFrame(step);
      inAir = false;
      if (jump) {
        life.setJumping(false);
        setTimeout(() => landed(fromId), 150);
      }
    };
    requestAnimationFrame(step);
  }

  /** Crouch, then jump in an arc from `fromY` to `toY` (window top, physical pixels). */
  function leap(x: number, fromY: number, toY: number): Promise<boolean> {
    const id = ++moveId;
    const scale = devicePixelRatio;
    life.setJumping(true);
    inAir = true;
    return new Promise((done) => {
      setTimeout(() => {
        if (id !== moveId) return done(false);
        const start = performance.now();
        const length = 550;
        const arc = 80 * scale + Math.max(0, fromY - toY) * 0.2;
        const step = async (now: number) => {
          if (id !== moveId) return done(false);
          const u = Math.min((now - start) / length, 1);
          await moveTo(x, fromY + (toY - fromY) * u - arc * 4 * u * (1 - u));
          if (u < 1) return requestAnimationFrame(step);
          inAir = false;
          life.setJumping(false);
          done(true);
        };
        requestAnimationFrame(step);
      }, 250); // the crouch
    });
  }

  /** Walk under a window edge she can jump up to, jump, and sit on it. */
  async function climb() {
    const [around, pos] = await Promise.all([look(), appWindow.outerPosition()]);
    const scale = devicePixelRatio;
    const body = life.body();
    const centerX = pos.x + body.centerX * scale;
    const feetY = pos.y + body.feetY * scale;
    const legs = (body.feetY - body.seatY) * scale;
    const height = legs * 2.2; // about her own height
    const edge = 60 * scale;
    let best: { ledge: Ledge; x: number } | null = null;
    for (const l of around.ledges) {
      // Worth a jump: above her hips, and at most a little more than her own height up.
      const rise = feetY - l.top;
      if (rise < legs + 30 * scale || rise > height * 1.2 || l.right - l.left < 2 * edge) continue;
      if (l.top - body.seatY * scale < around.ceiling) continue;
      const x = Math.min(Math.max(centerX, l.left + edge), l.right - edge);
      if (Math.abs(x - centerX) > CLIMB_REACH * scale) continue;
      if (!best || Math.abs(x - centerX) < Math.abs(best.x - centerX)) best = { ledge: l, x };
    }
    if (!best) return;
    if (!(await life.walkTo((best.x - centerX) / scale))) return;
    // Still there, and still under her?
    const [now, at] = await Promise.all([look(), appWindow.outerPosition()]);
    const x = at.x + body.centerX * scale;
    const ledge = now.ledges.find((l) => l.id === best!.ledge.id && x >= l.left && x <= l.right);
    if (!ledge || !life.isIdle()) return;
    if (await leap(at.x, at.y, ledge.top - body.feetY * scale)) await landed();
  }

  /** From the window she sits on, hop down. */
  async function hopDown() {
    if (!seat) return;
    const fromId = seat.id;
    standUp();
    const [around, pos] = await Promise.all([look(), appWindow.outerPosition()]);
    const id = moveId;
    life.setJumping(true);
    await sleep(250); // the crouch
    if (id !== moveId) return; // picked up meanwhile
    fall(pos.x, pos.y, around, fromId, -500 * devicePixelRatio, true);
  }

  // Now and then, when she has nothing else to do: climb up somewhere, or hop down.
  setInterval(async () => {
    if (adventuring || inAir || !behavior.walk || performance.now() < nextAdventure) return;
    if (!life.isIdle()) return;
    nextAdventure = performance.now() + between(ADVENTURE_EVERY[behavior.activity]);
    adventuring = true;
    try {
      if (seat) await hopDown();
      else await climb();
    } finally {
      adventuring = false;
    }
  }, 1000);

  return {
    landed,
    /** Picked up: she stops sitting, falling or jumping. */
    pressed() {
      moveId++;
      inAir = false;
      if (seat) standUp();
    },
    /** Moved by the app (tray → Move to): start over where she is now. */
    placed() {
      moveId++;
      inAir = false;
      if (seat) standUp();
      setTimeout(async () => {
        // A smaller window can leave her feet below the bottom of the screen: lift her back up.
        const [around, pos] = await Promise.all([look(), appWindow.outerPosition()]);
        const below = pos.y + life.body().feetY * devicePixelRatio - around.floor;
        if (below > 0) await moveTo(pos.x, pos.y - below);
        landed();
      }, 300);
    },
    setBehavior(b: Behavior) {
      if (b.activity !== behavior.activity) {
        nextAdventure = Math.min(nextAdventure, performance.now() + between(ADVENTURE_EVERY[b.activity]));
      }
      behavior = b;
    },
  };
}
