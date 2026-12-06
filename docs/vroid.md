# Make your own character with VRoid Studio

[VRoid Studio](https://vroid.com/en/studio) is a free app (Windows and macOS) for making anime-style 3D characters. Its exports work in OpenMate as they are.

1. **Make or open a character** in VRoid Studio. The sample characters are a quick start.
2. **Export it:** click the share icon at the top right → **Export as VRM**.
   - Choose **VRM 1.0** if offered; VRM 0.x works too.
   - Fill in the title and author. OpenMate shows the title as her name.
   - Set the **usage terms** (who may use her, commercial use, sharing). OpenMate shows these when anyone imports the file, so set them the way you want if you share her.
   - A lower polygon count and smaller textures load faster and use less memory. Something under 50 MB is comfortable.
3. **Import it into OpenMate:** drop the `.vrm` file onto her, or use the tray / menu-bar icon → **Character** → **Import a .vrm or pack…**. Check the details, click **Import**, and she switches to your character.

## Good to know

- OpenMate needs the standard humanoid bones (hips, spine, head, upper arms). Every VRoid export has them.
- If the importer says she has no **blink** or **mouth-open** expression, she still works; she just will not blink or move her mouth with voicelines.
- Imported characters live in their own folders. Tray → **Character** → **Open characters folder** shows them. Each folder has a `character.toml` where you can change the name shown in the menu. To remove the current character, use Tray → **Character** → **Remove**; her folder goes to the Trash / Recycle Bin.
- Models from elsewhere (BOOTH, VRoid Hub and others) work the same way, but check their usage terms: many forbid redistribution or commercial use.

## Animations, voicelines and sharing her

A `.zip` character pack adds a name, animation clips and voicelines to a model, and can be shared as one file. See the [character pack format](character-pack.md).

Tray → **Voice** has mute, volume and quiet hours. Quiet hours start at 22:00 and end at 07:00 by default. To change them, choose **Edit quiet times…** just below, which opens `settings.toml`, and change `quiet_from` and `quiet_to` under `[voice]`. They apply when you save, and a mistake in the file is pointed out at once.
