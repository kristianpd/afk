# afk, the asset fitting kit

<img src="docs/sheet-find.png" alt="A numbered sheet from afk find: a tent, a fire hydrant and a bonfire for 'fire', bags, and pickup trucks, each with its size in metres" width="250" align="right">

**The assets you own, working in the engine you use.**

afk gathers the game assets you own into one read-only library, measures and draws them so an agent can choose by
size and look, and hands them out as files your engine loads, saying what was carried, approximated and left
behind. Art travels between engines; logic stays with its engine. The game keeps a list of what it took, so the same
art can be handed out again for another engine.

An agent with `ls` and `grep` can already find a file by name. It cannot look at a model, know it is 100 times too
small, or make it stand in a scene with its materials. That is what afk is for: **see, fit, remember**.

The sheet on the right is one call: `afk find "tent, fire, backpack, pickup truck" -k model -n 4 --sheet`. Number 2
is a "fire" hydrant: the name matched, the picture says no.

## What it does

1. **Bring in** plain folders, Unity packages (read without Unity), and Godot and Unity projects. Nothing brought in
   is changed; the same file in six packs is known as one.
2. **Find and look**: search by name, folder and measured facts (metres, triangles, colours, loudness, length), and
   see up to 36 candidates on one numbered sheet. Every asset has an id that survives a re-index.
3. **Hand out** with `afk get ID... DEST --for godot|unity|gltf`: the files the engine reads, with their materials,
   real size and collision, and a report of what was carried, approximated and left behind.

No account, no engine and no model in the loop. Nothing in an asset file is run.

## What travels

| Kind | How |
|---|---|
| Textures, sprites | As they are. A panel's stretch borders are measured and written for Unity. |
| Sounds | As they are; `--mono`, `--rate`, `--trim`, `--level` reshape a WAV. |
| Models | The original where the engine reads it, else a rebuilt mesh in metres, with skeleton and clips. `--real-size` fixes a model its pack made far too small. |
| Materials | Colour, normal, metal, roughness, glow, see-through. A custom shader is approximated, and said to be; a Shader Graph material becomes a Standard one in a Unity project that cannot draw it. |
| Scenes of still things | Unity prefabs become Godot scenes with their parts. A Godot scene reaches Unity as one mesh, and afk says so. |
| Collision | A prefab's own shapes are kept. `--collider` fits new ones, for Godot only. |
| Not carried | Scripts, shaders, effects, animation graphs, interface layouts. No script is copied, so the receiving project still compiles; afk names each one left behind. |

**Engines.** Godot is the one afk is built for; Unity is experimental; glTF is the neutral output for anything else.
There is no Unreal writer. `tools/verify-unity-import` has Unity load in batch mode a model with its maps, a
see-through material, a sprite with borders, a sound, a prefab using scripts and a Shader Graph material.
`tools/rebuild` has Godot load every scene made from a package. Not yet checked by a tool: Godot loading what `get`
writes, Unity loading FBX, skeletons or clips, and glTF in any engine.

**The manifest.** Every `afk get` adds a line to `.afk/assets.tsv` at the game's root: id, where it went, the
options. `afk get --again --for unity --into unity/Assets` hands the same art out again for another engine, each in
the folder it had.

## Quick start

```
cargo install --path .
afk add ~/Assets     # a library; pack folders inside are found by themselves
afk index            # searchable at once, then measured; safe to stop and rerun
```

```
$ afk find "tent, fire, pickup truck" -k model --sheet
sheet: /tmp/afk-sheets/afk-sheet-39919-0.png
# tent: 1 match
a955ac5d  tent  props  1.8x1.2x3.0m
# fire: 2 match
95be112d  fire_hydrant  props  0.5x0.8x0.4m
4ea54fa7  bonfire  props  0.9x1.0x0.9m
# pickup truck: 2 match
b5c46cc9  pickup_truck  vehicles  2.3x1.9x5.2m
b7137d01  pickup_truck_armored  vehicles  2.7x2.0x5.5m

$ afk pick shelter=a955ac5d fire=4ea54fa7 truck=b5c46cc9 --save camp
$ afk get --set camp game/assets/camp --for godot --collider
```

`afk show ID` gives every fact, `afk like ID` what looks alike, `afk sheet IDS --to-scale` the picks beside a 1.8 m
person. `afk help all` has every command and flag.

