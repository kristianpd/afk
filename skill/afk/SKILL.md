---
name: afk
description: Choosing game assets (models, sprites, UI, textures, sounds, animations) from a library with afk, the asset fitting kit, and handing them out to the game's engine. Use before picking or importing any asset.
---

# afk: choose by look and size, hand out to the engine

afk measures each asset (size in metres, triangles, colours, shape, loudness) and draws it, so you choose on a
picture, not a name. Then it hands out the files the game's engine loads and says what it could not carry. Style and
mood only where a describer wrote them (`is:` lines): you judge those, and pictures show them best.

## Choose

1. **Theme.** `afk theme "pirate tavern"`: the packs that hold it, best first (`has:`, `no:`, `holds:`, `goes with:`),
   and a sheet a row a pack (first line `sheet: PATH`: read it). Choose the pack whose look is the scene's. A theme
   with a kind's word (`"spooky music"`, `"space sfx"`, `"fantasy icons"`) is answered with packs of that kind.
2. **The pack whole.** `afk packs PACK` lists it a folder a line: the scene's roles, and what it holds that you had not
   thought of. One look matters more than any single piece.
3. **Find every role at once, and look.** Two or three words a role, split by commas, saying what the thing is:
   `afk find "table, bench, barrel, lantern" -p PACK -k model -n 4 --sheet`. Roles the pack lacks go to
   `--near PACK` (packs that go with it, then its style; `(other style)` marks the rest). Ground, sky and animals:
   beyond the pack at once. Sounds, animations, UI: one find without `-k`, or `-k sound,anim`.
4. **Throw out wrong sizes.** Compare width x height x depth with the real thing (a tent 2-4 m, a door 2 m high).
   `(small for a cow: x5 to fit)` is only authored small: keep it and get it with `--real-size`. `-s 1..4` filters.
5. **Choose on the picture**, from 4-6 a role. `afk like ID`: more in the same look.
6. **Answer** with `afk pick ROLE=ID ... --for ENGINE --save NAME`: each path that engine reads and one sheet of the
   set (on stderr). Swap the `odd one out:`, fill `nothing picked for:` (or `ROLE=none` after a search), and look at
   `not on a recent sheet:`. Copy its paths; never type one.

Forgotten roles: walk, idle, hit and death animations; fire effects; swing, impact and footstep sounds; music (a
sound under 15 s is a sting); ambience loops; sky; ground; HUD bars and buttons. UI: one interface pack, `--on dark`
or `--on light`. States: `afk sheet ID --variants`, a pair from one family. Animations: one pack, one body.

## Hand out

`afk get ID... DEST --for ENGINE` (or `--set NAME`) writes what the engine loads under DEST and nowhere else, with a
line in `DEST/CREDITS.md`. It never overwrites without `--force`, and refuses a DEST in the library.

- **DEST** is a folder inside the game: for Godot inside the project, as its paths start at `res://` (it says so when
  DEST is not). Keep one folder a use (`assets/props`, `assets/ui`, `assets/sfx`): `--again` keeps them.
- **Engines.** `--for godot` is the main one. `--for unity` is experimental: models as GLB, materials, sprites and
  sounds are checked in Unity; FBX, skeletons and clips not yet. `--for gltf` for anything else, never yet opened.
- **Fit options.** `--real-size` (Godot): a model several times off its real size (its name says what it is, or `x100?`)
  is scaled in its import settings, or on the root of the scene a prefab makes.
  `--collider` (Godot): a model with no collision shapes gets `NAME_body.tscn`, it and a still body of fitted
  shapes: place that file (`--fit tight`, `--still` for ground and walls; shapes do not follow bones).
  `--side 128`: sprites cut to what is drawn, with `sprites.json` (borders, tint). `--side 1024`: a texture no larger.
  `--mono --rate 22050 --trim --level -18`: a WAV reshaped. `--related`: its other states and parts.
- **Read the report.** Each model's line gives its metres; the last lines say what was `carried over`,
  `approximated` and `left behind` (a shader, a script, an effect). Say what was lost. An option
  that could not be honoured is said to be left out. `not got NAME: why` with exit 2: the rest was written; fix and
  run again, it is safe.
- **The manifest.** Every get adds a line to `.afk/assets.tsv` at the game's root (the folder with `project.godot` or a
  Unity project, else one with `.afk`, else the git root): id, engine, folder, files, options. Commit it: it is the
  game's memory of what it took.
- **Again, for another engine.** `afk get --again [GAME] --for unity --into unity/Assets` hands out the whole manifest
  again, each asset in the folder it had, with the options that engine takes; it says what it passes over (an id the
  library lost, a place outside the game). Logic does not travel: scripts and the game's own scenes are rebuilt by
  the game.

## Habits

- After `afk login` (`afk where` says the server) every command works the same: sheets are paths here, `get` writes
  under DEST with every option. `reject`, `want` and `log` stay with the game.
- `afk show ID` says everything; `-t`, `-c`, `--with broken|open|lit` filter. Do not pipe afk through head or grep:
  the lines are short and the first is the sheet.
- `is (like NAME):` words are lent by a look-alike: check the sheet. `(folder: kitchen)`, `(pack: pirate)`: the word was
  only there. Style tags (flat-coloured, detailed, vivid, muted, dark, light) are looks, not genres.
