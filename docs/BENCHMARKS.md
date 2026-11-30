# Benchmarks

The aim is 50 ms for a search at two million assets on a laptop ([AGENTS.md](../AGENTS.md), rule 6). It is not yet held for words in more than about one name in fifty, nor for `-p` and `--near`, and there is no bench tool in `tools/` yet, so no number here claims the bar is met. A small home server takes about twice as long as a laptop.

Libraries: a commercial library of about 170 low-poly packs (~100k assets), and a test library of
18 packs (34k assets).

| | |
|---|---|
| `find`, 102k assets, no descriptions | 9-13 ms warm |
| `find`, 100k assets described | 15-23 ms warm |
| storing 100k descriptions | 2 s |
| indexing the 34k-asset test library, facts cached | 16 s |

**Describing.** 36 mixed assets described, then scored by a blind judge (out of 180) and counted for
invented details:

| Describer | Score | Invented |
|---|---|---|
| Claude Sonnet, sheets of 9 | 179 | 0 |
| Claude Sonnet, one sheet of 36 | 178 | 1 |
| Claude Opus, one sheet of 36 | 177 | 1 |
| Claude Sonnet, one picture per call | 175 | 1 |
| Claude Haiku | 162-166 | 4-5 |

Sheets lose nothing and take about ten times fewer calls (4 calls against 39).
Sonnet is the sweet spot: Opus is no better for the same cost, and Haiku invents details. These are
examples of one family's sizes; afk works the same with any model that can read a picture.

**Describing with a model of your own.** 500 assets of the commercial library (the right answers to the find trial's
questions first, the rest at random) were described by local vision models with `tools/describe/describe.py`,
sheets of 9, on a laptop (Apple M3 Pro, 36 GB) through Ollama, and by Claude Sonnet for comparison. Each was then
scored with `afk score` on the same index: hit@5 is how often a right answer is in the first five, recall@10 how
many of the right answers are in the first ten. Objects are 96 questions for one thing; themes are 34 questions for
a setting, with many answers not yet judged, so they read low for every row.

| Words | Time an asset | Objects hit@5 | Objects recall@10 | Themes hit@5 | Themes recall@10 |
|---|---|---|---|---|---|
| none | | 83.3% | 64.4% | 52.9% | 19.5% |
| Qwen2.5-VL 3B | 1.2 s | 86.5% | 67.1% | 55.9% | 22.1% |
| Qwen2.5-VL 7B | 2.6 s | 86.5% | 69.2% | 55.9% | 22.4% |
| Gemma 3 12B | 3.9 s | 86.5% | 69.3% | 55.9% | 23.0% |
| Claude Sonnet | | 91.7% | 74.3% | 61.8% | 25.7% |

A local model closes about 40% of the gap between no words and Sonnet's, and a bigger one barely more: the 3B is the
one to run. Qwen2.5-VL 32B needs 29 GB, spilled onto the processor and took 20 to 100 s an asset, and was stopped.
One question is 1% of the object score, so rows a point apart are level. Time includes drawing each sheet.

What the prompt taught, each seen in a run before it was changed:

- Given file names, a model copies them (44% of lines); it is given only each tile's pack.
- Given an example line, it copies it; the examples are things no game library holds (a garden hose, a traffic cone).
- Given a list of styles, it puts the first on most things ("medieval fantasy" on 70%); it is told to take the
  style from the pack's name and the picture.
- `use:` is decided by the size printed on the tile (over 4 m a building, under 0.5 m a small prop), though small
  models still miss it at times.
- `also:` asks for one or two places a thing belongs (cellar, tavern, street), which is what theme questions ask.

**Picking.** An agent (Claude Sonnet) was given six broad game ideas and asked to pick a set of assets for each,
with one of three setups, from a library of 21 packs (about 34,000 assets). The descriptions, also Sonnet's, reached
about nine models in ten and three interface pieces in four, and no sounds or animations. Graded blind by Claude
Opus: coverage of what the idea needs, quality of the picks, whether the set keeps one look (0-2), and tool calls
(at most 40):

| Setup | Coverage | Pick quality | One look | Calls |
|---|---|---|---|---|
| plain file tools | 93% | 95% | 1.7 | 24 |
| afk, no descriptions | 94% | 95% | 1.5 | 30 |
| afk, described | 94% | 96% | 1.7 | 26 |

**The three setups came out level.** The plain-file picks, made in an earlier run and graded again here, scored
96% coverage and 1.8 for one look the first time, so differences this small are within the grader's own spread.
Descriptions saved afk 2 to 8 calls on every idea and did not measurably change how good the picks were. A run
took about as many tokens either way (about 95,000 with afk, 100,000 with file tools). This is six ideas in a
small, clearly named library, which suits file tools; a larger library was not tried.
