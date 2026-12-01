# What `afk serve` answers

One server beside the library answers the command line, agents and a browser from the one index. This page is
the agreement between the server and whatever calls it: the routes, and the shape of each answer. A change to a
shape goes in this file in the same commit as the code.

    afk serve [--port 2350] [--bind 127.0.0.1] [--host NAMES] [--web DIR]

The server speaks plain HTTP/1.1 and never TLS; what faces a wider network is a proxy in front of it. Nothing in
an asset file is run, the library is read only, and the server writes one folder of its own in afk's home
(`serve/`): tokens, sets, tags, what each caller has seen, a picture cache, and the tiles sheets drew.

## Rules for every route

- Everything is under `/api/v1`. Answers are JSON in UTF-8 unless a route says a picture, a sound or a tar.
- An id is 8 hex digits, the same id the command line prints. A route never takes a path on the server's machine; the names a get sends of files inside the caller's game are checked like any untrusted path.
- A failure is a status and one plain sentence: `{"error": "no asset a955ac5e"}`. 400 a bad question, 401 no
  key, 403 a key that may not do this (`"needs": "get"` says which ability), 404 nothing of that name,
  405 a route that is not asked that way, 413 a body over the limit, 429 too many at once (the command line asks
  again for about 30 s), 503 no index yet.
- A request is asked for by an address, `localhost`, or a name given with `--host` (`--host nas.local`); any other
  name in `Host` is answered 421, so a page of another site that took a name over reaches nothing.
- At most 64 connections at once and 16 from one address (a browser holds six and a few opened ahead); one past them is
  answered 429 whole, its request read and let go first, so the caller hears it rather than a reset. A request is refused past 16 KB of headers or 1 MB of
  body (4 MB for `/get` and `/words`), and dropped when its headers take more than 10 s, after 30 s of silence, or after 60 s in all.
  A body is sent whole with a `Content-Length` (no chunks) and is one JSON value with
  `Content-Type: application/json`; a form a page of another site could send is refused. One request a
  connection.
- Times are seconds since 1970. Sizes are metres, width height depth. Lengths of sounds and animations are
  milliseconds.
- Pictures carry an `ETag` and `Cache-Control: private, max-age=86400`; an id's picture changes only when the
  asset's facts do, and `If-None-Match` with its `ETag` answers 304.
- What is said of a file (`paths`) starts at the library's top folder, never above it; no answer, error or
  command's output says where the library or afk's home is on the server's disk.

## Keys and abilities

A caller shows one of two keys.

- **A token afk made.** `Authorization: Bearer afk_...`. Made on the server's machine with
  `afk token new NAME --can look,get,note`, printed once, kept there only as a line in `serve/tokens.tsv`.
- **A browser session.** `POST /api/v1/session` with `{"token": "afk_..."}` answers 204 and sets a cookie
  (`HttpOnly`, `SameSite=Strict`, 30 days); `DELETE /api/v1/session` ends it. Signing in, and every request by
  cookie, is refused when its `Origin` is not this server's own address. A request that changes anything and
  comes by cookie must carry the header `X-Afk: 1`, which a page of another site cannot send. A session belongs to
  the token it was opened with: dropping that token ends it, and a token made again under the same name does not
  open it again.

A later step adds a third: the name a sign-in proxy in front vouches for. It is not built yet and no route
depends on it.

What a key may do is a list of abilities:

| Ability | Allows |
|---|---|
| `look` | search, facts, pictures, sound previews, reading sets |
| `get` | the files themselves |
| `note` | tags, corrections, hiding, changing sets |
| `run` | tokens and the server's state |

`GET /api/v1/me` answers who is asking:

    {"who": "mac", "can": ["look", "get", "note"], "things": 131204, "indexed": 1795800000, "version": "0.1.0"}

## A thing

Lists hold the short form:

    {"id": "b5c46cc9", "kind": "model", "name": "pickup_truck", "pack": "vehicles",
     "size": [2.3, 1.9, 5.2], "tris": 6400, "ms": 0, "px": [0, 0], "variants": 2,
     "flags": [], "mine": ["getaway car"], "says": ""}

`kind` is one of `model anim sound ui texture material font scene vfx`. A number that does not apply is 0.
`flags` are the states it comes in (`broken`, `open`, `lit`...). `mine` are the tags people gave it. `says` is a
remark for the person choosing, such as `small for a cow: x5 to fit` or `bag for backpack`, else empty.

