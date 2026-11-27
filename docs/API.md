# What `afk serve` answers

One server beside the library answers the command line, agents and a browser from the one index. This page is
the agreement between the server and whatever calls it: the routes, and the shape of each answer. A change to a
shape goes in this file in the same commit as the code.

    afk serve [--port 2350] [--bind 127.0.0.1] [--web DIR]

The server speaks plain HTTP/1.1 and never TLS; what faces a wider network is a proxy in front of it. Nothing in
an asset file is run, the library is read only, and the server writes one folder of its own in afk's home
(`serve/`): tokens, sets, tags, what each caller has seen, a picture cache.

## Rules for every route

- Everything is under `/api/v1`. Answers are JSON in UTF-8 unless a route says a picture, a sound or a tar.
- An id is 8 hex digits, the same id the command line prints. A route never takes a path.
- A failure is a status and one plain sentence: `{"error": "no asset a955ac5e"}`. 400 a bad question, 401 no
  key, 403 a key that may not do this (`"needs": "get"` says which ability), 404 nothing of that name,
  413 a body over the limit, 429 too many at once.
- A request is refused past 16 KB of headers or 1 MB of body, and dropped after 30 s of silence.
- Times are seconds since 1970. Sizes are metres, width height depth. Lengths of sounds and animations are
  milliseconds.
- Pictures carry an `ETag` and `Cache-Control: private, max-age=86400`; an id's picture changes only when the
  asset's facts do.

## Keys and abilities

A caller shows one of two keys.

- **A token afk made.** `Authorization: Bearer afk_...`. Made on the server's machine with
  `afk token new NAME --can look,get,note`, printed once, kept there only as a line in `serve/tokens.tsv`.
- **A browser session.** `POST /api/v1/session` with `{"token": "afk_..."}` answers 204 and sets a cookie
  (`HttpOnly`, `SameSite=Strict`); `DELETE /api/v1/session` ends it. A request that changes anything and comes
  by cookie must carry the header `X-Afk: 1`, which a page of another site cannot send.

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
| `GET /things/ID/picture?side=320&on=dark` | look | a PNG, `side` 48 to 1024, `on` `dark`, `light` or `check`; `&person=1` draws a 1.8 m person beside a model |
| `GET /things/ID/sound` | look | a WAV to listen to: one channel, 22 kHz, at most 30 s |
| `PUT /things/ID/tags` | note | body `{"tags": ["getaway car"]}` replaces the person's tags; answers the long form |
| `PUT /things/ID/called` | note | body `{"name": "hammer"}`, or `""` to take it back |
| `PUT /things/ID/hidden` | note | body `{"hidden": true}`: out of every search until taken back |

A tag is at most 40 letters and a thing holds at most 20. Tags and `called` are searched like names.

## Finding

`GET /api/v1/find?q=tent,fire&kind=model&n=12`

| Parameter | Means |
|---|---|
| `q` | questions between commas, as on the command line |
| `kind` | one kind or several between commas |
| `size` | longest side in metres, `1..4` |
| `tris` | triangles, `..10000` |
| `pack` | only inside this pack |
| `near` | this pack's things first, then the packs that go with it |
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

`none` is a role left empty on purpose. `odd` and `lacking` are what `afk pick` says about a set. A thing that
has left the library stays in its role with `"gone": true` in place of its facts.

| Route | Needs | Does |
|---|---|---|
| `PUT /sets/NAME/roles/ROLE` | note | body `{"id": "a955ac5d"}`, `{"none": true}` or `{}` for a role still to fill; an optional `"note"`. Makes the set if there is none. Answers the set |
| `DELETE /sets/NAME/roles/ROLE` | note | takes the role out; answers the set |
| `DELETE /sets/NAME` | note | 204 |
| `GET /sets/NAME/sheet?to_scale=1&on=dark` | look | one PNG of the set, a number a role in the set's order |

## The files

`POST /api/v1/get` with `{"ids": ["b5c46cc9"], "for": "godot"}` or `{"set": "roadside-camp", "for": "godot"}`
needs `get` and answers a tar (`application/x-tar`) of what `afk get` would have written into a folder: the
files, what they need, and `CREDITS.md`. `for` is `godot`, `unity`, `unreal`, or left out for the files as they
are. Who receives it treats it as untrusted: nothing is written outside the destination and nothing is
overwritten without being told to.

## The command line and agents

`POST /api/v1/run` runs one reading command as the command line would and answers what it printed:

    {"argv": ["find", "tent, fire", "-k", "model", "--sheet"], "rejected": ["614a46bd"]}

    {"code": 0, "out": "# tent: 1 match\n...", "err": "", "sheets": ["/api/v1/sheets/5f0c...png"]}

Only `find`, `show`, `like`, `theme`, `packs`, `sheet`, `pick`, `collider`, `version` and `help` run, and no
option that names a file on the server (`-o`, `--godot FILE`, `--credits`). A sheet the command drew is kept ten
minutes at the address in `sheets` (needs `look`); `out` has no `sheet:` line, the caller writes its own.
`rejected` are ids the caller's game turned down. What a sheet showed is remembered for each key, so `pick`
refuses what this caller has not seen.

`POST /mcp` is the same for agents that speak the Model Context Protocol: one tool a reading command and one for
sets, each answering the command's text and its sheet as a picture. `afk mcp` is that server over standard
input and output, for an agent on the same machine as a signed-in afk.

## Looking after it

| Route | Needs | Answers |
|---|---|---|
| `GET /tokens` | run | `{"tokens": [{"name": "mac", "can": ["look", "get"], "made": 1795000000, "used": 1795800000}]}`; never the token |
| `DELETE /tokens/NAME` | run | 204 |
| `GET /status` | run | `{"things": 131204, "indexed": 1795800000, "sources": [{"name": "packs", "things": 98211}], "import": ["last lines of the import log"]}` |

A token is made only by `afk token new` on the server's machine, never over the network.

## The pages

With `--web DIR` the server also answers `GET /` and the files in that folder, and nothing above it. The pages
call the routes on this page and nothing else.
