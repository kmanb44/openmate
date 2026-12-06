# OpenMate Roadmap

**Goal:** an open-source, cross-platform desktop companion that runs on **macOS, Windows and Linux**: a character that lives on your desktop, loads **your own models**, and later plays **prerecorded voicelines**. No AI conversation: like Desktop Mate, it is a character, not a chatbot.

Starting point: the MIT-licensed Riko 50K snapshot. Only the avatar viewer carries over. Keep Riko's copyright notice and credit; build only on what is in this repo (not on the paid Patreon builds).

## Decisions

1. **Shell: Tauri v2.** Small installers; transparent, frameless, always-on-top windows on all three OSes.
2. **Rust first.** Window behavior, click-through, tray, file handling, character packs and audio decisions live in Rust. **TypeScript only where it is much more convenient**: the avatar page (three.js + three-vrm) and the help window. There is no settings window: every choice is in the tray, and rarer ones are in `settings.toml`.
3. **No AI.** The Python pipeline (`main.py`, the `riko/` package: speech recognition, LLM, TTS, the local web server, chat history) is not carried over. No microphone, no API keys, no network needed: the app works offline.
4. **Fresh `openmate` repo**, with Riko's viewer code copied in under its MIT notice.
5. **Unsigned builds**, likely for good. Document how to open them on each OS (see milestone 2).
6. **3D only:** VRM first, then glTF, maybe MMD. **Live2D is out of scope** for now.
7. **Linux caveat:** Wayland does not let apps force always-on-top or position themselves freely, and transparency varies by compositor. X11 works well. "Best effort on Wayland", stated in the docs.
8. **Test hardware:** an Apple Silicon Mac and a Windows PC. Intel Macs and Linux are covered by CI and testers only.

## What carries over from Riko

| Keep | Drop |
|---|---|
| `client/index.html`: VRM rendering with three.js + three-vrm, rotate / zoom, right-drag to move, glide after release, volume-driven mouth | `main.py`, `riko/` (ASR, LLM, TTS, viewer server), AI fields in `character_config.yaml`, chat history, `.env` keys |

## Milestones

Each milestone is shippable on its own.

### 0. New repo and skeleton

- Create the `openmate` repo: MIT LICENSE carrying both the OpenMate and the Riko copyright notices; credit Riko in the README.
- Tauri v2 app: Rust backend, TypeScript frontend built with Vite. three.js and three-vrm are bundled locally (no CDN import map), so the app works offline under a strict CSP.
- Port the viewer page into the frontend.
- CI builds on macOS (Apple Silicon) and Windows from day one, so neither drifts.

*Done when:* `npm run tauri dev` opens a normal window showing the character, on your Mac and on Windows.

*Status:* verified on Windows. Mac run still to do.

### 1. Overlay window (macOS first)

- Transparent, frameless, always-on-top window; renderer `alpha: true`, no `scene.background`.
- **Click-through on empty pixels.** Tauri can only make the *whole* window click-through, so: Rust tracks the global cursor, the page answers "is the character under this point?" (alpha read-back or a ray cast against the model), and Rust toggles click-through to match. This is the riskiest piece: spike it first.
- Drag the character to move the window; remember the position per monitor.
- macOS: visible on all Spaces and over full-screen apps, no Dock icon, a menu-bar icon (show / hide, choose character, quit).

*Done when:* on your Mac the character floats over the desktop, clicks on empty space reach the apps underneath, and you can drag her around.

*Status:* built. Click-through works by reading back the pixel under the cursor (alpha > 0). Verified on Windows: transparent window, click-through on empty pixels, drag to move, position restored after relaunch. Verified on an Apple Silicon Mac: transparency, click-through, drag, menu-bar icon, no Dock icon, all Spaces, position memory, over full-screen apps (needed a non-activating NSPanel via `tauri-nspanel`; a plain window cannot do it). First click on her works without focusing her first (`acceptFirstMouse`). Windows: right-drag works right after a left-drag (the OS drag swallowed the release).