`GET /api/v1/things/ID` answers the long form: the short form and

    "colliders": "", "lods": 0, "builds": ["glb"], "in_game": [], "also_in": [], "textures": [],
    "tags": ["symmetric", "grey", "blue", "car-sized", "head-high"],
    "parts": ["back wheels", "front wheel l", "front wheel r"],
    "print": "64% flat faces, halves 85% alike, 16 loose parts, 3 materials; grey 66%, blue 21%, black 13%",
    "is": "", "called": "", "hidden": false,
    "family": ["b7137d01"], "related": {"texture": ["0c1d2e3f"]}, "sets": ["roadside-camp"],
    "paths": ["vehicles/pickup_truck.glb"]

`tags` are measured, `is` is a describer's words, `called` is what a person said it really is. `family` are its
variants. `paths` start at the library's top folder: the server's own disk layout is never said.

| Route | Needs | Answers |
|---|---|---|
| `GET /things/ID` | look | the long form |
| `GET /things/ID/like?n=12&near=PACK` | look | `{"of": THING, "like": [{"score": 0.89, "thing": THING}]}` |
| `GET /things/ID/picture?side=320&on=dark` | look | a PNG, `side` one of 64, 128, 256, 320 or 512 (another is drawn at the next of them), `on` `dark`, `light` or `check`; `&person=1` draws a 1.8 m person beside a model |
| `GET /things/ID/sound` | look | a WAV to listen to: one channel, 22 kHz, at most 30 s |
| `PUT /things/ID/tags` | note | body `{"tags": ["getaway car"]}` replaces the person's tags; answers the long form |
| `PUT /things/ID/called` | note | body `{"name": "hammer"}`, or `""` to take it back |
| `PUT /things/ID/hidden` | note | body `{"hidden": true}`: out of every search until taken back |

A tag is at most 40 letters and a thing holds at most 20. Tags and `called` are searched like names, at once: a
thing with every word of a question in them, or in them and its name, comes first. They are searched the same
on the command line of the machine whose afk home holds them.

## Finding

`GET /api/v1/find?q=tent,fire&kind=model&n=12`

| Parameter | Means |
|---|---|
| `q` | questions between commas, as on the command line |
| `kind` | one kind or several between commas |
| `size` | longest side in metres, `1..4` |
| `tris` | triangles, `..10000` |
| `pack` | only inside this pack |
| `near` | this pack's things first, then the packs that go with it; a comma list keeps to several (`near=spooky,props`) |
| `with` | a state: `broken`, `open`, `lit`... |
| `n` | how many a question, 1 to 60, 12 if not said |

    {"groups": [
      {"question": "backpack", "match": [THING], "other": [THING],
       "say": ["PACK has nothing called that; its bags most like it follow"]}
    ]}

`match` has what was asked, best first. `other` is what came close and is not it, each with a `says`. `say` are
the lines the command line prints under a question (`a theme?`, a folder that holds many). A question with no
answer has both lists empty and a `say` of `no good match`.

`GET /api/v1/sheet?ids=a955ac5d,4ea54fa7&on=dark` answers one PNG of numbered pictures in the order given, at
most 36. `&to_scale=1` draws them at one scale with a person; `&variants=1` with one id draws its family;
`&cell=160` sets the side of a picture.

## Themes and packs

`GET /api/v1/theme?q=roadside camp at night&n=5`

    {"packs": [
      {"pack": "props", "has": ["camp", "roadside"], "lacks": ["night"], "label": ["roadside"],
       "holds": "tents, fires, bags, signs, fences, barrels", "count": {"model": 412, "texture": 31},
       "goes_with": ["vehicles", "nature"], "look": [THING, THING, THING, THING, THING, THING]}
     ],
     "also": [{"kind": "sound", "count": 14, "words": ["campfire", "crickets"]}]}

`label` are the words found in the pack's name or labels. `look` is six things that show the pack's look.

| Route | Needs | Answers |
|---|---|---|
| `GET /packs?q=WORDS` | look | `{"packs": [{"pack": "props", "count": {"model": 412}, "labels": "", "about": ""}]}`, all of them without `q` |
| `GET /packs/NAME?from=0&n=200` | look | `{"pack": "props", "count": {...}, "goes_with": [...], "things": 412, "folders": [{"folder": "camp", "things": [THING]}]}`; `things` is the whole count, `from` and `n` page through it |

## A scene

