---
name: afk
description: Finding game assets (models, sprites, UI, textures, sounds, animations) in a library with the afk command-line tool. Use before picking any asset.
---

# Picking assets with afk

afk knows each asset's name, pack, size in metres, triangles, colours and shape, and can draw it.
It cannot know style or mood unless a describer wrote them (`is:` lines). You judge those, and pictures show them best.

## The loop

1. **Ask all the roles at once and look at once.** Two or three words a role, split by commas:
   `afk find "army tent, camp fire, bed roll, oil lantern" -k model -n 6 --sheet`
   One call prints the text results and draws them on one sheet, a role to a row, each picture numbered
   with its name and size; the `sheet: PATH` line at the end is the picture. Read it. Too many for one
   picture go on several, each `sheet:` line saying which numbers it holds; read them all.
   Each part between commas is its own question, one word or several (`"tent, lantern"` is two).
   Synonyms are already covered. Try other words only when a role finds nothing or only near misses
   (the lines after "-- these do not").
2. **Throw out wrong sizes.** The text gives width x height x depth, the sheet the longest side. Compare with
   the real thing (a tent 2-4 m long, a campfire about 1 m, a lantern 0.3 m, a door 2 m high). `-s 1..4`
   keeps only that longest side. A model several times too big or too small is wrong, however good its name.
3. **Find the pack that holds the set.** A set must look like one style: one pack, or packs from one
   family. Note which packs come up for most roles, then search inside one with `-p PACK`
   (`afk packs WORDS` and `afk list PACK WORDS` show what a pack holds).
4. **Choose on the picture, from 4-6 candidates a role.** A name does not show the style, the colours or
   whether the thing is what it says (a "Bar" may be a cable, a "Frame" a decoration, an "Axe" a hammer).
   Do not pick from the text and then look to confirm: draw the candidates (`-p PACK -n 6 --sheet`) and
   choose between them by number. Never pick a model, sprite, texture, material or UI piece you have not seen.
5. **Check the set side by side.** Draw your picks together: `afk sheet ID ID ID ...`. Do they match in
   colour, detail and scale? Swap the odd one out.
6. **Answer with `afk pick ROLE=ID ROLE=ID ...`** (`wall=d7037c0e`): it prints role, id, kind, pack and the real path for each and draws the set together. It refuses what you have not seen on a sheet, so look first. Copy its paths, never type a path yourself. `-p PACK` takes that pack's copy.
   `afk like ID` finds more in the same look. Say "none" when nothing fits rather than forcing a weak pick.

Sheets pick their own new file and print where; give `-o FILE.png` only to keep one somewhere.

## By kind

- **Models**: steps 1-5 in full. Prefer one pack; borrow from a sibling pack only after seeing it beside the rest.
- **UI and sprites**: look at every pick (`--on dark` or `--on light` to match the game's background). Check the
  role: a panel frame is an empty box with a border, a fill is a plain bar, an item slot is a small empty frame,
  a cursor is an arrow (a crosshair is a reticle). Give each role its own piece; do not reuse one for two roles.
- **States** (pressed, hover, lit, open, broken): draw the family with `--variants` and pick a pair that visibly
  differs, from the same family (Button_04 with Button_04_Glow, not Button_01 with another's glow). If no pair
  differs, choose a family that has one before you answer "none".
- **Sounds**: the line gives length, loop, loudness and character (punchy, muffled, rapid). That is usually enough;
  check the length against the use (a footstep under 0.5 s, an ambience a long loop), prefer a file marked as a
  loop for anything that must loop, and state the length and loop in your answer.
- **Animations**: the line gives length, looping and how the body moves. Take a set from one pack so the
  skeleton matches.

## Cheap habits

- Words a describer wrote for what a thing is are searched too, and an `is:` line under a result says them
  (what it is, its use, style, mood and look); `(described: ...)` marks a result found only through them.
  `is (like NAME):` and `(borrowed: ...)` are words lent by a described family member or look-alike in the
  same pack: weaker, so check the sheet before trusting them.
  Keep a set to one look by its `style:` and `look:` words, then confirm on the sheet.
- Folder names, material and picture names, and pack labels are searched too, below names: `(folder: kitchen)`,
  `(material: rust)` or `(pack: pirate)` says a word was found only there. Models carry measured style tags
  (flat-coloured, detailed, vivid, muted, dark, light) in their line; they are looks, not genres.
- Reading the sheet is one call and part of the answer, not an extra: in tests, the picks that went wrong
  (a sword twice too long, a wall kit that clashed with the rest) were ones made from text alone.

- Put every role in one `find --sheet`; each call can take many.
- Use `-n` to keep lists short (`-n 6` per role is plenty once you know the pack).
- Once the pack is known, one more `find -p PACK --sheet` for the roles still open is usually the last look.
