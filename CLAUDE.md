# Working on afk

- Generic: no game, vendor or pack is named in this repo, and no list of their contents. Engines only as file formats.
- No assets in the repo. Tests write their own files (`tests/fixture`).
- Two dependencies (`miniz_oxide`, `ruzstd`). A third needs a very good reason.
- Files are untrusted: readers return an error on damage, never panic, never run anything, never allocate by an unchecked length.
- Libraries are read only. `get` never overwrites without `--force` and never writes outside its destination.
- `cargo test` before every commit. Break the code to see a new test fail.
- A search stays under 50 ms at two million assets (`afk rebuild` makes index.bin from a made-up index.tsv).
- Output is for agents: short lines, ids that survive a re-index, a plain "no good match".
- Read `docs/INDEX.md` before changing how files are grouped or read, or working on a copy of a home. A change to
  either is tried first with `python3 -I tools/trial.py target/release/afk DIR`.

# How we work

- One worktree per change, under `.claude/worktrees/NAME`, on a named branch cut from `origin/main`. Push before the session ends.
- Test with `env -u AFK_WORDS cargo test --release` (a describer's words in the environment change some answers). Undo a break-check by editing it back, never with `git checkout` or a stash.
- Commits carry no attribution lines. The repo stays private.
- Shipping a change: `git merge --ff-only` into `main`, push, `cargo install --path .`, copy `skill/afk/SKILL.md` to `~/.claude/skills/afk/SKILL.md`, `afk index`, copy the new binary (and `nas/import.sh`) to the library's machine and restart its stack (`nas/README.md`), then remove the worktree and branch.
- The library is the asset share (`/Volumes/assets`). Vendor downloads (`.zip`, `.unitypackage`, Unreal packs) are never changed or removed; everything else on it may be rebuilt or replaced. The index lives on the machine that searches (`~/.afk`), not on the share: every search reads `index.bin`.
- A change to ranking is checked against the find trial before it merges, and its score is said in the commit.
- Python that reads library files runs with `python3 -I`.
- No paid describing or labelling without the owner's yes, and never a describe pass over the whole library.