`GET /api/v1/scene?q=graveyard at night&n=8` drafts a set for a scene said in words, from the packs that make it
up together.

    {"scene": "graveyard at night",
     "packs": [{"pack": "spooky", "words": ["graveyard"]}, {"pack": "props", "words": ["night"]}],
     "missing": [],
     "roles": [
       {"role": "fence", "thing": THING, "other": [THING]},
       {"role": "lantern", "thing": THING, "other": []},
       {"role": "ground", "thing": THING, "other": [THING, THING]},
       {"role": "ambience", "thing": THING, "other": [THING]},
       {"role": "music", "thing": null, "other": [], "say": "no good match"}
     ],
     "also": [{"kind": "sound", "count": 14, "words": ["night"]}]}

- `packs` are at most three: the one whose look leads (as `/theme` ranks them), then each that has a word of the
  scene the ones before it lack. `words` are the words each one brings. `missing` are the scene's words that no
  pack has.
- `roles` are at most `n` (1 to 24, 8 by default). First come the things the scene's words name in their own
  names, then those that have a word only by their pack or folder, taken a word at a time so every word gets a
  role. A role is named from the thing's name (a camp's fire is `fire`; a sign for a lab is `sign`). Sets of
  characters, put-together buildings and demos are not roles, and a word found inside another word (night in
  knight) does not count.
- The last three roles are always `ground` (a material, never a normal or height map), `ambience` and `music`
  (sounds). Each is looked for with the scene's words first. Music is taken only with one of them; a role with
  nothing is `null` with `say`.
- `other` is up to three more for the same role, never another design of a thing already given.
- `kind` (models by default), `size`, `tris` and `with` narrow the things as in `/find`.

The draft is not kept. `PUT /sets/NAME` keeps it whole once a person or agent has chosen.

## Sets

A set is a named answer: a thing for each role a scene needs. It is the same whether a person builds it in a
browser or an agent saves what it picked. A name is letters, digits, `-` and `_`, at most 60; a role is at most
40 letters.

`GET /api/v1/sets` answers `{"sets": [{"name": "roadside-camp", "roles": 7, "filled": 4, "changed": 1795800000, "by": "mac"}]}`.

`GET /api/v1/sets/NAME`

    {"name": "roadside-camp", "changed": 1795800000, "by": "mac",
     "roles": [
       {"role": "shelter", "thing": THING, "none": false, "by": "mac", "when": 1795799000, "note": ""},
       {"role": "ground", "thing": null, "none": false, "by": "", "when": 0, "note": ""},
       {"role": "music", "thing": null, "none": true, "by": "mac", "when": 1795799000, "note": ""}
     ],
     "odd": [{"role": "vehicle", "say": "from another pack than the rest; props has a pickup of its own"}],
     "lacking": ["ground", "fire sound"]}

On the command line, `afk pick ROLE=ID... --save NAME` keeps a pick as a set (a role again is replaced),
`afk set` lists the sets, `afk set NAME` says one role by role, `afk set NAME ROLE=ID ROLE=none ROLE=` changes
it (`ROLE=` takes the role out), and `afk get --set NAME DEST` copies its things. Through `/run`, `pick --save`
needs `note` as well.

`none` is a role left empty on purpose. `odd` and `lacking` are what `afk pick` says about a set. A thing that
has left the library stays in its role with `"gone": true` in place of its facts.

| Route | Needs | Does |
|---|---|---|
| `PUT /sets/NAME` | note | body `{"roles": [{"role": "fire", "id": "a955ac5d", "note": ""}, {"role": "music", "none": true}]}`, at most 100 roles, each once. Replaces the whole set, and an empty list takes it away. Answers the set |
| `PUT /sets/NAME/roles/ROLE` | note | body `{"id": "a955ac5d"}`, `{"none": true}` or `{}` for a role still to fill; an optional `"note"`. Makes the set if there is none. Answers the set |
| `DELETE /sets/NAME/roles/ROLE` | note | takes the role out; answers the set |
| `DELETE /sets/NAME` | note | 204 |
| `GET /sets/NAME/sheet?to_scale=1&on=dark` | look | one PNG of the set, a number a role in the set's order |

## The files

