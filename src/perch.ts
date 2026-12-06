// Sitting on other windows: drop her with her seat or feet near the top edge of another
// app's window and she sits on it, legs over the edge. She moves with that window, and
// falls (onto a window edge below, or the bottom of the screen) when it closes or is
// minimized. Rust lists the windows (Windows and macOS; elsewhere there are none).
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Life } from "./life";

interface Rect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}
interface Surroundings {
  windows: { id: number; rect: Rect }[];
  ledges: { id: number; left: number; right: number; top: number }[];
  ceiling: number;
  floor: number;
}

/** How far from an edge she can be dropped and still sit on it, in CSS pixels. */
const SNAP = 50;
/** How often she checks the window she sits on, in milliseconds. */
const FOLLOW_EVERY = 100;
/** Falling acceleration, in CSS pixels per second squared. */
const GRAVITY = 3000;

export function createPerch(life: Life) {
  const appWindow = getCurrentWindow();
  const look = () => invoke<Surroundings>("surroundings");
  const moveTo = (x: number, y: number) => invoke("move_to", { x: Math.round(x), y: Math.round(y) });

  // The window she sits on, and where she is on it.
  let seat: { id: number; offset: number; x: number; y: number } | null = null;
  let follow: number | undefined;
  let checking = false;
  let fallId = 0; // a new fall, or picking her up, ends the previous fall

  function standUp() {
    seat = null;
    clearInterval(follow);
    life.setSitting(false);
  }

  /** She came to rest: sit on a window edge if one is close to her seat or feet. */
  async function landed() {
    if (seat) return;
    const [around, pos] = await Promise.all([look(), appWindow.outerPosition()]);
    const scale = devicePixelRatio;
    const body = life.body();
    const centerX = pos.x + body.centerX * scale;
    const seatY = pos.y + body.seatY * scale;
    const feetY = pos.y + body.feetY * scale;
    const margin = 20 * scale;
    let best: Surroundings["ledges"][number] | null = null;
    for (const l of around.ledges) {
      if (centerX < l.left + margin || centerX > l.right - margin) continue;
      // Anywhere from a little above her seat to a little below her feet.
      if (l.top < seatY - SNAP * scale || l.top > feetY + SNAP * scale) continue;
      // Sitting there must not push her head off the top of the screen.
      if (l.top - body.seatY * scale < around.ceiling) continue;
      if (!best || Math.abs(l.top - seatY) < Math.abs(best.top - seatY)) best = l;
    }
    const target = best && around.windows.find((w) => w.id === best!.id);
    if (!best || !target) return;
    const y = best.top - body.seatY * scale;
    seat = { id: best.id, offset: pos.x - target.rect.left, x: pos.x, y };
    life.movingWindow();
    await moveTo(pos.x, y);
    life.setSitting(true);
    clearInterval(follow);
    follow = setInterval(check, FOLLOW_EVERY);
  }

  /** While she sits: move with the window, or fall when it is gone. */
  async function check() {
    if (!seat || checking) return;
    checking = true;
    try {
      const around = await look();
      if (!seat) return;
      const under = around.windows.find((w) => w.id === seat!.id);
      const y = under ? under.rect.top - life.body().seatY * devicePixelRatio : 0;
      if (!under || y < around.ceiling) {
        // Closed, minimized, or moved to the very top (maximized): she falls.
        const { x, y: fromY } = seat;
        const fromId = seat.id;
        standUp();
        fall(x, fromY, around, fromId);
        return;
      }
      const x = under.rect.left + seat.offset;
      if (Math.abs(x - seat.x) >= 1 || Math.abs(y - seat.y) >= 1) {
        seat.x = x;
        seat.y = y;
        life.movingWindow();
        await moveTo(x, y);
      }
    } finally {
      checking = false;
    }
  }

  /** Drop straight down onto the first window edge below her feet, or the bottom of the screen. */
  function fall(x: number, y: number, around: Surroundings, fromId: number) {
    const id = ++fallId;
    const scale = devicePixelRatio;
    const body = life.body();
    const centerX = x + body.centerX * scale;
    let speed = 0;
    let last = performance.now();
    const step = async (now: number) => {
      if (id !== fallId) return;
      const dt = Math.min((now - last) / 1000, 0.05);
      last = now;
      speed += GRAVITY * scale * dt;
      let next = y + speed * dt;
      const feet = y + body.feetY * scale;
      const nextFeet = next + body.feetY * scale;
      let done = false;
      for (const l of around.ledges) {
        if (l.id !== fromId && centerX >= l.left && centerX <= l.right && feet <= l.top && l.top < nextFeet) {
          next = l.top - body.feetY * scale;
          done = true;
        }
      }
      if (nextFeet >= around.floor) {
        next = Math.min(next, around.floor - body.feetY * scale);
        done = true;
      }
      y = next;
      // Not movingWindow(): she should look like she is falling (it reads as being carried),
      // and land, which may sit her on the edge she landed on.
      await moveTo(x, y);
      if (!done) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }

  return {
    landed,
    /** Picked up: she stops sitting or falling. */
    pressed() {
      fallId++;
      if (seat) standUp();
    },
  };
}
