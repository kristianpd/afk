# Importing on the library's own machine

Unpacking and indexing are thousands of small reads and writes, so they run where the disks are. A container looks in
`_originals/NAME/` every five minutes, unpacks each new `.unitypackage` to `packs/NAME`, and indexes.

## What it needs there

`AFK_ROOT` (default `/Volume1/@afk`) holds:

- `bin/afk`, built on another machine:
  `CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld cargo build --release --target x86_64-unknown-linux-musl`
- `bin/import.sh`, from this folder.
- `home/`, afk's home, owned by the user the container runs as: `sources.tsv` lists the library's sources by their
  paths on that machine, `packs` among them. `import.skip` names the folders of `_originals/` never to unpack, one a
  line.

`LIBRARY` (default `/Volume1/assets`) holds `_originals/` and `packs/`.

## The stack

Paste `compose.yaml` into Portainer (Stacks, Add stack, Web editor) and deploy; or `docker compose up -d`. Set
`LIBRARY`, `AFK_ROOT`, `AFK_USER`, `EVERY` or `SETTLE` as stack variables where the defaults do not fit. The container
has no network, runs as an ordinary user and can write to `packs/` and afk's home only.

Its log says what it unpacked and what failed. A failed package is tried again when its file changes; to try it again
as it is, delete its line from `home/import.failed`.

## The server

`afk serve` (docs/API.md) answers the command line on other machines (`afk login`), agents (`/mcp`) and the
pages in a browser. It is in the same `compose.yaml` as the service `serve`, which is left out unless asked for:

1. Copy the pages (`web/` of this repository) to `AFK_ROOT/web`, and make `AFK_ROOT/home/serve` as
   `AFK_USER` (mode 700) before the first start: a folder Docker makes for it belongs to someone else, and the
   server cannot write there.
2. Make a token for each machine or agent, on the NAS, as `AFK_USER`, with `AFK_HOME=AFK_ROOT/home`:
   `afk token new laptop --can look,get,note`. It is said once. `afk token list` and `afk token drop NAME` look
   after them.
3. Set `AFK_BIND` to the NAS's own address on the home network (the port is published there and nowhere else;
   left unset it is 127.0.0.1, which only the NAS itself reaches),
   and `AFK_HOSTS` to the names it is asked by besides its address (a comma list). `AFK_PORT` is 2350 by default.
   Kept in a `.env` beside `compose.yaml`, they hold for every later `docker compose`; give the NAS a fixed
   address on the router, or the port stays on the old one.
4. Start it: `docker compose --profile serve up -d serve`, or in Portainer add the profile to the stack.

On another machine: `afk login http://ADDRESS:2350`, then the skill works as it does beside the library. The
container runs as an ordinary user with no capabilities. Its root, the library, the binary, the pages and afk's
home are read only. It writes `home/serve/` (tokens, sessions, notes, sets, sheets, pictures and the tiles sheets drew) and
`home/words/`, where a describer signed in to it keeps its words. It speaks plain HTTP: it is for the home network only, and nothing here makes it reachable from outside.

## After a release of afk

Copy the new `bin/afk` (and `bin/import.sh` if it changed) over and restart the stack; the pages to `web/` if they
changed. `afk-serve` opens the new index by itself when the import makes one.