<img src="docs/sheet-set.png" alt="The picks side by side" width="250"> <img src="docs/sheet-to-scale.png" alt="The same picks at one scale, with a 1.8 m person beside the tent" width="250">

## For agents

[`skill/afk/SKILL.md`](skill/afk/SKILL.md) teaches an agent the loop, from a theme to files in the game. For Claude
Code:

```
mkdir -p ~/.claude/skills && cp -r skill/afk ~/.claude/skills/afk
```

Agents without a shell can use MCP: `claude mcp add afk -- afk mcp`. Its tools search, look, pick and save sets;
files still come through `afk get`.

## The server

`afk serve` runs on the machine with the library and answers the command line on other machines (`afk login`),
agents over MCP (`POST /mcp`) and a person in a browser. It is for a home network: plain HTTP, no passwords, every
caller shows a token made on the library's machine (`afk token new NAME --can look,get,note`).

```
afk serve --bind ADDRESS --web web    # port 2350
afk login http://ADDRESS:2350         # elsewhere; reads the token from standard input
```

Routes are in [docs/API.md](docs/API.md); running it in containers on a NAS is in [nas/README.md](nas/README.md).

## Describers

Measurements cannot say style or mood; a vision model can. afk never calls one: you run the loop with the model you
choose (`afk describe help`), and each describer's words are kept apart under its own name and searched just below
names. Nothing depends on them.

**A model on your own machine.** `tools/describe/describe.py` runs that loop with a vision model you download and
run yourself: Ollama, or any server with an OpenAI-style API (LM Studio, llama.cpp, vLLM). It sends sheets only to
the address you give, nine pictures at a time, and stops at 200 assets unless told otherwise.

```
ollama pull qwen2.5vl:3b
python3 -I tools/describe/describe.py --model qwen2.5vl:3b -p SOME_PACK
AFK_WORDS=qwen2_5vl-3b afk find "rusty lantern"
```

On a laptop the 3B describes about one asset a second. On the find trial its words close about 40% of the gap
between no words and Claude Sonnet's; a 7B or 12B model did no better
([docs/BENCHMARKS.md](docs/BENCHMARKS.md)).

## Ranking

BM25 over weighted fields. `afk score GOLD.tsv` runs a gold file of questions and right answers through `find` and
says what got better or worse. What was measured of speed, describers and picking is in
[docs/BENCHMARKS.md](docs/BENCHMARKS.md).

## Formats it reads

| Kind | Files |
|---|---|
| Models | glTF, FBX (from version 6), OBJ, Godot `.tscn`, Unity `.prefab` and `.unity` |
| Materials | Godot `.tres`, Unity `.mat` |
| Pictures | `.png`, `.tga` measured; `.jpg` pixel size only; `.psd`, `.tif` handed out as PNG |
| Sounds | `.wav` measured; `.ogg`, `.flac` length only |
| Animations | clips in FBX and glTF |
| Packages | `.unitypackage`, unpacked once into afk's own folder |
| Anything else | by name |

## In this repository

| Path | What is there |
|---|---|
| `src/`, `tests/` | the program and its tests |
| `web/` | the browser pages: plain HTML, CSS and JavaScript, no build step |
| `skill/afk` | the agent skill |
| `nas/` | containers that import new packages and run the server |
| `site/` | the project's web page |
| `tools/` | `trial.py` (a build tried on a copy of afk's home), `rebuild` (Godot check), `verify-unity-import` (Unity check), `describe` (a vision model you run yourself, through `afk describe`) |
| `docs/` | [API.md](docs/API.md), [INDEX.md](docs/INDEX.md), [BENCHMARKS.md](docs/BENCHMARKS.md) |
| [`AGENTS.md`](AGENTS.md) | the rules afk is built under: generic, read only, files untrusted, two dependencies |

Everything afk makes lives in `$AFK_HOME`, else `~/.afk`.

## Developing

```
env -u AFK_WORDS cargo test --release
python3 -I tools/trial_test.py
python3 -I tools/rebuild/rebuild_test.py
python3 -I tools/verify-unity-import/verify_test.py
python3 -I tools/describe/describe_test.py
```

With Unity installed and signed in once, `python3 -I tools/verify-unity-import/verify.py --work DIR` runs the Unity
check; without it, it says it skipped.

## License

MIT. See [LICENSE](LICENSE). The pictures in `docs/` show public-domain models ([docs/CREDITS.md](docs/CREDITS.md)).
