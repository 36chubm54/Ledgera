# ADR 0017: A goal may name its money

## Status

Accepted. Departs from the Python contract, where a goal always counts all the money in its currency.

## Context

Every goal counted all the wallets and active assets in its currency, so two goals in one currency
showed the same sum, and nothing said where the figure came from. A goal could not be edited either.

## Decision

- A person may mark wallets and assets for a goal. The goal then counts those and nothing else;
  another currency is converted at the current rate, as the net worth is.
- A goal with nothing marked counts as before. Existing goals do not change.
- The same wallet may be marked for several goals. The form says so and does not forbid it.
- The choice is in `goal_sources (goal_id, wallet_id, asset_id)`, made by the engine and not by the
  shared `db/schema.sql`. A row with neither id says that somebody has chosen: when the chosen
  wallets are deleted, the goal counts nothing instead of silently counting everything again.
  Editing such a goal keeps that, until the person marks something else.
- Backups carry the table as a section of its own. A copy without the section is read as before.
- In sync the rows travel inside the goal. A row is sent with the lowest payload version that can
  tell all of it: a goal with marked money is version 2, everything else stays at version 1.

## Consequences

- An earlier build cannot read version 2. It stops exchanging and asks for an update, but only once
  somebody marks money for a goal. The phone and the desktop versions therefore come out together,
  and their notes ask to update every device.
- An edit of a goal by an earlier build leaves its marked money as it was.
