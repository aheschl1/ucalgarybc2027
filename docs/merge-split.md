# Merge and split health

## Merging

Merging adds the dinos' **current** health, capped by `DINO_MAX_HEALTH` in
`games/ucbc2027/src/rules.rs` (currently **50**). It does not restore health lost
to combat. Levels add; the acting dino survives and moves onto the target's tile
without using its movement action.

Inventory rules are unchanged: if the target carries an item, the actor takes it
and leaves its previous item on its old tile. If the target is empty-handed, the
actor keeps its own item.

## Splitting

The bot specifies the **new** dino's tile and level, with an optional health allocation:

```python
if handle.can_split(x, y, level=1, health=7):
    child = handle.split(x, y, level=1, health=7)
```

The original dino keeps the remainder of both level and health. For example, a
level-4 dino with 40 health can become:

| Original after split | New dino |
| --- | --- |
| Level 2, health 25 | Level 2, health 15 |
| Level 3, health 33 | Level 1, health 7 |
| Level 1, health 1 | Level 3, health 39 |

With an explicit allocation, each dino must have at least **1 level and 1 health**. Health allocations are
integers, need not be proportional to level, and must sum to the parent's current
health. A dino with only 1 health cannot split, with or without an explicit allocation. Invalid
requests leave the board, health, inventory, and action budget unchanged.

The original keeps its carried item; the new dino is empty-handed. Splitting still
shares the once-per-turn merge/split budget, does not consume movement, and puts
the new dino at the end of the schedule to act from the next tick.

Splitting conserves health with or without an explicit allocation: repeated
split/merge cycles cannot increase total health. A merge may discard excess health
above the 50-health cap.

### Even split when health is omitted

```python
if handle.can_split(x, y, level=1):
    child = handle.split(x, y, level=1)
```

Omitting `health` (or passing `None`/JSON `null`) splits health evenly, independently
of the chosen levels. The new dino gets `current_health // 2`; the original keeps
the remainder, including any odd point. For example, 40 health becomes 20 + 20,
and 39 health becomes 20 for the original + 19 for the new dino. Both must retain
at least 1 health. The 50-health merge cap is unchanged.

## API migration

`health` is optional in both `split` and `can_split`, defaulting to `None`.
Three-argument calls split health evenly. Pass an explicit allocation to choose a
different health distribution. The example split bot explicitly requests half the
current health for its helper, equivalent to the default allocation.

The Rust request type is `SplitTarget` in `games/ucbc2027/src/game.rs`. Python SDK
and viewer action types are regenerated from it using `make sdk viewer-types`.
Run `make build` to rebuild the installed engine and bot runtime before playing
matches with the new API.

This change does **not** change the damage algorithm, spawn pricing, fossil
storage, lab combat, or movement rules; those are separate review steps.
