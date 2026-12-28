# ADR 0009: The engine owns business rules and money calculations

## Status

Accepted

## Context

Several rules lived twice: once in the Rust engine and once in the Kotlin UI. The risky case
was money. When a mandatory template was created in a foreign currency, the Mandatory screen
picked the rate from its own copy of the rate table (manual rates only, not fetched snapshots)
and computed the base amount with `Double` and `%.2f`. Storage then saved that amount as it
was. Records and currency transfers already left this to the engine. The custom currency
provider form had its own `valid` expression, which disagreed with the engine
(`validate_provider_definition`): it did not know about private addresses or the 128-character
name limit, and it kept Save disabled without saying why.

## Decision

- Rules and calculations that decide what is stored belong to the Rust engine. The UI gets
  their results through an engine call that answers for a draft without saving it, as
  `quote_currency_transfer` already did:
  - `quote_mandatory_template` returns the rate and base amount for a new template. On create,
    storage resolves both itself; the UI no longer sends a rate or a base amount.
  - `check_currency_provider_definition` returns every problem with a custom provider form.
    Saving rejects the same problems.
- Kotlin keeps only immediate input checks: required fields, the syntax of dates and amounts
  (ADR 0008), and helpers that fill fields in, such as the provider slug made from its name.
  Where such a check repeats an engine rule, it uses the engine's message text, so both
  read the same in every language.
- The engine refuses with an English phrase, and the app translates the phrase; there are no
  error codes for that. `EngineRefusalsTest` reads the phrases from the engine's sources: each
  has a translation or is listed in `engine-internal-refusals.tsv`, for the ones a person cannot
  meet by using the program or can do nothing about.
- The first line of a refusal is for the person. A technical cause goes on the lines below it
  (`storage/src/refusal.rs`). The app shows the cause, or the whole text of an unknown failure,
  only under "Details", where it can be copied. It is not written to a log: it may hold amounts
  and names.
- The engine stays the last word. A Kotlin check may reject early, but it never accepts
  anything the engine would refuse, and it never computes a stored value.

## Consequences

- A new rule is written once, in Rust, and tested there. ViewModel tests check how a screen
  uses the engine's answer, not a copy of the rule.
- Forms that depend on a rule make an engine call while the user types. These calls go
  through `LatestLoad`, so a slow answer never overwrites a newer one.
- Templates created before this change keep the base amount Kotlin computed; historical
  amounts are not recalculated.
- Future reviews should not propose removing the remaining Kotlin input checks: they are
  there for immediate feedback, by this decision.
