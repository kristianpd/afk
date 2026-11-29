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
