// Sitting on other windows: drop her with her seat or feet near the top edge of another
// app's window and she sits on it, legs over the edge. She moves with that window, and
// falls (onto a window edge below, or the bottom of the screen) when it closes or is
// minimized. Rust lists the windows (Windows and macOS; elsewhere there are none) and
// moves her along with the window she sits on.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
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
/** Falling acceleration, in CSS pixels per second squared. */
const GRAVITY = 3000;

export function createPerch(life: Life) {
  const appWindow = getCurrentWindow();
  const look = () => invoke<Surroundings>("surroundings");
  const moveTo = (x: number, y: number) => invoke("move_to", { x: Math.round(x), y: Math.round(y) });

  // The window she sits on. Rust keeps her on it (see `follow` in lib.rs).
  let seat: { id: number } | null = null;
  let fallId = 0; // a new fall, or picking her up, ends the previous fall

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
    const dy = -Math.round(life.body().seatY * devicePixelRatio);
    await invoke("follow", { id, dx: pos.x - under.rect.left, dy, ceiling: around.ceiling });
  }

  // The window under her closed, was minimized or maximized: she falls.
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
    if (!best) return;
    seat = { id: best.id };
    life.setSitting(true); // from here on, window moves are the window under her moving
    await moveTo(pos.x, best.top - body.seatY * scale);
    await sitOn(best.id);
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
