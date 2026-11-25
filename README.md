# afk, the asset finder kit

Finds game assets in folders you already have, from the command line, fast enough for an agent to ask
ten questions at once. It reads names, real sizes, triangle counts, colliders and sound lengths straight
from the files. No server, no account, no engine, no model in the loop. Nothing in an asset file is run,
and your libraries are never written to.

```
cargo install --path .
afk add ~/Assets                     # a library; pack folders inside are found by themselves
afk add ~/dev/mygame --game          # a game: what it already uses is marked
afk index                            # searchable by name at once, then measured; safe to stop and rerun

afk find "guard tower" "sandbag wall" "burnt truck"
afk find "warehouse" -k model -s 15..40 -c        # 15 to 40 m, with a collider
afk find -k vfx                      # what there is of a kind
afk list castle-pack walls           # browse a pack, variants folded together; --from 151 goes on
afk show 32859b9c
afk get 32859b9c art/towers          # the file, what it needs, and a credit line

afk sheet "panel frame" "warning icon" -o s.png      # numbered pictures, and what each sprite can be used as
afk pick 2725cac9 a6e71ee6 --look hud --note panels   # this game's board for a look; afk board hud -o hud.png
afk pick a6e71ee6 --look hud --border 12,8,12,8        # left,top,right,bottom in the original's pixels, where the guess is wrong
afk pick --look hud - < picks.tsv                      # many at once: name, key, side, note, with tabs between
afk get --look hud art --side 128                      # a whole look, cut, made small, with sprites.json for the borders
afk collider 32859b9c --godot tower.tscn              # a few simple shapes; --still for what never moves
```

One line a result: id, name, pack, width x height x depth, triangles, colliders, `twin` (an intact and a
broken version exist), variants, builds, and the games that already use it. `engine scene only` means it
comes with no mesh file. A question nothing answers well says so, shows the closest three and exits with 1.

## What it knows

| | |
|---|---|
| Size, triangles, colliders, LODs | `.fbx` (binary), `.glb` `.gltf`, `.tscn` with its mesh resources, `.obj` (no colliders) |
| Length | `.wav` `.ogg` `.flac`, animation clips in `.fbx` and glTF |
| Pixels | `.png` `.tga` `.jpg` |
| Stretch borders, tintable or not, the drawn box | `.png`, by `sheet` and `show` |
| Collision shapes, volume, centre of mass | `.fbx` `.glb` `.gltf` `.obj`, by `collider` |
| Name only | `.prefab` `.uasset` `.blend` `.mp3` `.psd` fonts, materials and the rest |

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
