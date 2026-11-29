# afk, the asset fitting kit

<img src="docs/sheet-find.png" alt="A numbered sheet from afk find: a tent, a fire hydrant and a bonfire for 'fire', bags, and pickup trucks, each with its size in metres" width="250" align="right">

**The assets you own, working in the engine you use.**

afk makes the game assets you own usable by an agent in the engine your game is built in. It gathers assets from
many sources into one read-only library, measures and draws them so an agent can see what the library holds and
choose by size and look, and hands them out as files the engine loads, saying what was carried, approximated and
left behind. Art travels between engines and logic stays with its engine: the game keeps a list of what it took, so
the same art can be handed out again for another engine.

The sheet on the right is one call: `afk find "tent, fire, backpack, pickup truck" -k model -n 4 --sheet`.
A row per question, a number per picture, the longest side above it. Note number 2: a "fire" hydrant: the name
matched, the picture says no.

## Three jobs

1. **Bring in.** Plain folders of models, textures and sounds; Unity packages, read without Unity; Godot and Unity
   projects. Nothing is changed in what was brought in, and the same file in six packs is known as one.
2. **Find and look.** Search by name, folder and measured facts (size in metres, triangles, colours, loudness,
   length), and numbered sheets of up to 36 candidates in one picture. Every asset has an id that survives a
   re-index.
3. **Hand out** (`afk get`). The files the engine reads, made on demand from the best original the library holds,
   with their materials, their real size where the name or the pack says what they should be (`--real-size`, Godot),
   and collision shapes fitted for Godot. Each hand-out says what was carried over, approximated and left behind.

An agent with `ls` and `grep` can already find a file by its name. What it cannot do is look at a model, know it is
100 times too small, or make it stand in a scene with its materials. That is the part afk is for: see, fit and
remember. Search is the catalogue.

