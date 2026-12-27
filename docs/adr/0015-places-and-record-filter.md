# ADR 0015: A figure carries its record filter, and history remembers places

## Status

Accepted

## Context

A sum in Analytics or Budget could not be checked: the person had to repeat its period,
category and type by hand, and still got another sum, because each screen has conditions of its
own. Analytics leaves transfers out, a budget may leave mandatory payments out and matches tags
in any letter case, a month at the edge of the period is cut by it.

Back and Forward remembered only the section. After going from a figure to its operations, Back
would have left the journal with a filter the person never chose.

## Decision

- Which records count is written once, in Rust: `RecordFilterPayload` and its `predicate`
  (`storage/src/record_filter.rs`). The journal list and its totals use it, and so do the tests of
  every figure.
- The engine sends the filter together with the figure. Kotlin passes it on and never puts one
  together from what is on the screen.
- A figure whose records no filter can repeat has no filter, and so is not a link: "Other" as a
  whole, a sum at current rates, several tags at once, a zero. Averages, the savings rate and net
  worth are not sums of records at all.
- A **place** is a section and, for the journal, its filter. `LedgerNavigation`
  (`shell/LedgerNavigation.kt`) belongs to the open ledger and is the only way to go to one.
  Going to a figure's records replaces the filter and unmarks the rows of selective delete.
- A step of the history is a change of place. Editing the filter changes the current place and adds
  no step. At most 50 steps are kept.
- Leaving a place by a link remembers the filter it replaced, so Back gives it back.
- The history and the filter are in memory only. Another ledger starts without them, and they are
  not logged: a filter names categories and tags.

## Consequences

- A new figure that should be a link gets its filter in the engine, and a line in
  `every_analytics_figure_opens_the_records_it_adds_up` or its budget counterpart, which compare
  the sum of the list with the figure.
- A new condition of any figure is a field of the record filter first; the journal then shows it as a
  chip that can be removed.
- Back to the selected row will extend the place. It needs a name for the row that outlives
  renumbering in every ledger, and a ledger that never synced has none yet (see below).

## Links between records

An operation leads to its debt and a debt payment to its operation; a mandatory payment leads to its
template and a template to its payments (`storage/src/record_links.rs`).

- The ends of a link are named by a **key**: the uuid, or `#` and the local id in a ledger that never
  synced, where rows have no uuid. The engine puts the key next to each row it lists, and the
  tab a link opens looks the key up in what it has just read. A key without a uuid is good for
  following a link at once, not for keeping: local ids are renumbered.
- A payment is linked with a template only by the decision recorded when it was confirmed
  (`mandatory_decisions`). Date and amount are never used to guess, so payments booked before that
  have no link, and the list of a template's payments says so.
- The template condition of the record filter holds the id of one of its decisions, not of the
  template: decisions are never renumbered. All payments of the same template match.
- What a link leads to may be gone by then. The tab opens, nothing is selected and nothing is
  reported; another row is never selected instead.
- An operation that the journal already lists is shown without reading the journal again, provided the
  journal is as new as the ledger.