`POST /api/v1/get` with `{"ids": ["b5c46cc9"], "for": "godot"}` or `{"set": "roadside-camp", "for": "godot"}`
needs `get` and answers a tar (`application/x-tar`) of what `afk get` would have written into a folder: the
files, what they need, and `CREDITS.md`. `for` is `godot`, `unity`, `gltf`, or left out for the files as
they are. `"options": ["--collider", "--fit=tight", "--real-size"]` are the command line's options that shape the
files, at most 40 words: `--as`, `--collider`, `--real-size`, `--mono`, `--rate`, `--trim`, `--level`, `--side`,
`--flip-green`, `--related`, `--fit`, `--within`, `--max`, `--still`, `--limbs`. Where the files go and
`--credits` are the caller's; any other option is 400. `"force": true` is `--force`.
`"project": "godot", "at": "assets/props"` (or `"unity"`) says where the caller's DEST sits in its engine's
project: its folders from the folder with project.godot, or with Assets and ProjectSettings. The server writes
as if its DEST sat there, so res:// paths, import settings and guids are the bytes a get on the library's machine
writes into that DEST. `at` is folder names split by `/`, none empty, `.` or `..`; anything else is 400. The tar
holds only files the get wrote: never the project.godot or project folders the server made to stand for the
caller's project.

What is already in DEST shapes a get as much as the library does: a file there is kept (unless `force`), a Unity
note's guid is what other files call it by, a material of the same name is compared, and `sprites.json` is added
to. So the caller says what DEST holds, and the server's get starts from a copy of it:
`"have": ["Textures/Rock.png", ...]` every file's path from DEST, `"guids": {"Textures/Rock.png.meta": "3f2a..."}`
the guid in each `.meta`, and `"texts": {"sprites.json": "...", "Materials/Rock.mat": "..."}` the text of the
sprite list and of each material (`.mat`, `.tres`) up to 256 KB. Paths are names split by `/`, none starting with
a dot; folders whose names start with a dot, links and `CREDITS.md` are not said. Files in `have` stand empty on
the server; only what the get wrote comes back, so the tar's files and the manifest are those of a get into the
caller's DEST. `sprites.json` in the tar is the whole list, the caller's with this get's added, and replaces the
caller's. This body may be up to 4 MB; the command line says a DEST past that is too full and writes nothing.

What the command said of the files comes first in the tar as `.afk/get.txt`, lines of text: what was made and how
(`made DEST/x.wav  (one channel, ...)`), fitted collision shapes, sizes, `carried over:`, `approximated:` and
`left behind:`. `.afk/assets.tsv` is the manifest of what was got (id, kind, name, pack, engine, DEST, the files
from DEST split by `;`, each with `%`, `;`, tabs and line ends written as `%25`, `%3B`, `%09`, `%0A`, `%0D`, the options, the day; a heading line starts with `#`), for the caller's own manifest:
the command line adds its lines to the game's with the paths from the game's root. `DEST/` stands for the destination; the files' own lines, the credits line and the manifest line are left
to the caller, who knows where they went. A get that said nothing has no
`.afk/get.txt`. It is not a file to write into DEST.

A get that failed part way still answers its tar, of what was written, with `.afk/failed.txt` saying what failed
(the command line says it and exits 2 once the rest is in place). One that wrote nothing is 400.

Up to 8 gets are made and sent at once; a ninth is 429 ("too many gets at once") until one has been sent. Each sends
at most 256 MB, written to the caller as it goes from the files the get wrote, with its exact `Content-Length` said
first: a tar cut short means the get failed. The command line signed in to a server asks again after a 429, waiting
0.2 s and twice as long each time, for about 30 s in all, before it says the error. Who receives it treats it as
untrusted: nothing is written outside the destination and nothing is overwritten without being told to.

## A describer's words

`POST /api/v1/words/NAME` needs `note` and keeps the words of the describer NAME (letters, digits, `-` and `_`,
not `none`; anything else is 400) as `afk describe add` keeps them on the library's machine: one add a describer
at a time, a line an asset, the same id again replaced. The body is `{"words": "0a1b2c3d\twhat: wooden barrel; ...\n..."}`,
the text of the file, up to 4 MB. It answers what the command would have printed and its exit code, 1 when a bad
line was skipped:

    {"code": 0, "out": "stored 9 by qwen-3b (412 in all)\n"}

A search on the server sees them from the next request. The next things to describe come from `/run` with
`describe todo`.

## The command line and agents

`POST /api/v1/run` runs one reading command as the command line would and answers what it printed:

    {"argv": ["find", "tent, fire", "-k", "model", "--sheet"], "rejected": ["614a46bd"]}

    {"code": 0, "out": "# tent: 1 match\n...", "err": "", "sheets": ["/api/v1/sheets/5f0c...png"]}

