# Working on afk

- Generic: no game, vendor or pack is named in this repo, and no list of their contents. Engines only as file formats.
- No assets in the repo. Tests write their own files (`tests/fixture`).
- Two dependencies (`miniz_oxide`, `ruzstd`). A third needs a very good reason.
- Files are untrusted: readers return an error on damage, never panic, never run anything, never allocate by an unchecked length.
- Libraries are read only. `get` never overwrites without `--force` and never writes outside its destination.
- `cargo test` before every commit. Break the code to see a new test fail.
- A search stays under 50 ms at two million assets (`afk rebuild` makes index.bin from a made-up index.tsv).
- Output is for agents: short lines, ids that survive a re-index, a plain "no good match".
