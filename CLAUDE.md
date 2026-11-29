@AGENTS.md

# How we work

- One worktree per change, under `.claude/worktrees/NAME`, on a named branch cut from `origin/main`. Push before the session ends.
- Test with `env -u AFK_WORDS cargo test --release` (a describer's words in the environment change some answers). Undo a break-check by editing it back, never with `git checkout` or a stash.
- Commits carry no attribution lines. The repo is public: nothing about the owner's own games, library or network goes in it, and commits use the GitHub noreply address.
- Shipping a change: `git merge --ff-only` into `main`, push, `cargo install --path .`, copy `skill/afk/SKILL.md` to `~/.claude/skills/afk/SKILL.md`, `afk index`, copy the new binary (and `nas/import.sh`) to the library's machine and restart its stack (`nas/README.md`), then remove the worktree and branch.
- The library is the asset share (`/Volumes/assets`). Vendor downloads (`.zip`, `.unitypackage`, Unreal packs) are never changed or removed; everything else on it may be rebuilt or replaced. The index lives on the machine that searches (`~/.afk`), not on the share: every search reads `index.bin`.
- A change to ranking is checked against the find trial before it merges, and its score is said in the commit.
- Python that reads library files runs with `python3 -I`.
- No paid describing or labelling without the owner's yes, and never a describe pass over the whole library.