Only `find`, `show`, `like`, `theme`, `packs`, `sheet`, `pick`, `collider`, `describe`, `version` and `help` run, and no
option that names a file on the server (`-o`, `--godot FILE`, `--credits`); `-n` is at most 200. Of `describe`
only `todo` and `help` run, and `--by NAME` is taken by it alone; `describe add` is 400, as its words come by `/words`. A sheet the command drew is kept ten
minutes at the address in `sheets` (needs `look`); `out` keeps its `sheet:` line with that address in place of
a path, and the command line puts the path of the copy it fetched there.
`rejected` are ids the caller's game turned down. What a sheet showed is remembered for each key, so `pick`
says in one line which picks were on no recent sheet drawn for this caller, and draws them on the set's sheet
with the rest.

On another machine, `afk login http://HOST:2350` reads a token from standard input (not echoed when typed),
checks it with `/me`, and keeps the address and token in `remote` in that machine's afk home, readable by its
owner alone. From then on:

- `find`, `show`, `like`, `theme`, `packs`, `sheet`, `pick` and `collider` go through `/run`, with the game's
  rejected ids sent along. A sheet is fetched into the local sheet folder and its `sheet:` line says that path.
- `get ID... DEST` and `get --set NAME DEST` go through `/get` with every option that shapes the files, and the
  tar is unpacked under DEST alone, keeping what is there unless `--force`; what DEST holds is said with it. `.afk/get.txt` is printed, with
  `DEST/` said as the destination, and `CREDITS.md` is added line by line to DEST's (or `--credits FILE`), never
  written over it; `.afk/assets.tsv` goes into the game's manifest. Ids only. `get --again` reads the game's
  manifest here and asks `/get` for each folder.
- `set` reads and changes the server's sets.
- `describe todo` goes through `/run` and its sheet is fetched like any other; `describe add FILE.tsv|- --by NAME`
  reads the file (or standard input) here and sends it to `/words/NAME`.
- `reject`, `unreject`, `want` and `log` stay with the game's own `.afk` folder.
- `afk where` says the server and the key's name; `afk logout` forgets them.

It speaks `http://` only: a sign-in proxy in front of the server is not afk's to speak to.

`POST /mcp` is the same for agents that speak the Model Context Protocol, and `afk mcp` is that server over
standard input and output (a message a line) for an agent on the same machine as afk: this machine's library,
or the server it is signed in to.

- **Key:** a bearer token with `look`, never a session cookie. An `Origin` of another address is 403.
- **Messages:** one JSON-RPC message a POST (`Content-Type: application/json`; a batch is 400). A notification is
  202 with nothing back; GET is 405, since no stream is offered.
- **Versions:** `2025-06-18` and `2025-11-25` start with `initialize`, which answers the tools capability, the
  server's name and version, and instructions: a short form of the skill's loop. `2026-07-28` has no initialize:
  `server/discover` says the versions, and every message carries `_meta` with
  `io.modelcontextprotocol/protocolVersion` and `io.modelcontextprotocol/clientCapabilities`. Over HTTP it also
  sends `MCP-Protocol-Version`, `Mcp-Method` and, for `tools/call`, `Mcp-Name` (plain or `=?base64?...?=`). A
  header that disagrees with the message is 400 `-32020`; an unknown version is 400 `-32022`.
- **Tools:** `theme`, `packs`, `find`, `show`, `like`, `sheet`, `pick` and `sets`, each run as `/run` runs the
  command. Each takes `rejected`, the ids the game turned down. A tool answers the command's text, then each
  sheet it drew as an `image` block (PNG), and `isError` when the command failed.
- **No files:** no tool hands out files. They are copied with `afk get` on a machine that has the library or is
  signed in to it.

## Looking after it

| Route | Needs | Answers |
|---|---|---|
| `GET /tokens` | run | `{"tokens": [{"name": "mac", "can": ["look", "get"], "made": 1795000000, "used": 1795800000}]}`; never the token |
| `DELETE /tokens/NAME` | run | 204 |
| `GET /status` | run | `{"things": 131204, "indexed": 1795800000, "sources": [{"name": "packs", "things": 98211}], "import": ["the last lines of import.log in afk's home"]}` |

A token is made only by `afk token new` on the server's machine, never over the network.

## The pages

With `--web DIR` the server also answers `GET /` and the files in that folder, and nothing above it. The pages
call the routes on this page and nothing else. Every page is sent with
`Content-Security-Policy: default-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'`:
scripts come from files in the folder, never inline. No answer may be framed or guessed at (`X-Frame-Options: DENY`,
`X-Content-Type-Options: nosniff`).
