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

## Links between records

An operation leads to its debt and a debt payment to its operation; a mandatory payment leads to its
template and a template to its payments (`storage/src/record_links.rs`).

- The ends of a link are named by a **key**: the uuid, or `#` and the local id in a ledger that never
  synced, where rows have no uuid. The engine puts the key next to each row it lists, and the
  tab a link opens looks the key up in what it has just read. A key without a uuid is good for
  following a link at once; to keep it, see "Back to the row".
- A payment is linked with a template only by a row of `mandatory_decisions`: the decision recorded
  when it was confirmed, or the row that "Add to records" writes for a payment added by hand.
- Payments from before links existed are linked once, when the ledger is opened, and again after a
  restored JSON copy or an import of templates. A payment copies the category, note and currency of
  its template, and none of them can be edited, so when one template has them it is the one. When
  several do, the period and the amount decide; otherwise there is no link, and the list of a
  template's payments says that earlier ones may be missing.
- The row of such a payment, or of one added by hand, has `manual:` and a name of its own in
  `planned_date`. It decides nothing: whether the payment stands for a planned date is still found
  from the record, as before.
  Rows of two devices never meet as one, so sync never takes such a payment for a second copy.
  Builds that do not know these rows sync them, but there a payment added by hand no longer stands
  for its planned date, and the auto-payment is offered again. Update every device.
- The template condition of the record filter holds the id of one of its decisions, not of the
  template: decisions are never renumbered. All payments of the same template match.
- What a link leads to may be gone by then. The tab opens, nothing is selected and nothing is
  reported; another row is never selected instead.
- An operation that the journal already lists is shown without reading the journal again, provided the
  journal is as new as the ledger.

## Back to the row

A place that was left also remembers how far its list was scrolled and a row: in the journal the
operation whose link was followed (the journal has no lasting selection), in Debts, Budget and
Mandatory the marked one. Back and Forward scroll there and flash or mark the row. A tab opened
from the sidebar starts from the top.

- Giving every ledger uuids would have changed the file of people who never sync. Instead the
  engine keeps every renumbering of this process in memory (`storage/src/id_moves.rs`), next to the
  ledger revision. A row is remembered as its key and the revision it was read at, and
  `current_row_key` says which key it has now, or that it is gone.
- The write unit reports the renumbering, so an operation cannot forget it. A body that puts other
  rows under the ids of whole tables (an import, a restore) has to call `replaces_tables`; after
  that no earlier local id is followed.
- A change made by another program is not in that memory. So in a ledger without uuids the row found
  must also look the same (date, amount, wallet, note; the name of a debt), or it is not marked. The
  price: a row whose own text was edited after it was left is not marked either.
- The whole journal is kept while a filter is on, and shown again without reading it if the ledger
  revision and the day are the same. It costs memory only while a filter is on: about 47 MB
  for 55,000 operations. Refresh drops it.
