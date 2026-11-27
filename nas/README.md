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

## After a release of afk

Copy the new `bin/afk` (and `bin/import.sh` if it changed) over and restart the stack.
