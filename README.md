# OpenMate

An open-source desktop companion: a 3D character that lives on your desktop, on macOS, Windows and Linux, and loads your own VRM models.

**Status:** early (milestone 7). She floats over your desktop in a transparent, always-on-top window; clicks on empty space go to the apps underneath. See [ROADMAP.md](ROADMAP.md).

## Using her

- **Left-drag** her to move her around the desktop.
- **Right-drag** to turn her.
- **Scroll** over her to make her bigger or smaller. Her feet stay where they are.
- **Click** her and she smiles; carry her and she swings; stroke the cursor back and forth over her head to pet her. She watches your cursor, breathes, blinks, and now and then stretches, walks, or plays one of her character's animation clips.
- **Drop her on top of another window** (her seat or feet near its top edge) and she sits on it, moving with it, until you pick her up or the window closes (then she falls). Let go of her in mid-air and she falls to the window edge below or the bottom of the screen. Now and then she climbs onto a nearby window by herself, and hops down again. (Windows, macOS, and Linux on X11.)
- The **tray icon** (menu bar on macOS) has Show / hide, Character, **Size** (25 / 50 / 75 / 100% of the screen's height), **Behavior** (walk and climb, fall when dropped, Calm / Normal / Lively, hide during full-screen apps), **Voice** (mute, volume, quiet hours), **Performance** (Battery saver, Balanced, Smoothest), **Move to** (another screen), Start at login, **Help** (the welcome window from the first run), and Quit.

She remembers where you left her and how big she was.

## Your own characters

Drop a `.vrm` file or a `.zip` character pack onto her, or use the tray icon → **Character** → **Import a .vrm or pack…**. OpenMate checks the model, shows its name and the usage terms its author set, and switches to it when you click **Import**. Switch between characters, or remove one, from the same **Character** menu. OpenMate shows VRM models only.

VRoid Studio makes free characters that work as they are: see [docs/vroid.md](docs/vroid.md). To give a character a name, animation clips and voicelines, and share her as one file, see the [character pack format](docs/character-pack.md).

## Install

Download the installer for your system from the [Releases](../../releases) page:

| System | File |
|---|---|
| macOS (Apple Silicon and Intel) | `OpenMate_x.y.z_universal.dmg` |
| Windows | `OpenMate_x.y.z_x64-setup.exe` or `.msi` |
| Linux | `.AppImage` (any distro), `.deb` (Debian, Ubuntu), `.rpm` (Fedora) |

### Opening it the first time

OpenMate is not code-signed (signing costs money every year), so your system warns you once. The app is the same either way.

**macOS:** open the `.dmg` and drag OpenMate to Applications. The first time you open it, macOS says it cannot check it for malware. Click **Done** (not Move to Trash), then open **System Settings → Privacy & Security**, scroll down, and click **Open Anyway** next to the OpenMate message. Confirm with your password. From then on it opens normally.
On older macOS versions you can instead right-click the app → **Open** → **Open**.
If you are comfortable in Terminal, this does the same: `xattr -dr com.apple.quarantine /Applications/OpenMate.app`

**Windows:** if SmartScreen shows "Windows protected your PC", click **More info**, then **Run anyway**.

**Linux:** for the AppImage, make it executable (`chmod +x OpenMate_*.AppImage`) and run it.

### Linux notes

- Needs a desktop with a compositor for transparency (GNOME, KDE Plasma and most others have one).
- **X11** works fully.
- **Wayland** is best effort: Wayland does not let apps read the cursor position or force themselves on top, so clicks on the empty space around her are not passed through, and she may not stay above other windows. Logging in with an "X11" or "Xorg" session gives the full experience.
- The tray icon needs AppIndicator support (built into KDE and Ubuntu; on plain GNOME, install the "AppIndicator and KStatusNotifierItem Support" extension).

## Run it from source

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) (LTS), and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```
npm install
npm run tauri dev
```

"Start at login" in a `tauri dev` run registers the development build; turn it off again before switching to an installed copy.

Rust unit tests (model and pack checks, voicelines, settings): `cargo test --lib` in `src-tauri`. To help out, see [CONTRIBUTING.md](CONTRIBUTING.md).

### Making a release

Set the same version in `src-tauri/tauri.conf.json` and `package.json`, commit, then push a matching tag:

```
git tag v0.1.0
git push origin v0.1.0
```

GitHub Actions builds every installer into a **draft** release. Check it, then publish it on the Releases page.

## Credits

- Built on the avatar viewer from [Riko](https://github.com/rayenfeng/riko_project) by Rayen Feng (MIT).
- Default character: *VRM1_Constraint_Twist_Sample*, © 2022 pixiv Inc., under the [VRM Public License 1.0](https://vrm.dev/licenses/1.0/) (redistribution and modification allowed).
- Rendering: [three.js](https://threejs.org) and [three-vrm](https://github.com/pixiv/three-vrm).

## License

MIT, see [LICENSE](LICENSE).
