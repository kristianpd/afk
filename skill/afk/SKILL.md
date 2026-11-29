---
name: afk
description: Finding game assets (models, sprites, UI, textures, sounds, animations) in a library with the afk command-line tool. Use before picking any asset.
---

# Picking assets with afk

afk knows each asset's name, pack, size in metres, triangles, colours and shape, and draws it. Style and mood
only where a describer wrote them (`is:` lines): you judge those, and pictures show them best.

## The loop

1. **Start with the theme.** `afk theme "pirate tavern"` names the packs that hold it, best first: why (`has:`
   each word, `(label)` from the pack's name or labels, `no:` what it lacks), what each `holds:`, `goes with:`
   the packs nearest its look. Its first line, `sheet: PATH`, is one row a pack of its look: read it. Choose the pack whose
   look is the scene's. `find` ending with `a theme?` points here.
2. **Read the chosen pack whole.** `afk packs PACK` names everything in it, a folder a line, with sizes (a big pack: names
   only, or the first word of each and how many). It is the shopping list: the idea's roles, plus what the pack holds
   that sells the scene and you had not thought of (a piano, cobwebs, a market stall). Note every role it covers.
3. **Find those inside the pack and look at once.** Two or three words a role, split by commas, each saying what the
   thing is ("viking warrior", not "hero"; "snow ground", not "level"), with the pack's own words from its list:
   `afk find "table, bench, barrel, lantern" -p PACK -k model -n 4 --sheet`. Read the sheet (a role to a row,
   numbered with name and size; the list under the results says which id).
   **Only the roles the pack lacks** go to `--near PACK`: in the packs that go with it, then in packs of its style;
   `(other style)` marks the rest; a thing named for the whole role in another look is shown after the pack's own. A plainer piece of the chosen pack beats a finer one of another look: one look
   matters more than any single piece. A role the pack names differently (a "cowboy" in a pack of Hunters and Thugs)
   gets `-- PACK has nothing called that; its characters most like ...`: try those before leaving the pack.
   **Ground, sky and animals are searched beyond the chosen pack at once** (`--near PACK`, or no pack): few packs
   have their own, and a dirt row is no grass tile.
   Sounds, animations, UI and effects are rarely in a model pack: `afk theme` ends with `also:` lines for them; ask
   them in one find without `-k` (each question finds its own kind) or with several: `-k sound,anim`.
4. **Throw out wrong sizes.** Text: width x height x depth; sheet: the longest side (`-s 1..4` keeps that). Compare
   with the real thing (a tent 2-4 m long, a lantern 0.3 m, a door 2 m high); several times off is wrong, unless the
   line says `(small for a cow: x5 to fit)`: that model is only authored small, so keep it and `get --real-size`.
   A size asked for ("a car-sized rock") is a size, not a word: `afk find rock -s 2..7`. A car is never found by its size.
5. **Choose on the picture, from 4-6 candidates a role.** A name shows neither style nor truth (a "Bar" may be a
   cable). Choose what you have seen: pick names any pick no sheet showed you. `afk like ID`: more in the same look; `afk packs PACK WORDS`: what it holds.
6. **Answer with `afk pick ROLE=ID ROLE=ID ... --for ENGINE`** (`wall=d7037c0e`): role, id, kind, pack and the real
   path of each (`--for`: the file that engine reads), and one sheet of the set side by side: look at it, swap the odd one out (colour, detail, scale) and pick
   again. `odd one out:` names a piece from another pack than the rest when theirs has its own of that name (screen
   pieces are held against each other, not against the models): look at theirs and swap unless yours is plainly better. `nothing picked for:` names what a scene needs that the set lacks (animation for a character, with the library's
   best walk-and-idle pack; sound; music): find them, or answer `ROLE=none` on purpose. `not on a sheet you looked at:` names picks you never saw: look at them on its sheet before answering. Copy its paths, never type one. `-p PACK`: that pack's copy.
7. **Copy them in:** `afk get ID... DEST --for ENGINE` copies what a game imports, with what it needs. For Godot, add
   `--collider` for what must collide: a model keeps its own collision shapes; one with none gets `NAME_body.tscn` (it
   and a still body of fitted shapes): place the file its line names. The line says how close they are (`--fit tight`;
   `--still` for ground and walls). Fitted shapes do not follow bones. Its last lines say what was `carried over`,
   `approximated` and `left behind`: read them, and say what was lost. Every get is noted in the game's
   `.afk/assets.tsv` (id, engine, where, options); `afk get --again --for ENGINE` gets all of it again for another engine.

A line says what choosing needs; `afk show ID` all of it. `-t`, `-c`, `--with broken|open|lit|...` filter and print
theirs. Sheets get a new file (`-o FILE.png` to keep one). Do not pipe afk through head or grep: the lines are short and the first is the sheet.

## Roles pickers forget

Before answering, check each the idea needs, and search for it (`ROLE=none` only after a search found nothing):
enemy and character animations (walk, idle, hit, death); fire and flame effects; swing and impact sounds; music
(never "none" without `find "music" -k sound` and, when it says `folder X holds N sounds`, that `afk packs` line);
ambience loops; footsteps; sky; ground; HUD bars and buttons; animals.

## By kind

- **Models**: every step. Prefer the chosen pack, then those that go with it; `(other style)` only after seeing it beside the rest.
- **UI and sprites**: `--on dark` or `--on light` to match the game. Choose one interface pack with the first bar or
  panel and ask for the rest in it (`-p PACK`); leave it only for what it lacks. A panel frame is an empty box with a
  border, a fill a plain bar, an item slot a small empty frame, a cursor an arrow. One piece a role, never one for two.
- **States** (pressed, hover, lit, open, broken): `afk sheet ID --variants` draws the family; pick a pair that
  visibly differs, from one family (Button_04 with Button_04_Glow), or a family that has one before "none".
- **Sounds**: the line gives length, loop, loudness and character; check the length against the use (a footstep
  under 0.5 s, an ambience a long loop), prefer a marked loop for what loops, and state length and loop. Asked for
  music, a sound under 15 s is marked `(sting, 3 s)` and put below the tracks: a sting is not a level's music.
- **Animations**: the line gives length, looping, how the body moves and `body: male|female` when the file or its
  folder says. Take a set from one pack and one body so the skeleton matches.

## Cheap habits

- After `afk login` (`afk where` says the server) every command here works the same against that server: sheets
  are still paths on this machine, `get` still copies under DEST with every option and says what was lost, and `reject`, `want` and `log` stay local.

- An `is:` line says what a describer wrote it is; `is (like NAME):` is lent by a family member or look-alike in
  the same pack, so weaker: check the sheet. Keep a set to one look by its `style:` and `look:` words.
- `(folder: kitchen)`, `(material: rust)` or `(pack: pirate)` says a word was found only there, below names;
  `(dog: part of hotdog)` that it was found only inside a longer word, after whole words. `folder: music` on a sound
  is the folder it sits in, when its name does not say.
  Models' style tags (flat-coloured, detailed, vivid, muted, dark, light) are looks, not genres.
