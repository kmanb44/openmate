# Contributing to OpenMate

Thanks for helping. Bug reports, tested fixes and character packs are all welcome. For anything big, open an issue first so nobody spends a weekend on something that does not fit.

## What OpenMate is

A 3D character that lives on your desktop. These decide what fits (the reasons are in [ROADMAP.md](ROADMAP.md)):

- **No AI and no chat.** She is a character, not a chatbot.
- **Offline.** No microphone, no accounts, no telemetry, nothing loaded from the internet.
- **VRM models only,** so bones and usage terms are never guessed. No Live2D, no mobile.
- **macOS, Windows and Linux.** A feature that cannot work somewhere has to degrade quietly there, the way Wayland does today.
- **Rust first.** Window behavior, files and audio live in Rust. TypeScript is for what the page has to do: drawing and animating her, and the help window.

## Running it

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) (LTS), and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS. On Linux, also `libasound2-dev`.

```
npm install
npm run tauri dev          # run the app
npx tsc --noEmit           # check the page's types
cargo test --lib           # Rust tests, run in src-tauri
```

The dev build and an installed copy share one data folder (settings and characters), so testing changes your real setup. Back up `settings.toml` first if you care about it. On Windows that folder is `%APPDATA%\dev.openmate.app`.

Build output grows past 10 GB. If your clone is in a synced folder such as OneDrive, point it elsewhere by setting `CARGO_TARGET_DIR`, or `build.target-dir` in a `.cargo/config.toml` you leave uncommitted.

## Where things are

| File | What it does |
|---|---|
| `src-tauri/src/lib.rs` | Commands, tray menu, window following, import flow, macOS panel setup |
| `src-tauri/src/characters.rs` | Character folders, importing `.vrm` and `.zip`, VRM checks and usage terms |
| `src-tauri/src/voice.rs` | Voicelines: manifest, choosing a line, quiet hours, playing, loudness for her mouth |
| `src-tauri/src/settings.rs` | `settings.toml`: what is saved, and explaining mistakes in it |
| `src-tauri/src/ledges.rs` | Other apps' windows per OS, the edges she can sit on, full-screen check |
| `src-tauri/src/x11.rs` | The window list on Linux X11 |
| `src/main.ts` | Drawing, loading her, camera, mouse, click-through |
| `src/life.ts` | Everything she does with her body: breathing, blinking, looking, walking, being carried, sitting |
| `src/perch.ts` | Sitting on windows, falling, climbing |
| `help.html`, `src/help.ts` | The welcome window |
| `docs/character-pack.md` | The pack format |

## Making a change

- Keep it small: one change per pull request, touching only what it needs.
- Add a test when you change something that can be tested without a window: pack checks, the manifest, settings. Change `docs/character-pack.md` in the same pull request if the pack format changes, and keep older packs and `settings.toml` files working.
- Run it, and say in the pull request what you checked by hand and on which OS. Say what you could not check too. Nobody has all three systems at hand, and "only built on Linux" is useful to know.
- CI builds and tests on macOS, Windows and Linux for every push, and has to pass. It is the only place code for the other systems gets compiled, so wait for it after touching any `#[cfg(...)]` code.
- Write user-facing text in plain words, and refuse bad input with a message that says what to do about it.

## Models, voices and other files

Only add files you have the rights to, under terms that allow them here. Do not attach models you may not redistribute to issues, and do not commit them. The one model in this repository is pixiv's sample, credited in the README. Nothing from Desktop Mate or other commercial companion apps belongs here: no names, art, models or voices.

## License

By contributing you agree that your work is released under the [MIT License](LICENSE).
