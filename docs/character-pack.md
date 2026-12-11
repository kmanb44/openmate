# Character pack format

A character pack is one `.zip` file that holds one character: her model and, if you like, a name, animation clips and voicelines. Drop it onto OpenMate, or use the tray / menu-bar icon → **Character** → **Import a .vrm or pack…**.

This page is the whole format. A single `.vrm` file also imports, without the extras. To make a model first, see [Make your own character with VRoid Studio](vroid.md).

## Layout

```
hana.zip
├── hana.vrm                      the model (required)
├── character.toml                her name
├── animations/
│   └── wave.vrma                 clips she plays when idle
├── voicelines/
│   ├── voicelines.toml           when each clip plays
│   ├── hello.ogg
│   └── purr.wav
└── LICENSE.txt                   anything else that belongs to her
```

- Only the model is required.
- The files can be at the top of the zip or inside one folder, so zipping a character's folder works.
- Everything is copied into her own folder when she is imported, and the model is renamed `model.vrm` there. Tray → **Character** → **Open characters folder** shows it. Clips and voicelines can also be added there later: clips load the next time she is switched to or the app restarts, and a new `voicelines.toml` is read the next time she would speak.
- Mac zip leftovers (`__MACOSX/`, `.DS_Store`) are skipped.

## Limits

| What | Limit | Past the limit |
|---|---|---|
| Files in the pack | 2000 | the pack is refused |
| Unpacked size of the pack | 500 MB | the pack is refused |
| Model | 300 MB | the pack is refused (over 100 MB, a warning that it may load slowly) |
| `.vrma` clip | 50 MB | that clip is skipped |
| Voiceline clip | 50 MB, 2 minutes | a larger file stays silent; a longer clip is cut off |

Files that could end up outside her folder (paths like `../x`) get the whole pack refused.

## The model

Exactly one `.vrm` file (VRM 1.0 or 0.x), with any name, anywhere in the pack. No `.vrm` or more than one and the pack is refused.

| The model has | Otherwise |
|---|---|
| The bones `hips`, `spine`, `head`, `leftUpperArm`, `rightUpperArm` | the pack is refused |
| A `blink` expression | a warning; she does not blink |
| A mouth-open expression (`aa` in VRM 1.0, `A` in 0.x) | a warning; her mouth does not move with voicelines |

The name and usage terms in the model's own data are shown before anyone imports her, so set them the way you want when you export. Plain `.glb` and `.gltf` files are not supported.

## `character.toml`

```toml
name = "Hana"
```

`name` is what the Character menu shows. If the file is missing, has no `name` or cannot be read, the model's title is used, or else its file name, and the file is replaced with one holding just that name.

Other keys are ignored for now and kept in the file.

## `animations/*.vrma`

[VRM Animation](https://vrm.dev/en/vrma/) clips, such as those the Blender VRM Add-on exports. She plays one now and then while standing idle, and fades it out when she is picked up, walks or sits. Only the bones' rotations and the height of her hips are used, so she can crouch, but a clip never walks her off somewhere or changes her face.

A clip named `start.vrma` is her greeting: she plays it once when she appears, if she is standing, and not again while idle.

A plain file name directly inside `animations/` ending in `.vrma`. A file that starts with a dot is skipped, and so is a clip that fails to load.

## `voicelines/voicelines.toml`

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

- **`file`** (required): a plain file name inside `voicelines/`, in **Ogg Vorbis, MP3, WAV or FLAC** (Opus and AAC are not supported).
- **`trigger`** (required):

  | Trigger | When it plays |
  |---|---|
  | `start` | when she appears (the app starts, or you switch to her) |
  | `click` | you click her |
  | `pet` | you stroke her head with the cursor |
  | `pickup` | you start carrying her |
  | `drop` | you let go of her |
  | `idle` | now and then while she has nothing to do; how often follows Tray → **Behavior** (Calm, Normal, Lively) |
  | `morning` (5:00–11:59), `afternoon` (12:00–16:59), `evening` (17:00–21:59), `night` (22:00–4:59) | like `start` and `idle`, but only during that part of the day |

- **`expression`** (optional): a VRM expression name, such as `happy`, `angry`, `sad`, `relaxed` or `surprised`. A model without that expression just keeps her usual face.

Give a trigger several lines and she picks one at random, without repeating the last one. She never talks over herself: if you click, pet, pick up or drop her while a line plays, her reaction comes right after it, as long as that is within 1.5 seconds. If several things happen, only the latest counts. Silence at the start and end of a clip is skipped. Her mouth follows the clip's volume.

**When something is wrong,** the importer lists it under "Good to know" and the pack still imports:

- A line with a missing file, an unknown trigger or a file name that is not plain audio does not play. The other lines still do.
- A `voicelines.toml` that cannot be read, including one where a line has no `file` or `trigger`, leaves her silent. So does a `voicelines/` folder without one.
- A file that cannot be decoded stays silent when its turn comes; the importer does not check this.

## Sharing a pack

Only share what you have the rights to:

- **The model:** its usage terms must allow redistribution. Many models on BOOTH, VRoid Hub and elsewhere forbid it.
- **Voices:** your own recordings, or recordings whose voice actor and rights holder allow it. Clips cut from games, anime or other media usually do not qualify, and neither does a real person's voice without their permission, whether recorded or AI-generated.
- **Animations and anything else:** the same goes for every other file in the pack.
