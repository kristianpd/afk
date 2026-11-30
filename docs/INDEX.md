# How the index works

Read this before changing how files are grouped or read (`src/index.rs`, `src/facts/`), or working on a copy of a home.

## The home

`$AFK_HOME`, else `~/.afk`. **It may be a link**: `cp -R` of a link makes another link to the same folder, and an
index run on that "copy" rewrites the real one.

| File | Holds | Made by |
|---|---|---|
| `sources.tsv` | the folders to index: name, `game` or `library`, path | `add`, `remove` |
| `facts.tsv` | what was read from each file, keyed `SOURCE/path` with its size and time | `index` |
| `sums.tsv` | content sums of files that could be copies of each other | `index` |
| `index.tsv` | one asset a line, every column of `Rec::HEAD` | `index` |
| `index.bin` | the word index every search reads | `index`, `rebuild` |
| `packs.tsv`, `styles.tsv` | each pack's summary and measured style | `index`, `rebuild` |
| `labels.tsv`, `synonyms.txt` | what the user said: pack words, own synonyms | the user |
| `words/NAME.tsv` | a describer's lines, **by asset id**; every file here is searched | `describe` |
| `seen.tsv` | what searches have shown | `find` |
| `cache/` | tiles sheets drew and small copies of the pictures models wear, by their files' size and time and afk's own binary; safe to delete (`serve/cache/` for the server) | `sheet`, `find` |

`facts.tsv` and `sums.tsv` are the slow part (every file opened). The rest is made from them in seconds to minutes.
`rebuild` makes `index.bin` and `packs.tsv` from `index.tsv` alone, opening no asset.

## What `afk index` does

1. Lists every file of every source, in path order. Left out: folders starting `.`, `#` or `@`, or `_` at a source's
   top, engine caches, folders holding `.gdignore` or `.afkignore`, and what a `.gitignore` names.
2. Groups files into assets: pack, kind, name (and folder, for all but models and effects). One model's FBX, prefab and
   collision file are one asset; files of one format and name in two folders that differ in size are two models.
3. Writes `index.tsv` at once, so names can be searched before anything is measured.
4. Reads each file that is new, changed in size or time, or **stale**. Stopping loses nothing.
5. Sums files that share a size, writes the index again, and drops facts of files that are gone.

## An asset is not a file, and not one pack's

- The same file shipped in several packs is **one** asset. `pack` names the first in order, `also_in` the others, and
  `paths` lists the files of all of them. A path as `:SOURCE/path` lies in another source than the asset's.
- To cut a smaller index (a test, a benchmark), keep every asset with a file in a chosen pack, by `paths`. Keeping
  by `pack` alone silently drops the shared ones: the floors, ceilings and interface pieces many packs ship.
- The id is made of source, first pack, kind, folder and name (for models and effects, the folder only where it
  tells two apart). Renaming a source changes
  every id in it.
- A pack added earlier in the order than the first pack of a shared asset takes it over, and its id changes. It still
  answers to the ids it would have under each of its other packs (`also_ids`), so an id saved before, a describer's
  line and a gold answer hold. They are worked out from the files alone, with no history: two machines agree. What
  they cannot cover is a pack taken away: an id made from it goes with it.
- The id is 32 bits, so a very large library has a few pairs of assets that would make one id (two pairs at 130,000).
  Neither is called by it: each gets another, and asked for the shared one afk lists both and hands out neither. An
  asset can lose its id this way when a later pack collides with it; the old one then lists the two of them.
- Look an id up as afk does (`Index::by_id`): among the assets' own first, then among the other ids. A shared file
  gives an asset dozens of other ids, so one of them does come to equal another asset's own; the own one wins.

## What gets read again

A file's facts are kept while its size and time hold, errors included. A reader that now says something else must say
so: raise its extension in `ver()` (`src/facts/mod.rs`), and where only some files read differently, narrow `stale()`
to them. Forgetting leaves old measurements in every home that has them, with nothing to show it. This holds for a fix
that only changes numbers, and for a change in one reader that another leans on (a prefab takes its meshes from an FBX).

A changed layout of `index.bin` raises `MAGIC`; searches then say to run `afk index`.

## Before a change reaches a real home

```
cargo build --release
python3 -I tools/trial.py target/release/afk DIR
```

It copies the home into `DIR` (real files, whatever links led there), indexes the copy with the new build, and says
which ids no longer name their asset, which assets lost a size, triangles or colliders, which describer lines now name nothing, and
which files read differently although nothing would read them again. Explain every line it prints before shipping.
It only sees what the library holds, and only samples the unchanged files (`--sample`, 600). It indexes twice: about
ten minutes for 130,000 assets on a network share.

## Two machines

The library's machine unpacks and indexes (`nas/README.md`); another machine searches its own home. Give it the new
`facts.tsv` and `sums.tsv` before its `afk index`, or it measures the new files again over the network. Both run the
same readers: after a release that changes them, update both.

## New kinds of files

A reader returns an error for what it cannot read, never a guess; a model left without a size is flagged `unmeasured`
or `nosize` (the `flags` column). A new pack can look indexed while its format, folder layout or material style is one nothing reads. After
adding packs, count the flagged models per pack and convert a few of each for an engine (`afk get --for godot`) before
calling them in.
