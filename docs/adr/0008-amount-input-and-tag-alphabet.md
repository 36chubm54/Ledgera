# ADR 0008: Region-independent amount input and Kazakh letters in tags

## Status

Accepted

## Context

The Kotlin client normalizes typed amounts before they reach Rust. The previous rule depended on
the selected region: in period-decimal regions (US, GB) a comma followed by three digits was read
as thousands grouping (`1,000` → 1000), elsewhere as a decimal comma (`1,000` → 1.00). A
period was never treated as grouping, so in regions that group with a period (DE, IT, TR) `1.000`
was stored as 1.00. The same keystrokes therefore meant amounts 1000x apart depending on a
setting the user rarely looks at, and the failure was silent.

Tag names kept only ASCII letters, digits and `А..я`. That dropped `Ё/ё` and the Kazakh letters
`Ә Ғ Қ Ң Ө Ұ Ү Һ І`, so `қаржы` was stored as `аржы` even though Kazakh is a supported UI language.

## Decision

**Amounts.** One input standard in every region, applied by `MoneyValidation.normalizeDecimalText`
(also used for rates and percentages):

- spaces, no-break spaces and apostrophes are grouping noise and are removed;
- a comma is always a decimal separator and is rewritten to the engine's `.`;
- no other character groups thousands. A value that ends up with more than one `.`
  (`1,234.5`, `1.234,5`, `1,234,567`) is rejected by the validators instead of guessed.

Display formatting is unchanged: the region still decides whether `,` or `.` is shown, and both
are read back correctly. The frozen Python UI keeps its own heuristic; Kotlin is the input
boundary for v3.

**Tags.** The tag alphabet is ASCII letters and digits, `А..я`, `Ё/ё`, and
`Ә ә Ғ ғ Қ қ Ң ң Ө ө Ұ ұ Ү ү Һ һ І і`. The rule lives in three places that must stay identical:
Rust `normalize_tag_name` (storage), Kotlin `TagValidation`, and Python `utils/records/tags.py`.
Python is updated despite the freeze because the production UI shares the database: a side that
strips these letters would rewrite tags created by another.

## Consequences

`1,000` now means 1.00 in every region, including US. Users who type thousands separators must
use spaces (`1 000`); mixed separators produce a validation error rather than a wrong amount.
Existing tags are not migrated: letters that were stripped before cannot be recovered, and tags
stored after this change keep them.
