# OpenMate

An open-source desktop companion: a 3D character that lives on your desktop, on macOS, Windows and Linux, and loads your own VRM models.

**Status:** early skeleton (milestone 0). The character shows in a normal window; the transparent overlay comes next. See [ROADMAP.md](ROADMAP.md).

## Run it from source

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) (LTS), and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```
npm install
npm run tauri dev
```

Drag to rotate, right-drag to move her, scroll to zoom.

To try your own model, replace `public/avatar.vrm` with any `.vrm` file (VRoid Studio exports work). A proper import flow is on the roadmap.

## Credits

- Built on the avatar viewer from [Riko](https://github.com/rayenfeng/riko_project) by Rayen Feng (MIT).
- Default character: *VRM1_Constraint_Twist_Sample*, © 2022 pixiv Inc., under the [VRM Public License 1.0](https://vrm.dev/licenses/1.0/) (redistribution and modification allowed).
- Rendering: [three.js](https://threejs.org) and [three-vrm](https://github.com/pixiv/three-vrm).

## License

MIT, see [LICENSE](LICENSE).
