# afk, the asset finder kit

Finds game assets in folders you already have, from the command line, fast enough for an agent to ask
ten questions at once. It reads names, real sizes, triangle counts, colliders and sound lengths straight
from the files. No server, no account, no engine, no model in the loop. Nothing in an asset file is run,
and your libraries are never written to.

```
cargo install --path .
afk add ~/Assets                     # a library; pack folders inside are found by themselves
afk add ~/dev/mygame --game          # a game: what it already uses is marked
afk add Downloads/*.unitypackage     # packages unpacked into afk's own folder, a pack each; shared files kept once
afk index                            # searchable by name at once, then measured; safe to stop and rerun

afk find "guard tower, sandbag wall, burnt truck"   # a question between commas
afk find "warehouse" -k model -s 15..40 -c        # 15 to 40 m, with a collider
afk find "tiling bumpy brick" -k texture          # what files look and sound like is measured, so it can be asked for
afk find "truck" --with broken       # only those that also come burnt, wrecked, destroyed...
afk find -k vfx                      # what there is of a kind
afk like 32859b9c                    # what looks, sounds or is shaped most like it
afk list castle-pack walls           # browse a pack, variants folded together; --from 151 goes on
afk show 32859b9c
afk get 32859b9c art/towers          # the file, what it needs, and a credit line
afk get 32859b9c art --related       # with its wreck, its open lid, its wheels
afk get 32859b9c art --for godot     # made ready for an engine, saying what was lost (unity, unreal, gltf); experimental
                                     # a Unity prefab becomes a Godot scene with only the files it uses
afk get 4f0b81aa sfx --mono --rate 22050 --trim --level -18
afk migrate ~/OldUnityGame ~/new --to godot       # a whole project or .unitypackage; experimental
afk learn packs/castle/castle.unitypackage        # what its models wear, for a library that has only the models

afk sheet "panel frame" "warning icon" -o s.png      # numbered pictures, and what each sprite can be used as
afk find "army tent, camp fire" --sheet          # the results and a sheet of them, a question to a row
afk sheet 32859b9c 4f0b81aa --to-scale           # models at one scale on one ground line, a 1.8 m person beside them
afk describe help                                 # any model writes what things are (todo, look, add); find searches it, is: says it
afk show 32859b9c 4f0b81aa --paths                # number, id and the file to import, one line each
afk pick 2725cac9 a6e71ee6 --look hud --note panels   # this game's board for a look; afk board hud -o hud.png
afk pick a6e71ee6 --look hud --border 12,8,12,8        # left,top,right,bottom in the original's pixels, where the guess is wrong
afk pick --look hud - < picks.tsv                      # many at once: name, key, side, note, with tabs between
afk get --look hud art --side 128                      # a whole look, cut, made small, with sprites.json for the borders
afk collider 32859b9c --godot tower.tscn              # a few simple shapes; --still for what never moves
```

One line a result: id, name, pack, width x height x depth, triangles, colliders, `twin` (an intact and a
broken version exist), variants, builds (`[tscn only]`: an engine's scene and no mesh file), what it also comes as, and
the games that already use it. The line above says how many match every word (`12 match`). Where none do, it shows the
closest, says what each lacks (`no drop`) or has instead (`cave for cavern`), and exits with 1. `-p` takes a pack's full
name or words of it. `afk help` is short; `afk help all` has the rest.

## What it knows

| | |
|---|---|
| Models: size, triangles, colliders, LODs, named parts, what they stand beside in demo scenes | `.fbx` (binary), `.glb` `.gltf`, `.tscn` with its mesh resources, `.obj`, Unity's `.prefab` and `.unity` as Unity builds them (text files) |
| Models: boxy, thin, rounded, symmetric, modular, person-sized, colours, glass, glowing, rigged, humanoid | the same files, from their triangles and painted colours |
| Materials: rough, satin, shiny, bumpy, deep, metallic, see-through, glowing, tiling, colours | `.mat` `.tres`, from their numbers and their maps' pixels |
| Textures: role (colour, normal, roughness, mask), tiling, palette, busy or plain, colours, how bumpy or shiny a map is | `.png` `.tga` |
| Sprites: stretch borders, tintable or not, the drawn box | `.png`, by `sheet` and `show` |
| Sounds: loudness, length, pitch, deep to bright, noisy or tonal, punchy, swelling, steady, hits, loops, mono or stereo, keywords in the file | `.wav` (length alone: `.ogg` `.flac`) |
| Animations: length, looping, how far and which way they go, standing, crouched, lying, airborne, calm or energetic | clips in `.fbx` and glTF |
| Collision shapes, volume, centre of mass | by `collider` |
| Name only | `.uasset` `.blend` `.mp3` `.psd` fonts and the rest |

**What a model wears** is read from the model, else from a material list its pack ships, else from what `afk learn` read in
the pack's Unity package: many models name a working file that was never shipped. `colours unknown` means none of them
told, and nothing is guessed. `learn` unpacks nothing, keeps a list in `worn/`, and the next `afk index` measures that pack again.

Nothing is asked of a model: these are measurements with thresholds, kept as words (`tags`) and as a 32-byte
print that `like` compares. `show` gives the numbers behind them.

**Related assets.** One thing in its states (whole, damaged, burnt, open, empty, snowy; a button hovered and pressed; a
sound's start, loop and end) and a thing with its parts are linked within a pack. `show` lists each link, and how it was
found when that was not by name alone: by name and size, by shape (a wreck on the same ground with the same skin), or by
what a file holds. What is found other than by name is a good guess, not a fact.

**One copy.** Libraries stay as they are. `get` copies a file, `get --for` and `migrate` build another engine's version when
it is asked for, and say what came over exactly, what is close, and what was left behind. A file that is already that
engine's own is copied byte for byte with what it refers to. Scenes are carried from Unity to Godot only.

Builds of one model in one pack (`.fbx` + `.prefab` + `.tscn`) are one asset. `_01 _02 _03` are variants
of one design and take one line. The same file shipped in several packs is listed once.
Files are often saved a hundred times too small. Such a model is marked `x100?` (or `x0.01?`) by what its name
measures in other packs, and `-s` uses the corrected size; `scale?` means its pack has some and this one is unclear.

## Files

`$AFK_HOME`, else `~/.afk`:

- `index.tsv`: one asset a line with every fact. `afk where` prints its path. Made for grep.
- `index.bin`: the word index a search maps into memory. `packs.tsv`, `facts.tsv`: working files.
- `sources.tsv`, `labels.tsv` (`afk label`), `synonyms.txt` (yours: one group of words a line).

In a game, `.afk/log.tsv` holds what it rejected, wanted and picked. Commit it. A folder with a `.afkignore` file is skipped.

## Why not a database

Two million assets: a search takes 13 to 20 ms from start to exit (87 ms when a word is on nearly every
asset). SQLite FTS5 on the same records can be faster when every word must match exactly (0 to 33 ms, 87 worst,
query alone) and is slower at worst for the looser matching used here (5 to 59 ms, 425 worst), with a larger file.

## For agents

`skill/afk/SKILL.md` is a skill that teaches an agent to pick assets with afk: small questions, sizes first, one pack, and always a sheet before a pick. Copy the `skill/afk` folder into an agent's skills folder (for Claude Code, `~/.claude/skills/` or a project's `.claude/skills/`).
