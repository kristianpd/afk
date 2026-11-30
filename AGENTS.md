# afk: the rules

Rules for whoever changes this repository, person or agent. A rule here is broken only with the owner's
explicit yes, given for that change; the commit names the rule and says why. What no rule covers is yours to
decide. Where this file and another disagree, this file is right and the other is fixed in the same commit.

## What afk is

afk makes the game assets you own usable by an agent in the engine your game is built in. It gathers assets
from many sources into one read-only library, measures and draws them so an agent can see what the library holds
and choose by size and look, and hands them out as files the engine loads, saying what was carried, approximated
and left behind. Art travels between engines and logic stays with its engine: the game keeps a list of what it
took, so the same art can be handed out again for another engine.

It is made for agents: every answer is short text, and a picture only when asked for. The name is the asset
fitting kit. Its worth is in three things file tools cannot do: see (a sheet and metres for a file an agent
cannot open), fit (materials, scale, collision, a prefab made into a scene) and remember (the game's manifest).
Search is the catalogue that reaches them.

Work is judged against five steps, in this order. A change that serves none of them is noise.

1. **Bring assets in.** Any folder, any engine's package, free or bought, into one library on disk. Nothing
   is changed in what was brought in; the same file in two packs is known as one.
2. **Hand them out for the engine in use.** Find first; then `get` gives the files the game's engine reads,
   translated from the best source the library holds.
3. **Show, don't list.** One sheet of numbered pictures answers "is this the look" for many candidates at
   once, so the agent does not open assets one by one.
4. **Know what things are, cheaply.** Size, shape, colour, materials, loudness and the like are measured,
   not guessed. A model's words are added where someone chose to pay for them; nothing depends on them.
5. **Answer a theme.** The agent turns a theme into the things a scene needs; afk says which packs hold it,
   shows their look, says what each holds and which packs go with them.

The measure of all of it is the work an agent does to get the right asset working in a game: tool calls,
pictures opened, tokens. Fewer for the same result is better. It is measured by a delivery trial: tasks graded by
an engine loading the result, not by a model's opinion. That trial is not built yet; until it is, no file claims
afk does better than plain file tools.

From here the main job is step 2, delivery: getting the assets found working in a game. Ranking is good
enough; it is touched only when the find trial falls.

## What afk is not

- Not an engine or an editor. It starts none, and nothing in an asset file is ever run.
- Not a store. It downloads nothing from one, signs in to none and knows no vendor.
- Not a model. It calls none. A describer's words are optional and kept apart.
- Not a carrier of game logic. Scripts, shaders, particle systems, animation graphs and interface layouts
  stay with their engine.
- Not a public service. The server is for a home network.

## The rules

### 1. Generic

No game, vendor, store or pack is named in this repository, and no list of what one holds. Engines appear
only as file formats. What is true of one library (its prefixes, its shared folders, its words) lives in that
library's afk home, never here.

### 2. No assets here

No asset is committed. Tests write their own files (`tests/fixture`). Pictures in `docs/` are of
public-domain models and are credited (`docs/CREDITS.md`).

### 3. The library is read only, and writes stay where they were sent

- afk never writes to a source folder. What it makes goes in its own home, or where a command was told.
- `get` writes only under its destination, including where a path would lead through a link, and never over
  a file without `--force`; a file it writes over is replaced by a new one, so a hard link to the old one is
  not changed. `get --again --into` checks each folder under the game it writes into.
- `get` refuses a destination at, under or above a source folder, and never copies a file onto itself.
- A tar from a server is checked whole before one file is written. A package is unpacked only into afk's
  own folder, every name in it made a plain name.
- A get that fails part way still says each file it wrote and notes them in the manifest; running it again is
  safe.
- The index lives on the machine that searches, not in the library.

### 4. Files are untrusted

- A reader returns an error on damage. It does not panic, run anything, follow a path out of its project, or
  allocate by a length it has not checked against the bytes at hand.
- Catching a panic around a file is the net, not the plan: a reader that needs it has a bug.
- A new reader comes with a test that feeds it cut-off and scrambled files.
- A file's facts are kept while its size and time hold. A reader that now says something else raises its
  version (`ver()` in `src/facts/mod.rs`), or the old facts stay in every home with nothing to show it.

### 5. Two dependencies

`miniz_oxide` and `ruzstd`, for compressed data inside files. The rule is there so the whole program can be
read and trusted, and builds anywhere in a minute. A third needs the owner's yes and a reason of that weight.

### 6. Fast

- The aim is one question to `afk find` in under 50 ms at two million assets on a laptop. It is not yet held
  for words in more than about one name in fifty, nor for `-p` and `--near`. Until a bench tool is in `tools/`,
  no file claims the bar is met.
- It is measured on a made-up index (`afk rebuild` builds `index.bin` from an `index.tsv`, opening no
  asset). How that index was made is part of the claim: the commit says it. Once there is a bench tool, the
  commit uses it.
- A change to search, to the layout of `index.bin` or to what a search reads says the slowest time in its
  commit.
- Indexing can be stopped and run again and loses nothing.

### 7. Stable and the same every time

- The same library gives the same ids, facts and sheets on any machine.
- An id survives a re-index. A change that would move ids is trialled first and says how many moved.
- A changed layout of `index.bin` raises `MAGIC` (`src/index.rs`).
- Read `docs/INDEX.md` before changing how files are grouped or read, or working on a copy of a home. A
  change to either is tried first with `python3 -I tools/trial.py target/release/afk DIR`, and every line it
  prints is explained before shipping.

### 8. Output is for agents

- Short lines. An id on every line that names a thing; ids survive a re-index.
- A command that draws a sheet says `sheet: PATH` first (`pick` says it on standard error, after its warnings).
- A plain "no good match" when there is none. A near miss says what is missing.
- Exit 0 for an answer, 1 for none (or a check that fell), 2 for an error.
- Nothing is printed that an agent cannot act on.

### 9. Engines

- The library keeps assets in their original form. Files for an engine are made on demand by `get`; no
  per-engine copy is stored.
- What an engine reads as it is, it is given as it is.
- What is carried: pictures and sprites, sounds, models with their skeleton and clips, materials, scene trees
  of still things. Collision shapes only for Godot: a prefab's own are kept in the Godot scene made of it, and
  `--collider` fits new ones; a conversion for Unity or glTF makes none. What is not carried: scripts, shaders,
  effects, animation graphs, interface layouts, and a game's own scenes.
- Every conversion says what was carried over, what was approximated and what was left behind. Nothing is
  dropped in silence.
- Godot is the engine afk is built for, Unity the second. glTF is the neutral output, for any other engine.
  There is no Unreal writer and no `--for unreal`.
- An engine is supported for a kind of asset once a check in `tools/` has that engine load what `get` wrote for
  that kind and checks what matters (size, materials, references, collision), on the library's machine and
  through a server. Until then help and docs call that kind experimental, or say what was checked and what not.
- Checked today: `tools/verify-unity-import` has Unity load, in batch mode, what `get --for unity` wrote on the
  library's machine for a GLB model with its maps, a see-through material, a sprite with stretch borders and a
  sound; a Godot scene (one mesh) and a material with its own shader arrive with the loss afk says. From a pack in
  Unity form, a prefab using scripts arrives without them and the project still compiles, and a material drawn by a
  Shader Graph, in a project on the built-in pipeline, is drawn by the Standard material afk makes of it.
  `tools/rebuild` has Godot load every scene `afk migrate` makes from a package, run by hand. Not checked: Godot
  loading what `get` writes (collision bodies included), Unity loading FBX, skeletons, clips or a get through a
  server, `get --again`, and glTF output in any engine.
- `afk get` writes a manifest, `.afk/assets.tsv` at the game's root, of what it put where; `afk get --again`
  hands the same things out for another engine, each in the folder it had, and says what that engine does not
  take. A line afk cannot read is kept as it is. The file is written whole or not at all, sorted by id, by one
  get at a time (a lock file beside it); a path in it reads back as it was. A place it names is checked like any
  other untrusted path.
- An option the chosen engine's path cannot honour is an error or is said to be left out; it is never ignored,
  and never noted as done.
- A get through a server writes the same files as a get on the library's machine, into an empty folder or one that
  already holds assets; a test compares them.

### 10. The ranker

BM25 over weighted fields is the ranker. A change to ranking is checked against the find trial before it
merges, and its score is said in the commit. A special case for one question needs a second question it
also helps.

### 11. The server

- Plain HTTP, for a home network. afk has no TLS and no passwords; a caller shows a token.
- A token is made only on the server's machine, said once, and kept as a hash.
- No route takes a path on the server's machine, and no answer says where the library or afk's home is on disk.
  The names a get sends of files inside the caller's game are checked like any untrusted path.
- A route's shape changes in `docs/API.md` in the same commit as the code.
- From the next change to any of them: each operation has one implementation, shared by the command line,
  HTTP, MCP and the web pages, and a surface prints the answer its own way without working it out again. Not so
  today: the server words find's verdicts again, `/scene` plans in the HTTP layer, and `web/fake.js` answers
  every route a second time for the pages' tests.

### 12. No spend, nothing sent

afk makes no call to any service but an afk server its user signed in to. An optional tool in `tools/` may call a
model, only at an address its user gives, and downloads none; afk does not need it. No describing or labelling that
costs money is run without the owner's yes, and never over a whole library.

### 13. One place for each truth

- Commands and flags: `afk help all`.
- Routes: `docs/API.md`.
- The index: `docs/INDEX.md`.
- The agent's loop: `skill/afk/SKILL.md`.

Other files link to these and do not repeat them.

### 14. Proof before merge

- `env -u AFK_WORDS cargo test --release` before every commit.
- A new test is seen to fail first: break the code, watch it fail, edit the break back.
- Python that reads library files runs with `python3 -I`.

## Asking to break a rule

Say which rule, what breaking it buys, and what it costs. Wait for the owner's explicit yes for that change.
Put the rule's number and the reason in the commit. If the rule is wrong for good, change this file in the
same commit.
