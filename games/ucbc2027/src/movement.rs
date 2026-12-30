//! Read-only grid movement validation, independent of dinos, teams, and turn budgets.
//! Callers supply bounds and a predicate for cells that may be entered.

use std::collections::VecDeque;

use crate::coord::Coord;
use crate::grid::Grid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum MoveError {
    #[error("out of range")]
    OutOfRange,
    #[error("off the board")]
    OffBoard,
    #[error("the tile is not free")]
    NotFree,
    #[error("no clear path within movement range")]
    NoPath,
}

/// A move must have a path of at most `range` adjacent steps, including diagonals.
/// Orthogonal corner cells do not need to be free: diagonal corner-passing is allowed.
/// The occupied starting cell is special, but every entered cell must be free.
pub(crate) fn validate_move(
    from: Coord,
    to: Coord,
    range: usize,
    width: usize,
    height: usize,
    is_free: impl Fn(Coord) -> bool,
) -> Result<(), MoveError> {
    if from.dist(to) > range {
        return Err(MoveError::OutOfRange);
    }
    if from.x >= width || from.y >= height || to.x >= width || to.y >= height {
        return Err(MoveError::OffBoard);
    }
    if from == to || !is_free(to) {
        return Err(MoveError::NotFree);
    }
    // Current range-1 moves need no allocation or search. Also handles adjacent
    // destinations when a future unit has a larger movement range.
    if from.dist(to) == 1 {
        return Ok(());
    }

    let mut visited = Grid::filled(width, height, false);
    visited[from] = true;
    let mut queue = VecDeque::from([(from, 0usize)]);
    while let Some((at, steps)) = queue.pop_front() {
        if steps == range {
            continue;
        }
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (Some(x), Some(y)) = (at.x.checked_add_signed(dx), at.y.checked_add_signed(dy))
                else {
                    continue;
                };
                if x >= width || y >= height {
                    continue;
                }
                let next = Coord::new(x, y);
                if visited[next] {
                    continue;
                }
                visited[next] = true;
                if !is_free(next) {
                    continue;
                }
                if next == to {
                    return Ok(());
                }
                queue.push_back((next, steps + 1));
            }
        }
    }
    Err(MoveError::NoPath)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_eight_adjacent_directions_are_one_step() {
        let from = Coord::new(1, 1);
        for y in 0..3 {
            for x in 0..3 {
                let to = Coord::new(x, y);
                if to != from {
                    assert_eq!(validate_move(from, to, 1, 3, 3, |at| at != from), Ok(()));
                }
            }
        }
    }

    #[test]
    fn diagonal_corner_passing_does_not_require_clear_orthogonal_neighbors() {
        let from = Coord::new(0, 0);
        let to = Coord::new(1, 1);
        assert_eq!(
            validate_move(from, to, 1, 2, 2, |at| {
                assert_eq!(at, to, "a range-1 move should only inspect the destination");
                true
            }),
            Ok(())
        );
        assert_eq!(
            validate_move(from, Coord::new(2, 2), 2, 3, 3, |at| at.x == at.y),
            Ok(())
        );
    }

    #[test]
    fn longer_moves_cannot_jump_over_a_blocked_cell_or_leave_the_board_to_go_around() {
        let from = Coord::new(0, 0);
        let to = Coord::new(2, 0);
        for range in [2, 10, usize::MAX] {
            assert_eq!(
                validate_move(from, to, range, 3, 1, |at| at.x != 1),
                Err(MoveError::NoPath)
            );
        }
    }

    #[test]
    fn detours_are_allowed_only_when_the_actual_path_fits_the_step_budget() {
        let from = Coord::new(0, 0);
        let to = Coord::new(2, 0);
        let is_free = |at: Coord| at != from && !(at.x == 1 && at.y < 2);
        assert_eq!(
            validate_move(from, to, 2, 3, 3, is_free),
            Err(MoveError::NoPath)
        );
        assert_eq!(
            validate_move(from, to, 3, 3, 3, is_free),
            Err(MoveError::NoPath)
        );
        assert_eq!(validate_move(from, to, 4, 3, 3, is_free), Ok(()));
    }

    #[test]
    fn occupied_destinations_and_staying_on_the_same_tile_are_not_moves() {
        let from = Coord::new(0, 0);
        assert_eq!(
            validate_move(from, Coord::new(1, 0), 3, 2, 2, |_| false),
            Err(MoveError::NotFree)
        );
        assert_eq!(
            validate_move(from, from, 1, 2, 2, |_| true),
            Err(MoveError::NotFree)
        );
    }

    #[test]
    fn coordinates_are_bounded_before_the_passability_predicate_is_called() {
        for (from, to, width, height) in [
            (Coord::new(1, 0), Coord::new(2, 0), 2, 2),
            (Coord::new(0, 0), Coord::new(0, 0), 0, 0),
            (Coord::new(usize::MAX, 0), Coord::new(usize::MAX, 0), 3, 3),
            (Coord::new(0, 0), Coord::new(usize::MAX, 0), 3, 3),
        ] {
            assert_eq!(
                validate_move(from, to, usize::MAX, width, height, |_| panic!(
                    "out-of-bounds predicate call"
                )),
                Err(MoveError::OffBoard)
            );
        }
    }

    #[test]
    fn zero_range_and_distant_destinations_are_rejected() {
        assert_eq!(
            validate_move(Coord::new(0, 0), Coord::new(1, 0), 0, 3, 3, |_| true),
            Err(MoveError::OutOfRange)
        );
        assert_eq!(
            validate_move(Coord::new(0, 0), Coord::new(2, 2), 1, 3, 3, |_| true),
            Err(MoveError::OutOfRange)
        );
    }
}
