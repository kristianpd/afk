# What afk is for

Work on afk is judged against these five steps, in this order. A change that serves none of them is noise.

1. **Bring assets in.** Any folder, any engine's package, free or bought, into one library on disk.
   Nothing is changed in what was brought in; the same file in two packs is known as one.
2. **Hand them out for the engine in use.** Find first; then `get` gives the files the game's engine reads,
   translated from the best source the library holds.
3. **Show, don't list.** One sheet of numbered pictures answers "is this the look" for many candidates at
   once, so the agent does not open assets one by one.
4. **Know what things are, cheaply.** Size, shape, colour, materials, loudness and the like are measured, not
   guessed. A model's words are added where someone chose to pay for them; nothing depends on them.
5. **Answer a theme.** "A suburb", "a pirate tavern", "a damp cellar". The agent turns the theme into the
   things a scene needs; afk's part is to say which packs hold that theme, show their look on one sheet,
   say what each holds, and say which other packs go with them, so that the things are then found inside a
   look instead of across the whole library.

## How a search goes

    theme  ->  which packs, one sheet of their look  ->  yes / no
    things ->  find inside the chosen packs, then the packs that go with them  ->  one sheet  ->  yes / no
    pick   ->  real paths, one sheet of the set; get for the engine

The measure of all of it is the work an agent does to reach a set a person accepts: tool calls, pictures
opened, tokens. Fewer for the same set is better. A search benchmark (`afk score`) guards single questions;
it does not show whether a theme was answered.

## Where each step stands

| Step | State |
|---|---|
| 1 Bring in | Works: folders and engine packages, shared files known as one |
| 2 Hand out | Works for the engine most used here; the other engines are experimental and unopened |
| 3 Show | Works; an effect that cannot be laid out shows the picture it wears, marked as an effect, or a card that says so |
| 4 Know | Measured facts on everything; a model's words on a small part |
| 5 Theme | `afk theme` answers with packs: ranked by their labels and what they hold, rarer words counting more, what each has and holds, which packs go with each, one sheet a row a pack; `find` points to it when only packs have the words. Which packs go together is measured at index time (style tags, triangles, labels, shared files); `find --near PACK` searches inside that look first and marks what is of another |
