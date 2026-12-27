//! Where rows went when their local ids were renumbered.
//!
//! In a ledger that never synced a row has no uuid, so its key holds the local id (see
//! `record_links`). To find the row again after other rows were deleted or changed their dates,
//! the write unit keeps every renumbering of this process next to the ledger revision. Nothing
//! is stored: another process, and a change made by another program, know nothing of it.

use std::collections::HashMap;

use crate::ledger_revision::with_moves;
use crate::write_unit::IdSequence;

/// Older renumberings are dropped; a key from before them is then not found.
const MAX_MOVES: usize = 500;

/// A row that a [`key`](crate::RecordLinks::key) can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyedRow {
    Record,
    Debt,
    MandatoryTemplate,
    /// Budgets are never renumbered, only replaced by a restore.
    Budget,
}

impl KeyedRow {
    fn sequence(self) -> Option<IdSequence> {
        match self {
            Self::Record => Some(IdSequence::Records),
            Self::Debt => Some(IdSequence::Debts),
            Self::MandatoryTemplate => Some(IdSequence::MandatoryTemplates),
            Self::Budget => None,
        }
    }
}

/// Neighbouring rows that kept their distance: `len` ids from `old` are now `len` from `new`.
/// One deleted row of a long journal takes two of these instead of a map of every id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Run {
    old: i64,
    new: i64,
    len: i64,
}

#[derive(Debug)]
pub(crate) enum IdMove {
    /// Every row that was left is in one of the runs; an id outside them was deleted.
    Renumbered(IdSequence, Vec<Run>),
    /// Whole tables were replaced: an id from before says nothing about the rows of now.
    Replaced,
}

impl IdMove {
    pub(crate) fn renumbered(sequence: IdSequence, map: &HashMap<i64, i64>) -> Self {
        let mut ids: Vec<(i64, i64)> = map.iter().map(|(old, new)| (*old, *new)).collect();
        ids.sort_unstable();
        let mut runs: Vec<Run> = Vec::new();
        for (old, new) in ids {
            match runs.last_mut() {
                Some(run) if run.old + run.len == old && run.new + run.len == new => run.len += 1,
                _ => runs.push(Run { old, new, len: 1 }),
            }
        }
        Self::Renumbered(sequence, runs)
    }

    fn follow(&self, sequence: Option<IdSequence>, id: i64) -> Option<i64> {
        match self {
            Self::Replaced => None,
            Self::Renumbered(moved, runs) if Some(*moved) == sequence => {
                let run = runs[..runs.partition_point(|run| run.old <= id)].last()?;
                (id < run.old + run.len).then(|| run.new + id - run.old)
            }
            Self::Renumbered(..) => Some(id),
        }
    }
}

/// The moves of one ledger, oldest first, each with the revision it made.
#[derive(Debug, Default)]
pub(crate) struct IdMoves {
    moves: Vec<(i64, IdMove)>,
    /// Moves up to this revision are no longer known.
    dropped: Option<i64>,
}

impl IdMoves {
    pub(crate) fn push(&mut self, revision: i64, moves: Vec<IdMove>) {
        self.moves.extend(moves.into_iter().map(|step| (revision, step)));
        if self.moves.len() > MAX_MOVES {
            let extra = self.moves.len() - MAX_MOVES;
            self.dropped = self.moves.drain(..extra).next_back().map(|(revision, _)| revision);
        }
    }

    fn follow(&self, row: KeyedRow, id: i64, since: i64) -> Option<i64> {
        if self.dropped.is_some_and(|dropped| since < dropped) {
            return None;
        }
        self.moves
            .iter()
            .filter(|(revision, _)| *revision > since)
            .try_fold(id, |id, (_, step)| step.follow(row.sequence(), id))
    }
}

/// The key that the row named `key` at ledger revision `since` has now; `None` when the row was
/// deleted, or when it can no longer be told.
pub fn current_row_key(db_path: &str, row: KeyedRow, key: &str, since: i64) -> Option<String> {
    let Some(id) = key.strip_prefix('#') else {
        return Some(key.to_owned());
    };
    let id = id.parse().ok()?;
    with_moves(db_path, |moves| moves.follow(row, id, since)).map(|id| format!("#{id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(map: &[(i64, i64)]) -> IdMove {
        IdMove::renumbered(IdSequence::Records, &map.iter().copied().collect())
    }

    #[test]
    fn a_row_is_followed_through_every_renumbering() {
        let mut moves = IdMoves::default();
        // Row 2 of 5 is deleted, then row 4 (now 3) moves to the front.
        moves.push(1, vec![moved(&[(1, 1), (3, 2), (4, 3), (5, 4)])]);
        moves.push(2, vec![moved(&[(1, 2), (2, 3), (3, 1), (4, 4)])]);
        let at = |id, since| moves.follow(KeyedRow::Record, id, since);
        assert_eq!([1, 2, 3, 4, 5].map(|id| at(id, 0)), [Some(2), None, Some(3), Some(1), Some(4)]);
        assert_eq!(at(3, 1), Some(1), "read after the first renumbering");
        assert_eq!(at(3, 2), Some(3), "read after both");
        assert_eq!(moves.follow(KeyedRow::Debt, 2, 0), Some(2), "other tables did not move");
    }

    #[test]
    fn nothing_is_followed_through_a_replaced_table() {
        let mut moves = IdMoves::default();
        moves.push(1, vec![IdMove::Replaced]);
        assert_eq!(moves.follow(KeyedRow::Budget, 1, 0), None);
        assert_eq!(moves.follow(KeyedRow::Budget, 1, 1), Some(1));
    }

    #[test]
    fn a_long_journal_takes_few_runs_and_old_moves_are_dropped() {
        let map: HashMap<i64, i64> =
            (1..=50_000).filter(|id| *id != 300).map(|id| (id, id - i64::from(id > 300))).collect();
        let IdMove::Renumbered(_, runs) = IdMove::renumbered(IdSequence::Records, &map) else {
            panic!("a renumbering")
        };
        assert_eq!(runs.len(), 2);

        let mut moves = IdMoves::default();
        for revision in 1..=(MAX_MOVES as i64 + 2) {
            moves.push(revision, vec![moved(&[(1, 1)])]);
        }
        assert_eq!(moves.follow(KeyedRow::Record, 1, 1), None);
        assert_eq!(moves.follow(KeyedRow::Record, 1, 2), Some(1));
    }
}