**Size without clipping:** done. Scroll resizes the window instead of zooming the camera, grows from her feet, stops at the top of the screen, and the size is remembered. Verified on Windows.

Left for later: "Choose character" in the menu waits for milestone 3.

### 2. Windows, Linux and installers

- The same app on Windows and Linux; per-OS click-through quirks; X11 vs Wayland limits documented.
- Tray icon on all three, start-at-login toggle, multi-monitor and DPI scaling pass.
- Installers built in CI on every tag: universal `.dmg` (arm64 + x64), `.msi` / `.exe`, `.AppImage` / `.deb`. One release page.
- **Opening unsigned builds**, documented in the README:
  - macOS: right-click the app → Open; on recent macOS, if that is not offered, System Settings → Privacy & Security → "Open Anyway". Advanced users: `xattr -dr com.apple.quarantine /Applications/OpenMate.app`.
  - Windows: SmartScreen → "More info" → "Run anyway".
  - Revisit signing ($99/year Apple, a Windows certificate) only if the project grows.

*Done when:* one release page has installers for all three platforms and the README says how to open them.

*Status:* built. CI builds macOS, Windows and Linux on every push; pushing a `v*` tag builds a universal `.dmg`, `.msi` / setup `.exe`, and `.AppImage` / `.deb` / `.rpm` into a draft release. Start-at-login checkbox in the tray (LaunchAgent on macOS, registry on Windows, autostart entry on Linux). The README has install and first-open steps for unsigned builds and the Linux X11 / Wayland notes. On Wayland, where the cursor cannot be read, she stays clickable instead of becoming unreachable. Multi-monitor: a saved position on a disconnected monitor is ignored, and resizing respects the monitor she is on.
Verified by you: the `.dmg` on macOS and both Windows installers install and run; Start at login works on macOS (survives a restart) and registers on Windows. Verified here: the AppImage runs under WSLg on Ubuntu 26.04 in both X11 and Wayland mode, with transparency and click-through (WSL needed Mesa's `libgles2`, which desktop distros already have). Not verified: Linux on a real desktop (WSLg is a stand-in), a mixed-DPI multi-monitor setup.

### 3. Bring your own character

- **Import:** drag a `.vrm` onto the character or use a file picker; it is copied into a per-user `characters/` folder in the OS app-data directory.
- **Character packs:** one folder or zip per character: model, `character.toml` (name; later scale, default pose), and later voicelines. Switch characters from the tray menu.
- **Validation:** VRM 0.x vs 1.0, missing bones or expressions, very large files, with a friendly error.
- **Model licensing:** show the VRM meta (allowed uses, attribution) on import.
- **Formats: VRM only** (decided). Plain `.glb` / `.gltf` humanoids are dropped: they have no standard bone map or usage terms, so OpenMate would have to guess bones from names and could not show the author's terms; the importer points people to VRoid Studio or UniVRM to convert. **MMD (`.pmx`) is out of scope** (evaluated): three.js removed its MMD loader (gone in the r179 we use), only third-party loaders remain, and MMD usage terms live in readme files the importer cannot show. Revisit only if users ask.
- A short guide: VRoid Studio → OpenMate.

*Status:* done. Import by dropping a `.vrm` or `.zip` pack onto her or from tray → Character → Import. Every import is staged in a hidden folder first and only becomes a character on Import (Cancel removes it). Packs: a zip with one `.vrm`, optional `character.toml` and any other files (later voicelines), at the top or inside one folder; unsafe paths, more than one model, over 500 MB unpacked or over 2000 files are refused. Tray → Character → Remove moves the current character's folder to the Trash / Recycle Bin after asking. The importer reads only the file's header, rejects non-VRM files, plain glTF, files over 300 MB and models missing the bones the viewer moves, then shows the name and the author's usage terms (VRM 1.0 and 0.x) in plain words with Import / Cancel. Each character is a folder with `model.vrm` and `character.toml` (TOML rather than YAML). Tray → Character lists them, switches, and opens the folder. A damaged model falls back to the default character. Guide: `docs/vroid.md`. Unit tests cover the checks (`cargo test --lib`, also in CI).
Verified by you: importing a character downloaded from VRoid Hub (VRM 1.0) worked as it was. Verified here: 11 unit tests (VRM checks, packs, staging, cancel, unsafe zips; also run in CI on all three systems); an imported character loads and renders; a damaged one falls back. Not verified by hand: drag-and-drop, a zip pack and Remove in the running app, and a real VRM 0.x file (only a synthetic one in the tests).

### 4. Life and behavior

- Idle breathing, blinking, look-at-cursor (Rust supplies the global cursor position), random idle motions; `.vrma` animation clips.
- Reactions: being clicked, petted, picked up (dangling while dragged), dropped.
- Walking along the bottom of the screen, sitting on window edges. Knowing where other windows are is per-OS work: best effort, impossible on Wayland.
- Behavior settings: how active she is, which monitor, hide or pause when a full-screen app is in front.

*Status:* first slice built (`src/life.ts`), all procedural, so it works on any VRM without animation files. She breathes, sways a little and blinks every 2 to 6 seconds (sometimes twice). Her head and eyes follow the cursor anywhere on the screen (Rust now reports the cursor outside her window too); after 6 seconds without cursor movement she glances around and back at you. A click makes her smile with a little hop; carrying her makes her swing like a pendulum against the direction you move her, with legs dangling, arms lifted and a surprised face; she bobs when set down. Without a cursor (Wayland) she glances around instead of following it.
How "carried" is detected: the window moving, not the page's mouse events (the OS drag swallows the release on Windows). Rust reads the real button state while she is pressed (`primary_button_down`), so she stays in your hand until you let go, even held still. Where it cannot be read (Wayland), 0.3 s without movement counts as setting her down.
Verified here on Windows: looking left / right / up, the click smile, the swing while carried. Verified by you on macOS: the first slice works.

*Second slice:* **petting** (stroke the cursor back and forth over the top of her head: she tilts into it with eyes closed, or smiles if the model has no "relaxed" expression); **things she does on her own** every 15 to 40 seconds when nothing else is going on: a stretch, a head tilt with a smile, a lean to one side, or a **walk** of a few hundred pixels left or right at her current height. Walking turns her toward where she is going and back to you after; Rust moves the window and keeps her inside the monitor's work area (she stops at the screen edge, never under the taskbar / Dock). Tray → **Walk around** turns walking off; it is saved in `settings.toml` (which now holds all settings, not only the character). No walking on Wayland, where the window cannot be moved.
Verified here on Windows: petting, a stretch, walks in both directions with stepping legs. Not verified: macOS and Linux for this slice, VRM 0.x models.
*Third slice, window edges:* drop her with her seat or feet near the top edge of another app's window and she sits on it, legs over the edge, kicking gently. She moves with that window; when it closes, is minimized or is maximized, she falls and lands on the first window edge below her (and sits there) or on the bottom of the screen. She only sits on parts of an edge no other window covers, and never where her head would go off the top of the screen. Picking her up ends sitting; she does not walk while sitting. She sits again at startup if she was left on an edge. Rust lists the windows (`src-tauri/src/ledges.rs`): Win32 `EnumWindows` + DWM frame bounds on Windows (skipping hidden, minimized, tool and cloaked windows and the desktop), `CGWindowListCopyWindowInfo` on macOS (layer-0 app windows; no Screen Recording permission needed, since only bounds are read). Linux: added later for X11 (see the fourth slice); Wayland cannot do it. Unit tests cover which parts of an edge are visible.
Verified here on Windows with a test window: sitting, following the window as it moved, falling to the bottom of the screen when it closed. Verified by you on macOS: works.
Fixes after your test: she used to jump after a moving window (the page checked every 100 ms); now a Rust thread follows it every 8 ms (measured: no lag while a window is dragged in 16 ms steps). You found it smooth on Windows but still a bit jittery on macOS, so macOS now checks every 4 ms. Her arms were rigid (only the upper arms were posed); now elbows bend, wrists relax, fingers curl, arms drift with her breathing, lag behind when she swings, and rest forward while she sits.
Not verified: falling onto a lower window's edge, multiple monitors, the new arms on VRM 0.x models.

*Fourth slice, finishing the milestone:*
- **Tray → Behavior:** "Walk and climb around", "Fall when dropped", **Calm / Normal / Lively** (how often she does things on her own: every 30–80, 15–40 or 6–18 s, and climbs every 90–180, 40–90 or 15–40 s), and "Hide during full-screen apps" (off by default, since she is meant to stay over full-screen apps; when on, a Rust thread checks once a second whether the window in front covers a whole monitor). **Tray → Move to** puts her at the bottom of another screen. All saved in `settings.toml`; older files still load (tested).
- **Gravity:** let go of her in mid-air and she falls onto the first window edge below her or the bottom of the screen, so she naturally ends up walking along the bottom. Turn it off to have her float where you leave her.
- **Climbing:** now and then, standing idle, she picks a window edge above her hips and at most a little more than her height up, walks under it (up to 1200 px), crouches, jumps in an arc with knees tucked, and sits. From an edge she sometimes hops down (and does not sit straight back on the same window).
- **`.vrma` clips:** `animations/*.vrma` in a character's folder (or pack) play now and then while she stands idle, blended in and out over her other movement. Only bone rotations are used, so a clip never moves her around or changes her face; picking her up, walking or sitting fades it out. None are bundled (licensing).
- **Linux X11 window edges** (`src-tauri/src/x11.rs`, pure-Rust `x11rb`): `_NET_CLIENT_LIST_STACKING` where the desktop provides it (GNOME, KDE, XFCE…), otherwise the root window's children; frames included via `_NET_FRAME_EXTENTS`; minimized and non-app windows skipped. Full-screen detection uses `_NET_ACTIVE_WINDOW`. Not on Wayland.
Verified here on Windows: falling when let go in mid-air; a full climb cycle with a test window (walk over, jump, sit, hop down, climb again); a test `.vrma` wave clip playing and blending. Verified in WSL (WSLg, whose window manager has no client list, so the fallback path): the X11 code compiled on its own found two test windows front to back, re-read one by id, dropped it once closed, and reported the active window. Not verified: the tray items by hand (Activity, Move to, full-screen hiding), climbing and clips on macOS, X11 on a real Linux desktop, a real `.vrma` from an animation tool.

*After your test:* every material now draws both sides (outlines excepted), so the inside of clothing shows; checked on Sakuya Test against a build without the change, and on two other models. Turning her with right-drag is off while she sits on a window, and she eases back to face you when she sits down. She also falls when another window has covered the edge under her for 0.3 s (checked 10 times a second, so Alt-Tab's overlay should not knock her off), not merely when her window loses focus: a window whose edge can still be seen looks fine to sit on. Verified here on Windows: held still in mid-air until released; no turning while sitting; falling when covered; staying when a window opens beside her. Not verified: these on macOS and Linux (both only compiled in CI), Alt-Tab itself.

*Status:* done, apart from the hand checks above.

### 5. Voicelines

- A `voicelines/` folder in the character pack plus a manifest mapping **triggers** (app start greeting, click, pet, drag, idle, time of day) to clips, each with an optional expression.
- Playback reuses the existing volume-driven mouth.
- Volume, mute and quiet hours from the tray.
- Audio formats: check which ones every OS webview plays (Ogg support differs between WebKit and WebView2), or decode in Rust so every OS behaves the same.
- Docs note: only share voice packs you have the rights to.

*Status:* built (`src-tauri/src/voice.rs`, guide in `docs/vroid.md`).

**Decided: Rust decodes and plays the audio** (`rodio`), not the webview. Every OS plays the same formats (Ogg Vorbis, MP3, WAV, FLAC; not Opus or AAC), and a greeting can play before anyone has clicked, which webviews may block. The sound device is opened per clip, so nothing holds it while she is silent, and a changed default device is picked up on the next clip. The cost: Linux builds need ALSA (`libasound2-dev` in CI, `libasound2` / `alsa-lib` as deb / rpm dependencies).

**Manifest:** `voicelines/voicelines.toml`, a list of `[[line]]` entries with `file`, `trigger` and an optional `expression`. Triggers: `start`, `click`, `pet`, `pickup`, `drop`, `idle`, plus `morning`, `afternoon`, `evening` and `night`, which join the `start` and `idle` choices during that part of the day. The importer reports problems in the manifest under "Good to know".

**Behavior:** the page reports what happened and Rust picks a line, not the last one again unless it is the only one. She never talks over herself: triggers are ignored while a line plays and for 1 s after. Rust works out the loudness every 30 ms and sends it to the page, which opens the `aa` expression to match and holds the line's expression. The usual faces no longer shut her mouth (`overrideMouth` is off for them), so her lips still move while she smiles. Idle lines come every 300–900, 120–420 or 45–150 s (Calm, Normal, Lively). Hiding her stops the line and keeps her silent until she is shown again.

**Tray → Voice:** Mute; volume 25 / 50 / 75 / 100% (75 by default, on a curve, so 50% sounds about half as loud); Quiet hours on or off (off by default, 22:00–07:00). Other times go in `settings.toml` (`quiet_from`, `quiet_to`), opened by "Edit quiet times…" (milestone 6).

Verified here on Windows, in the dev build, with generated speech clips and the speaker level measured: greeting at startup with no click; click, pet, pickup, drop and idle each play their line, covering Ogg, MP3, FLAC and WAV; her mouth moves while she smiles; volume 100 / 75 / 25 peak at 0.81 / 0.46 / 0.05, matching the curve; mute and quiet hours stay silent (set in `settings.toml`, which is what the tray writes); a full-screen window stops a playing line and she stays silent while hidden; repeated clicks and carries during lines kept working. 27 unit tests cover the manifest, unsafe names, choosing lines, quiet hours, loudness and decoding a WAV.

Not verified: the tray's Voice menu by hand, macOS, Linux audio (CI only compiles it), sync of her mouth by eye and ear, real voice recordings, a VRM 0.x model's mouth, and importing a pack with voicelines in the running app. One early test run left her ignoring clicks until a restart, before the `pickup` / `drop` fix. Later runs did not reproduce it (3 full rounds, a soak of 10 click-and-carry rounds, 6 probed clicks), and the cause was not found, so watch for it.

### 6. Settings and first run

- **Decided: no settings window.** The tray is not as cluttered as expected, so every choice lives there.
- **Tray → Size:** 25 / 50 / 75 / 100% of the screen's height, like the volume choices. The current size is ticked when it matches one (scrolling still gives any size). She settles afterwards: a smaller window can leave her feet below the screen, so she is lifted back; near the top of the screen she grows downward so the size is always reached.
- **Tray → Performance:** Battery saver (30 fps, checks the window she sits on every 32 ms), Balanced (60 fps, 8 ms, 4 ms on macOS; the default and what she did before), Smoothest (no frame limit, 4 ms).
- **Tray → Voice → Edit quiet times…** opens `settings.toml` in Notepad or TextEdit, or shows the file where those are missing. Saved times apply at once and the menu follows. A mistake in the file is explained in a dialog, once per mistake. A file that cannot be read gives default settings until fixed; if a tray choice then saves over it, the broken text is kept in `settings.damaged.toml`, and startup leaves such a file alone.
- **Welcome window** (`help.html`): opens the first time she runs, then lives under **Tray → Help**. `welcomed` in `settings.toml` remembers it.
- A **bundled default character** so the app works the moment it opens. Today that is pixiv's *VRM1_Constraint_Twist_Sample* (VRM Public License 1.0: redistribution and modification allowed, credit not required but given in the README).
- No telemetry and, for now, no update checks.

*Status:* built. Verified here on Windows, on the dev build, by calling the tray's own handler for each item (a test hook, since removed): frames per second 30 / 60 / 60 on a 60 Hz screen at Battery saver / Balanced / Smoothest; the whole process tree used about 17 / 27 / 25% of one core, so Smoothest only differs on a faster screen; every size landed on the exact height with her feet on the floor, up and down; Edit quiet times opens the file in Notepad; a bad time and a broken file each show one dialog; the damaged copy is kept; a broken file survives a restart untouched with no welcome window; the welcome window opens once, reopens from Help, and closing it leaves her running.

Verified by you: tested by hand on the Mac, and it works.

Quitting on Windows: Quit removes the tray icon (Explorer's icon count measured 30, 31 while running, 30 after, twice). Ending the process by force (a crash, Task Manager, `tauri dev` rebuilding) leaves a dead icon until the mouse passes over it, because she gets no chance to clean up. So at startup she passes over the tray's icons with mouse messages, without moving the real mouse, which clears any dead ones (`clear_dead_tray_icons`). It waits for each message before adding her new icon: doing it without waiting lost the new icon. Other apps' icons see the same harmless hover a passing mouse would give them. Measured 3 times with a forced kill, then a relaunch, then a normal close: 30, 31 running, 31 dead, 31 running, 30. Windows 11's tray has no such toolbars, so there it does nothing and a dead icon stays until hovered; not run on Windows 11.

Not verified: clicking the items in the real tray menu on Windows, the ticks and the menu following hand edits on Windows, how Balanced and Battery saver feel when she follows a moving window, Linux (CI only compiles it), and screens above 60 Hz.

VRM 0.x: you confirmed a VRM 0.x model works on your machine. Which of the behaviors listed as unverified for VRM 0.x above you looked at was not recorded.

### 7. Community

- Character pack format spec, contributor guide, issue templates, tests for pack loading and validation.
- Branding: MIT for OpenMate, credit Riko, avoid any "Desktop Mate" trademarks or assets in names and art.
- Mobile (iOS / Android) out of scope.

*Status:* built. **Format:** `docs/character-pack.md` is now the one description of a pack (layout, limits, what is refused and what only warns), and the VRoid guide links to it. **Contributing:** `CONTRIBUTING.md`. **Issue templates:** a bug, a character or pack that does not work, and an idea. **Tests:** 7 more, 34 in all: a complete pack as the format describes it, a pack without a usable name, too many files, a pack that unpacks past 500 MB (a zip bomb, which adds about 15 s to the test run), colliding paths, and cut-off and damaged models. They found no bugs. Each limit in the format was read from the code.

**Branding:** LICENSE carries both copyright notices and the README credits Riko, pixiv's sample, three.js and three-vrm. Nothing from Desktop Mate is in the app: its name appears only in text saying what OpenMate is like and what does not belong here. **Not done: OpenMate still uses Tauri's default logo as its app and tray icon.** It needs its own before a public release.

Not verified: the issue forms as a person sees them, a pack made by someone else following the format, and a real `.vrma` or voice recording. The repository is still private.

## Order of work

```
0 skeleton ──► 1 overlay (Mac) ──► 2 Windows + Linux + installers
                    │
                    └──► 3 character import ┐
                         4 behavior         ├─ in parallel once the overlay exists
                         6 tray settings    ┘
                                5 voicelines (needs 3's pack format)
                                7 community
```

## Not verified

macOS window levels and Spaces behavior, unsigned-app Gatekeeper steps on the newest macOS, per-OS click-through behavior and Wayland limits come from general knowledge, not from running anything here. Confirm each on real hardware in milestones 1 and 2.
