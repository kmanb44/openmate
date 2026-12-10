# OpenMate Roadmap

**Goal:** an open-source desktop companion for macOS, Windows and Linux: a character that lives on your desktop and loads your own models.

## Done

Everything first planned is built. She lives on your desktop on all three systems, reacts to you, walks, climbs and sits on windows, and speaks prerecorded voicelines. You can import your own VRM characters and packs, set everything from the tray, and install her from the Releases page.

## Still to do

- **Her own icon.** The app and tray still use Tauri's default logo.
- **More testing,** and reports are welcome: Linux on a real desktop, several screens with different scaling, screens above 60 Hz, Windows 11, and real `.vrma` animation clips.

## Decisions

- **No AI, no chat, no network.** She is a character, not a chatbot, and works offline.
- **VRM models only.** Other formats have no standard bones or usage terms, so OpenMate would have to guess. No Live2D, no MMD, no mobile.
- **Tauri, Rust first.** Small installers; TypeScript only draws and animates her, and runs the help window.
- **No settings window.** Everything is in the tray, and rarer choices are in `settings.toml`.
- **Unsigned builds.** Signing costs money every year; the README says how to open them.
- **Wayland is best effort.** It does not let apps stay on top, place themselves or see other windows. X11 works fully.