No account, no engine and no model in the loop. Nothing in an asset file is run, and libraries are never written to.
One library can also be served to other machines on the home network: to the command line, to agents over the Model
Context Protocol, and to a person in a browser. See [The server](#the-server-other-machines-agents-and-a-browser).

## What travels

Art moves between engines; logic stays with its engine.

- **Textures and sprites**: as they are. A panel's stretch borders, measured from the picture, are written for Unity.
- **Sounds**: as they are (`--mono`, `--rate`, `--trim`, `--level` reshape a WAV).
- **Models**: the original file where the engine reads it, else a rebuilt mesh sized in metres, with skeleton and clips.
- **Materials**: colour, normal, metal, roughness, glow, see-through. A shader of its own is approximated, and said to be.
  A Unity material drawn by a Shader Graph is made a Standard material when the receiving project cannot draw the graph.
- **Scenes of still things**: Unity prefabs become Godot scenes with their parts; a Godot scene reaches Unity as one
  mesh, and afk says so. A game's own scenes are not carried.
- **Collision**: a prefab's own shapes are kept. `--collider` fits simple shapes to a model that has none, for Godot only.
- **Not carried**: scripts, shaders, particle effects, animation graphs, interface layouts. afk says they were left behind.
  No script is copied even into Unity, so the receiving project still compiles; afk names each one whose component shows
  as missing.

**Engines.** Godot is the engine afk is built for. `tools/rebuild` has Godot load every scene `afk migrate` makes
from a package; what `get --for godot` writes has not yet been loaded by a check. Unity is experimental:
`tools/verify-unity-import` has Unity load a GLB model with its maps, a see-through material, a sprite with stretch
borders and a sound, got with `get --for unity`, and, from a pack in Unity form, a prefab using scripts and a material
drawn by a Shader Graph; FBX, skeletons and clips are not yet checked there. glTF is the
neutral output for any other engine and has not been opened in one. There is no Unreal writer.

**The manifest.** Every `afk get` adds a line to `.afk/assets.tsv` at the game's root: id, kind, name, pack, engine,
the folder, the files, the options that shaped them, the day. It is the game's memory of what it took. `afk get --again --for unity
--into unity/Assets` hands the same art out again for another engine, each in the folder it had, with the options
that engine takes, and says what it does not take. It is experimental, as Unity is.

## Quick start

```
cargo install --path .
afk add ~/Assets          # a library; the pack folders inside are found by themselves
afk index                 # searchable by name at once, then measured; safe to stop and rerun
```

Ask for every role at once, a question between commas:

```
$ afk find "tent, fire, backpack, pickup truck" -k model -n 4 --sheet
sheet: /tmp/afk-sheets/afk-sheet-39919-0.png
# tent: 1 match
a955ac5d  tent  props  1.8x1.2x3.0m

# fire: 2 match
95be112d  fire_hydrant  props  0.5x0.8x0.4m
4ea54fa7  bonfire  props  0.9x1.0x0.9m

# backpack: 1 match
0a47b60a  backpack  props  0.6x0.6x0.3m
-- these do not:
614a46bd  duffel_bag  props  0.8x0.3x0.3m  (bag for backpack)

# pickup truck: 2 match
b5c46cc9  pickup_truck  vehicles  2.3x1.9x5.2m
b7137d01  pickup_truck_armored  vehicles  2.7x2.0x5.5m
...
  1  a955ac5d  tent
  ...
```

A command that draws a sheet says `sheet: PATH` first. Each line: id (stable across re-indexing), name, pack,
width x height x depth, and the state and variants it comes in: what choosing needs. Triangles, colliders, file
formats and related assets are in `afk show`; `-t`, `-c` and `--with` add the fact they filter by, and `--json`
keeps everything. Then the rest of the loop:

```
$ afk show b5c46cc9
b5c46cc9  pickup_truck  vehicles  2.3x1.9x5.2m  6.4k tri  [glb]
  .../vehicles/pickup_truck.glb
  tags: symmetric grey blue car-sized head-high
  parts: back wheels, front wheel l, front wheel r
  64% flat faces, halves 85% alike, 16 loose parts, 3 materials; ...; grey 66%, blue 21%, black 13%

$ afk like b5c46cc9 -n 3
# like b5c46cc9  pickup_truck  vehicles  2.3x1.9x5.2m
 89%  b7137d01  pickup_truck_armored  vehicles  2.7x2.0x5.5m
 88%  259b8d7c  broken_car  vehicles  2.6x1.8x5.5m  broken
 88%  a1a3971e  stationwagon  vehicles  2.1x1.9x4.8m

$ afk sheet a955ac5d 4ea54fa7 0a47b60a b5c46cc9 -o set.png               # the picks side by side
$ afk sheet a955ac5d 4ea54fa7 0a47b60a b5c46cc9 --to-scale -o scale.png  # one scale, a 1.8 m person
$ afk get b5c46cc9 art/vehicles                                         # the file, what it needs, a credit line
```

<img src="docs/sheet-set.png" alt="The four picks side by side" width="250"> <img src="docs/sheet-to-scale.png" alt="The same four at one scale, with a 1.8 m person beside the tent" width="250">

## Principles

The rules afk is held to (generic, read only, files untrusted, two dependencies, fast, the same every time) are in [AGENTS.md](AGENTS.md).

## For agents

`skill/afk/SKILL.md` teaches an agent to pick assets with afk and hand them out to its game. For Claude Code, copy the folder:

```
mkdir -p ~/.claude/skills && cp -r skill/afk ~/.claude/skills/afk
```

(or into a project's `.claude/skills/`). The loop it teaches, from a theme to files in the game, is in the skill.

**Sheets.** Pictures are numbered, with the name under each and the longest side above. One sheet of up to
36 assets costs about as much as two single pictures, so looking at candidates is cheap. Too many for one
sheet go on several, each saying which numbers it holds.

**From another machine, or over MCP**, the same loop works against a server: see below.

## The server: other machines, agents and a browser

`afk serve` runs on the machine that holds the library and answers three callers from the one index: the command
line elsewhere, agents that speak the Model Context Protocol (MCP), and a person in a browser. It is optional.

```
afk token new laptop --can look,get,note     # on the library's machine; the token is printed once
afk serve --bind ADDRESS --web web           # port 2350, its address on the home network; web/ is in this repository
```

Without `--bind` only that machine reaches it; without `--web` there are no pages. Add `--host NAMES` (a comma list)
if it is asked by a name besides its address. To run it in a container on a NAS, see [nas/README.md](nas/README.md).

**It is for a home network.** It speaks plain HTTP and keeps no passwords, and nothing here makes it reachable from
outside. A wider network would need a proxy in front that adds TLS and sign-in; afk has no support for one yet, and
its command line speaks `http://` only.

**Keys.** Every caller over the network shows a token made on the library's machine. `afk token list` names them and
`afk token drop NAME` ends one, with any browser signed in with it.

| Ability | Allows |
|---|---|
| `look` | search, facts, pictures, sound previews, reading sets |
| `get` | the files themselves |
| `note` | tags, corrections, hiding, changing sets |
| `run` | seeing and ending tokens, the server's state |

**The command line on another machine.**

```
afk login http://ADDRESS:2350    # reads the token from standard input
afk where                        # which server, and under which key
afk logout
```

After it, `find`, `show`, `like`, `theme`, `packs`, `sheet`, `pick`, `collider` and `set` ask the server. Sheets land
in the local sheet folder and `get` unpacks under DEST (ids or `--set`, with every option it takes here), saying what was carried over, approximated and left behind. `reject`, `want`
and `log` stay with the game's own `.afk` folder.

**Agents over MCP.** `afk mcp` speaks it over standard input and output, using this machine's library or the server it
is signed in to. An agent elsewhere can use `POST /mcp` with a token that has `look`. The tools are `theme`, `packs`,
`find`, `show`, `like`, `sheet`, `pick` and `sets`; sheets come back as pictures, and no tool hands out files. For
Claude Code:

```
claude mcp add afk -- afk mcp
claude mcp add --transport http afk http://ADDRESS:2350/mcp --header "Authorization: Bearer TOKEN"
```

(one of the two; the first keeps the token out of the agent's settings).

**In a browser**, open `http://ADDRESS:2350` and paste a token. The pages search the library or draft a scene said in
words, show a thing with what is like it, let you tag, rename or hide it, compare picks side by side or to one scale,
keep them as sets, browse packs and themes, and download files if the key has `get` (with `run`, also see and end
keys).

**Sets** are named picks, one thing a role, shared by the command line, agents and the pages:

```
afk pick shelter=a955ac5d fire=4ea54fa7 --save camp
afk set camp                      # role by role
afk get --set camp DEST --for godot
```

A name or tag a person gave a thing is searched like its own name, and what they hid leaves every search.
[docs/API.md](docs/API.md) has every route.

## Bring your own describer

Measurements cannot say style, mood or what a thing really is. Any vision model can, and afk keeps what it says.
afk never calls a model itself: you run the loop below with the model you choose (we use Claude Sonnet; see [docs/BENCHMARKS.md](docs/BENCHMARKS.md)). Several describers can work at once, and each describer's words are kept apart under its `--by` name.

```
afk describe help                        # the format and the loop, to hand to the model
afk describe todo -n 36 --by NAME        # a sheet of what has no words yet, and a line per number
afk describe add words.tsv --by NAME     # id TAB words, one asset a line
```

The words are searched just below names, and an `is:` line under a result says them:

```
$ afk find "shelter" -n 2
# shelter: 1 match
a955ac5d  tent  props  1.8x1.2x3.0m
  is: what: canvas ridge tent; use: prop; style: modern outdoor; ...
```

Several describers are kept side by side; `AFK_WORDS=NAME` chooses whose words are searched,
`AFK_WORDS=none` searches none. A result line leaves out the `also:` words and a mood of `-`; `afk show ID` says them all.

## Ranking

What afk measured of its speed, describers and picking is in [docs/BENCHMARKS.md](docs/BENCHMARKS.md).

**Ranker.** Results are ranked by BM25 over weighted fields (name, folder, pack, a describer's words; the describer's words stand in for the name where it lacks one), with the question's head noun weighted above the words before it and two of its words side by side in a name counted once more. What has every word still comes first.

**Search quality.** `afk score GOLD.tsv` runs a gold file through `find` with no model involved: a line is
`QUERY<TAB>FLAGS<TAB>ID ID...`, the ids being the right answers, judged once by a person or by a model looking at
sheets. A project keeps its own gold file outside this repository and runs `afk score` after each change; `--accept`
keeps the run as `GOLD.base.tsv`, and later runs say which queries got better or worse and exit 1 if the summary fell.
A query `like ID` is run as `afk like`. An optional fourth column holds the answers judged wrong; a result in
neither column has not been judged and is listed, so new answers are judged instead of counted wrong.

## Commands

`afk help` is short; `afk help all` has every command and flag and what each does.

## Formats it reads

| Kind | Files | What is measured |
|---|---|---|
| Models | glTF (`.gltf`, `.glb`), FBX (binary and text, from version 6), `.obj`, Godot `.tscn`, Unity `.prefab` and `.unity` (text, and binary of formats 9, 15 and 17: Unity 4 and 5) | size, triangles, colliders, LODs, parts, shape, colours, rigging |
| Interfaces and effects | Unity `.prefab` of interface pictures or particle systems | drawn flat: the pictures laid out by their rectangles, or a few still billboards of each system's texture tinted by its start colour; size in interface units, colours, `effect` |
| Materials | Godot `.tres`, Unity `.mat` | roughness, metal, see-through, glow, tiling, colours |
| Textures and sprites | `.png`, `.tga` (`.jpg`: pixel size only) | role, tiling, palette, stretch borders |
| Sounds | `.wav` (`.ogg`, `.flac`: length only) | loudness, length, pitch, brightness, loops, hits |
| Animations | clips in FBX and glTF | length, looping, movement, pose |
| Packages | `.unitypackage` | unpacked once into afk's own folder |
| Anything else | `.mp3`, `.psd`, `.tif`, fonts and the rest | name only (`get` writes a TIFF or PSD picture as a PNG for an engine that does not read it) |

## Files

Everything lives in `$AFK_HOME`, else `~/.afk`. `index.tsv` is one asset a line with every fact, made for
grep (`afk where` prints its path); `index.bin` is the word index a search maps into memory.
A server keeps its tokens (as hashes), browser sessions, tags, sets and picture cache in `serve/`; a machine signed in
to one keeps the address and token in `remote`, readable by its owner alone.
A sheet with no `-o` goes in `afk-sheets` in the temp folder; afk deletes its own sheets there a day later.

## In this repository

| Path | What is there |
|---|---|
| `src/`, `tests/` | the program and its tests |
| `web/` | the browser pages: plain HTML, CSS and JavaScript, no build step; `web/test/walk.mjs` walks them in a headless Chrome |
| `skill/afk` | the skill that teaches an agent to pick assets and hand them out |
| `nas/` | containers that import new packages and run the server on the library's machine |
| `AGENTS.md` | the rules for whoever changes afk |
| `docs/` | [API.md](docs/API.md): the server's routes; [INDEX.md](docs/INDEX.md): how files are grouped and read; [BENCHMARKS.md](docs/BENCHMARKS.md): what was measured |
| `tools/trial.py` | tries a new build on a copy of afk's home and says what changed |
| `tools/rebuild` | builds a Godot project from each of a folder's Unity packages and checks that every scene loads |
| `tools/verify-unity-import` | makes a small library, puts each kind of asset into a Unity project with `afk get --for unity`, imports it in Unity's batch mode and says per kind: works, loss (said by afk) or broken |

## Developing

```
env -u AFK_WORDS cargo test --release
python3 -I tools/trial_test.py
python3 -I tools/rebuild/rebuild_test.py
python3 -I tools/verify-unity-import/verify_test.py
```

With Unity on the machine (an editor signed in once, so batch mode has a licence),
`python3 -I tools/verify-unity-import/verify.py --work DIR [--unity PATH]` imports what `get --for unity` makes and checks
sizes, facing, materials and their pictures, sprite borders and sound lengths. Without Unity it says it skipped.

## License

MIT. See [LICENSE](LICENSE). The pictures in `docs/` show public-domain models ([docs/CREDITS.md](docs/CREDITS.md)).
