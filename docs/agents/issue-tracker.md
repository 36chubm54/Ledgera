# Issue tracker: Claude Docs

Specs and tickets for this repo live in Claude Docs, one document per feature. The repository is
public, so neither goes to GitHub: no issues, no spec files in the repo, no links to the documents
in commits or in these files. Publish something on GitHub only when Maksim asks for it.

## Conventions

- **Spec**: one document per feature, in Russian.
- **Tickets**: a "Задачи" section at the end of the same document, one numbered heading per ticket
  (`### 01. <title>`). Under it a `Status:` line (see `triage-labels.md`), `Blocked by: NN, NN` when
  it waits for others, then the body. A finished ticket gets `Status: done`.
- **Comments** on a ticket: a short dated line under its body.
- **Links** to the documents are kept in the project memory, in the note of the feature.

## When a skill says "publish to the issue tracker"

Create the document with the Claude Docs connector, or add the tickets to the document of the
feature. Save its link in the project memory and give it to Maksim.

## When a skill says "fetch the relevant ticket" or looks for a spec

Find the note of the feature in the project memory, take the link and read the document with the
Claude Docs connector. If the connector or the memory is not available, ask Maksim for the link.
Commit messages do not name specs, so match a commit to its feature by its subject and its ADR.

## Wayfinding operations

Used by `/wayfinder`. The **map** is one document, its **child tickets** are numbered headings in it.

- **Map**: a document with Notes, Decisions so far and Fog.
- **Child ticket**: `### NN. <question>` with a `Type:` line (`research`, `prototype`, `grilling` or
  `task`) and a `Status:` line (`open`, `claimed` or `resolved`).
- **Blocking**: a `Blocked by: NN, NN` line. A ticket is unblocked when all of them are `resolved`.
- **Frontier**: open, unblocked, unclaimed tickets; the first by number wins.
- **Claim**: set `Status: claimed` before any work.
- **Resolve**: write the answer under the ticket, set `Status: resolved`, add one line to
  Decisions so far.
