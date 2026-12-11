<div align="center">

# OpenMate

**An open-source desktop companion: a 3D character that lives on your desktop.**<br>
She works on macOS, Windows and Linux, and you can bring your own VRM models.

[![Latest release](https://img.shields.io/github/v/release/kmanb44/openmate?label=release&color=ff7352)](../../releases/latest)
[![Total downloads](https://img.shields.io/github/downloads/kmanb44/openmate/total?label=downloads&color=45a88f)](../../releases)
[![Build](https://img.shields.io/github/actions/workflow/status/kmanb44/openmate/build.yml?branch=main&label=build)](../../actions/workflows/build.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-5e81ac)](LICENSE)

[**Download**](#install) · [Website](https://openmate.kman.fyi) · [Using her](#using-her) · [Your own characters](#your-own-characters) · [Run from source](#run-it-from-source) · [Roadmap](ROADMAP.md)

<img src="docs/images/sitting.png" alt="A 3D character sitting on the top edge of a Notes window, her legs hanging over it" width="720">

</div>

She floats over your desktop in a transparent window that stays on top, and clicks on the empty space around her go to the apps underneath. There is no AI, no chat and no account, and she works offline.

**Status:** ready to use, with everything first planned now built. See the [roadmap](ROADMAP.md) for what is left.

## Using her

<img src="docs/images/standing.png" alt="The default character laughing after being clicked" width="240" align="right">

| Do this | And she |
|---|---|
| **Left-drag** | moves around the desktop, swinging as you carry her |
| **Right-drag** | turns |
| **Scroll** over her | gets bigger or smaller, with her feet staying where they are |
| **Click** | smiles |
| **Stroke** over her head | enjoys being petted |
| **Drop her on a window** | sits on its top edge and moves with it |
| **Let go in mid-air** | falls to the window edge below, or the bottom of the screen |

**On her own,** she watches your cursor, breathes and blinks. Now and then she stretches, walks, or plays one of her character's animation clips. She also climbs onto a nearby window, and hops down again.

She remembers where you left her and how big she was.

Sitting on windows and climbing work on Windows, macOS, and Linux with X11. She sits until you pick her up or the window closes (then she falls).

<br clear="right">

### The tray menu

Everything else is in the tray icon (in the menu bar on macOS):

| Menu | What it does |
|---|---|
| **Show / hide** | Hides her, or brings her back |
| **Character** | Switch, import or remove characters |
| **Size** | 25 / 50 / 75 / 100% of the screen's height |
| **Behavior** | Walk and climb, fall when dropped, Calm / Normal / Lively, hide during full-screen apps |
| **Voice** | Mute, volume, quiet hours |
| **Performance** | Battery saver, Balanced, Smoothest |
| **Move to** | Puts her on another screen |
| **Start at login** | Starts her with your computer |
| **Help** | The welcome window from the first run |
| **Quit** | Closes OpenMate |

## Your own characters

Drop a `.vrm` file or a `.zip` character pack onto her, or use the tray icon → **Character** → **Import a .vrm or pack…**. OpenMate checks the model, shows its name and the usage terms its author set, and switches to it when you click **Import**. Switch between characters, or remove one, from the same **Character** menu. OpenMate shows VRM models only.

- **Make one for free:** VRoid Studio's characters work as they are. See [docs/vroid.md](docs/vroid.md).
- **Add a name, animation clips and voicelines,** and share her as one file: see the [character pack format](docs/character-pack.md).

## Install

Download the installer for your system from the [latest release](../../releases/latest):

| System | File |
|---|---|
| **macOS** (Apple Silicon and Intel) | `OpenMate_x.y.z_universal.dmg` |
| **Windows** | `OpenMate_x.y.z_x64-setup.exe` or `.msi` |
| **Linux** | `.AppImage` (any distro), `.deb` (Debian, Ubuntu), `.rpm` (Fedora) |

### Opening it the first time

OpenMate is not code-signed (signing costs money every year), so your system warns you once. The app is the same either way.

<details>
<summary><b>macOS</b></summary>

Open the `.dmg` and drag OpenMate to Applications. The first time you open it, macOS says it cannot check it for malware. Click **Done** (not Move to Trash), then open **System Settings → Privacy & Security**, scroll down, and click **Open Anyway** next to the OpenMate message. Confirm with your password. From then on it opens normally.

On older macOS versions you can instead right-click the app → **Open** → **Open**.

If you are comfortable in Terminal, this does the same: `xattr -dr com.apple.quarantine /Applications/OpenMate.app`

</details>

<details>
<summary><b>Windows</b></summary>

If SmartScreen shows "Windows protected your PC", click **More info**, then **Run anyway**.

</details>

<details>
<summary><b>Linux</b></summary>

For the AppImage, make it executable (`chmod +x OpenMate_*.AppImage`) and run it.

- Needs a desktop with a compositor for transparency (GNOME, KDE Plasma and most others have one).
- **X11** works fully.
- **Wayland** is best effort: Wayland does not let apps read the cursor position or force themselves on top, so clicks on the empty space around her are not passed through, and she may not stay above other windows. Logging in with an "X11" or "Xorg" session gives the full experience.
- The tray icon needs AppIndicator support (built into KDE and Ubuntu; on plain GNOME, install the "AppIndicator and KStatusNotifierItem Support" extension).

</details>

## Run it from source

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) (LTS), and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```
npm install
npm run tauri dev
```

"Start at login" in a `tauri dev` run registers the development build; turn it off again before switching to an installed copy.

Rust unit tests (model and pack checks, voicelines, settings): `cargo test --lib` in `src-tauri`. To help out, see [CONTRIBUTING.md](CONTRIBUTING.md).

<details>
<summary><b>Making a release</b></summary>

Set the same version in `src-tauri/tauri.conf.json` and `package.json`, commit, then push a matching tag:

```
git tag v0.1.0
git push origin v0.1.0
```

GitHub Actions builds every installer into a **draft** release. Check it, then publish it on the Releases page.

</details>

## Credits

- Built on the avatar viewer from [Riko](https://github.com/rayenfeng/riko_project) by Rayen Feng (MIT).
- Default character: *VRM1_Constraint_Twist_Sample*, © 2022 pixiv Inc., under the [VRM Public License 1.0](https://vrm.dev/licenses/1.0/) (redistribution and modification allowed).
- Rendering: [three.js](https://threejs.org) and [three-vrm](https://github.com/pixiv/three-vrm).

## License

MIT, see [LICENSE](LICENSE).
