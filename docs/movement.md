# Movement validation

Base dinos have `MOVE_RANGE = 1` in `games/ucbc2027/src/rules.rs` and may
perform **one move per turn**. Each controlled M artifact adds 1 to movement
range for all friendly dinos. Bonuses stack; they do not grant extra actions.

## Legal destinations and paths

- Coordinates must be on the board; the current maximum map size is 64×64 (will be changed to 100x100).
- The destination and every entered cell must be walkable and unoccupied.
  Walls, lab tiles, friendly/enemy dinos, and ground fossils block entry.
- Diagonal steps count as one. Passing diagonally between the corners of two
  blocked orthogonal cells remains legal; entering either blocked cell is not.
- Staying in place is not a valid move. Skip movement or use `noop()` instead.
- Health, level, inventory, and bones do not change when moving. A carried
  fossil moves with its carrier; movement costs no bones.

For range greater than 1, there must be a legal path of at most `range` adjacent
steps, not merely a free destination inside the square radius. A bounded
breadth-first search finds a shortest path. Going around a blocker is allowed
only if the detour fits the step budget. A blocked corridor cannot be jumped,
even if the destination is free. Intermediate cells are validated but the move
is resolved atomically: no other bot runs between its steps.

Range-1 and other adjacent moves use a fast path with no search allocation.
This preserves base movement rules and validates longer moves from M artifacts.
Artifacts/beacons are non-walkable terrain (see `artifacts.md`). Lava is not
implemented; future hazards would also need their own path-effect resolution.

## Bot API

```python
if handle.can_move(x, y):
    handle.move(x, y)
```

`can_move` uses the same validation as `move`, including the used-movement flag.
It is a read-only query: repeated checks do not spend a move, bones, or another
action. It returns false for blocked/out-of-range/off-board destinations, labs,
already-used movement, or a completed match. Malformed coordinates (such as
negative values, since coordinates are unsigned) still raise a query error.

A successful check does not reserve a tile. The actual action checks again, so
dropping an item onto the destination after the query makes the move fail.
Rejected moves change no position, items, resources, or action budgets. Ending
the bot's turn resets its movement allowance as before.

## Structure and tests

- `games/ucbc2027/src/movement.rs`: pure grid/path validation. Inputs are bounds,
  coordinates, range, and a passability predicate; it does not depend on dinos,
  teams, turn budgets, or the game's resource systems.
- `src/actions.rs::check_move`: applies the acting-dino and turn checks and uses
  the board's `State::is_free` predicate. `move_to` validates before changing state.
- `src/game.rs`: exposes `can_move`, including post-game availability checks.
- `tests/rules.rs`: query/action agreement, occupancy, diagonal corners, carried
  items, and turn limits. The path helper separately tests ranges greater than 1
  without changing the live movement range.
- `tests/labs.rs`: movement is unavailable after the game ends.

Paths after the first bullet are relative to `games/ucbc2027/`. This helper can
be extracted alongside `Coord` and `Grid` for another grid game; it is not yet a
standalone shared-grid crate. Visibility remains square-radius based; this step
does not introduce wall occlusion or change vision rules.

```bash
cargo test -p ucbc-2027 movement
cargo test -p ucbc-2027
```

The SDK adds `can_move(x, y)`; `move(x, y)`, `move_dir`, and `step_toward` retain
their existing signatures. Regenerate with `make sdk viewer-types` and run
`make build` before playing local Python matches.
