# ADR 0016: Tags may share a color

## Status

Accepted. Departs from the Python contract, where a color belongs to one tag.

## Context

The palette has 32 colors and each could belong to one tag only. With many tags there was little
to choose from, and after 32 a new tag stayed without a color. The engine refused a taken color,
and gave another one to one of the tags whenever it found a repeat: on opening the ledger, on
saving an operation and on import.

## Decision

- A color a person chooses is stored as chosen, whichever tags have it. The colors of the other
  tags do not change. A color outside the palette is still refused.
- A tag nobody chose a color for takes the first color of the palette that no tag has, or none
  when all 32 are taken. So a repeat is always somebody's choice.
- `normalize_tag_colors` only replaces colors that are not in the palette. It leaves repeats alone.
- The color window shows the palette in its own order, then "no color", and says nothing about other
  tags. It first named the tags that have a color; that confused more than it helped.

## Consequences

- The schema and the sync protocol stay as they were: neither required a color to be unique.
- An earlier version accepts a repeat from sync, but gives one of the two tags another color when
  it starts or saves an operation, and that change syncs back. Operations and tags are not affected.
  The versions for the phone and the desktop therefore come out together, and their notes ask to
  update every device. The app does not check the versions of the group.
- Repeats that sync makes by accident, when two devices offline give the same first free color to
  new tags, now stay until a person changes one.
