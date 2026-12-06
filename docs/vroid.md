# Make your own character with VRoid Studio

[VRoid Studio](https://vroid.com/en/studio) is a free app (Windows and macOS) for making anime-style 3D characters. Its exports work in OpenMate as they are.

1. **Make or open a character** in VRoid Studio. The sample characters are a quick start.
2. **Export it:** click the share icon at the top right → **Export as VRM**.
   - Choose **VRM 1.0** if offered; VRM 0.x works too.
   - Fill in the title and author. OpenMate shows the title as her name.
   - Set the **usage terms** (who may use her, commercial use, sharing). OpenMate shows these when anyone imports the file, so set them the way you want if you share her.
   - A lower polygon count and smaller textures load faster and use less memory. Something under 50 MB is comfortable.
3. **Import it into OpenMate:** drop the `.vrm` file onto her, or use the tray / menu-bar icon → **Character** → **Import a .vrm…**. Check the details, click **Import**, and she switches to your character.

## Good to know

- OpenMate needs the standard humanoid bones (hips, spine, head, upper arms). Every VRoid export has them.
- If the importer says she has no **blink** or **mouth-open** expression, she still works; she just will not blink or move her mouth with voicelines later.
- Imported characters live in their own folders. Tray → **Character** → **Open characters folder** shows them. Each folder has a `character.toml` where you can change the name shown in the menu. To remove the current character, use Tray → **Character** → **Remove**; her folder goes to the Trash / Recycle Bin.
- Models from elsewhere (BOOTH, VRoid Hub and others) work the same way, but check their usage terms: many forbid redistribution or commercial use.

## Sharing a character as a pack

A character pack is a `.zip` holding:

- exactly one `.vrm` model (any file name),
- optionally `character.toml` with the name to show, e.g. `name = "Luka"`,
- anything else that belongs to her (voicelines will go here later).

The files can be at the top of the zip or inside one folder, so zipping a character's folder works. Drop the zip onto her, or import it from the tray menu, like a `.vrm`. Only share packs whose model allows redistribution.
