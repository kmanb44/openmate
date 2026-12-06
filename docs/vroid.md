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
- If the importer says she has no **blink** or **mouth-open** expression, she still works; she just will not blink or move her mouth with voicelines.
- Imported characters live in their own folders. Tray → **Character** → **Open characters folder** shows them. Each folder has a `character.toml` where you can change the name shown in the menu. To remove the current character, use Tray → **Character** → **Remove**; her folder goes to the Trash / Recycle Bin.
- Models from elsewhere (BOOTH, VRoid Hub and others) work the same way, but check their usage terms: many forbid redistribution or commercial use.

## Sharing a character as a pack

A character pack is a `.zip` holding:

- exactly one `.vrm` model (any file name),
- optionally `character.toml` with the name to show, e.g. `name = "Luka"`,
- optionally an `animations/` folder of `.vrma` clips (VRM Animation): she plays one now and then while standing idle. Only the bones' rotations are used, so a clip never walks her off somewhere or changes her face. The Blender VRM Add-on, among other tools, can export `.vrma`.
- optionally a `voicelines/` folder of recorded clips and a `voicelines.toml` (see below),
- anything else that belongs to her.

You can also add clips to an imported character later: Tray → **Character** → **Open characters folder**, open her folder, make an `animations` folder and put `.vrma` files in it. Switch characters (or restart) to load them.

The files can be at the top of the zip or inside one folder, so zipping a character's folder works. Drop the zip onto her, or import it from the tray menu, like a `.vrm`. Only share packs whose model allows redistribution.

## Voicelines

Put audio files in a `voicelines/` folder next to the model, plus a `voicelines/voicelines.toml` that says when each one plays:

```toml
[[line]]
file = "hello.ogg"
trigger = "start"
expression = "happy"   # optional: the face she holds while saying it

[[line]]
file = "good-morning.mp3"
trigger = "morning"

[[line]]
file = "purr.wav"
trigger = "pet"
expression = "relaxed"
```

- **`file`:** a plain file name inside `voicelines/`, in **Ogg Vorbis, MP3, WAV or FLAC** (Opus and AAC are not supported). A clip is cut off after 2 minutes, and files over 50 MB are skipped.
- **`trigger`:**

  | Trigger | When it plays |
  |---|---|
  | `start` | when she appears (the app starts, or you switch to her) |
  | `click` | you click her |
  | `pet` | you stroke her head with the cursor |
  | `pickup` | you start carrying her |
  | `drop` | you let go of her |
  | `idle` | now and then while she has nothing to do; how often follows Tray → **Behavior** (Calm, Normal, Lively) |
  | `morning` (5:00–11:59), `afternoon` (12:00–16:59), `evening` (17:00–21:59), `night` (22:00–4:59) | like `start` and `idle`, but only during that part of the day |

- **`expression`:** a VRM expression name, such as `happy`, `angry`, `sad`, `relaxed` or `surprised`. A model without that expression just keeps her usual face.

Give a trigger several lines and she picks one at random, without repeating the last one. She never talks over herself: anything that happens while a line plays, or within a second after it, stays silent. Her mouth follows the clip's volume, on any model with a mouth-open (`aa`) expression.

The importer points out problems in `voicelines.toml`, such as missing files. To add voicelines to a character you already imported, put them in her folder (Tray → **Character** → **Open characters folder**). A new `voicelines.toml` is read the next time she would speak. A file that cannot be decoded stays silent.

Tray → **Voice** has mute, volume and quiet hours. Quiet hours start at 22:00 and end at 07:00 by default. To change them, choose **Edit quiet times…** just below, which opens `settings.toml`, and change `quiet_from` and `quiet_to` under `[voice]`. They apply when you save, and a mistake in the file is pointed out at once.

**Only share voice packs you have the rights to.** That means your own recordings, or recordings whose voice actor and rights holder allow it. Clips cut from games, anime or other media usually do not qualify, and neither does a real person's voice without their permission, whether recorded or AI-generated.
