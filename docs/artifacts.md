# Artifacts / beacons: king of the hill

An artifact **is** a beacon: one permanent, single-tile terrain structure. It has
no controller, health, level, building cost, or upgrade action. Dinos cannot move,
spawn, split, or drop items onto its tile. Maps may contain zero or more artifacts;
all start unclaimed. Existing maps keep their original layouts.

## Ownership

- The first living dino adjacent to the tile claims it for its team. All eight
  neighbors count, including diagonals; labs and fossils do not claim hills.
- The incumbent keeps control while **any** friendly dino remains adjacent,
  regardless of the number or levels of adjacent enemy dinos.
- When the last friendly guard leaves or dies, an adjacent enemy immediately
  captures it. That enemy need not move again.
- If nobody touches the hill, its last owner keeps it until an enemy arrives.
- Neutral hills are claimed in action order, not by majority or team ID.
- Movement, spawning, merging, splitting, combat deaths, and dino-controller
  failures all reconcile ownership immediately. Read-only queries and rejected
  actions cannot capture or alter a hill. No extra action or bones are spent.

The ownership reconciliation checks the eight neighboring board cells, not all
bots on the map. An atomic merge or split is reconciled once, after all of its
mutations, so an absorbed guard does not produce a false intermediate capture.
Completed results remain final; lab destruction and lab-failure forfeits still
override score.

## End-game score

```text
points = unspent bones + 100 × currently controlled artifacts
```

`POINTS_PER_ARTIFACT` in `games/ucbc2027/src/rules.rs` controls the value. Points
are **not** paid into bones, earned per tick, or accumulated for historical
ownership. Losing an artifact before the end loses its score value. Normal
fossil/maximum-dino-level/coin-toss tie breaks are unchanged.

The replay displays current projected points and artifact counts for both teams,
plus neutral/team-colored beacon markers. Only the final control matters when
settling a game at the tick limit. Artifact types do not change their score value.

## Team buffs

Each owned artifact adds **+1** to all friendly dinos, anywhere on the board:

| Letter above beacon | Type | Effect per artifact |
| --- | --- | --- |
| A | Attack | +1 attack strength in the damage formula, not attack range |
| D | Defense | +1 defense in the damage formula |
| S | Sight | +1 square vision radius |
| M | Movement | +1 movement range, still only one movement action per turn |

Identical types stack. Bonuses are derived from current ownership, not stored
on dinos, so capture, loss, and transfer affect the whole team immediately.
Newly spawned/split dinos get the same team bonuses; merging cannot multiply
them. An empty hill retains its owner **and** its buff until captured.

Health, dino level, action/attack range, attack count, spawn price, and lab vision
are unchanged. Labs still take damage equal to the attacker's dino level,
ignoring A/D artifacts. The default damage formula becomes:

```text
max(1, floor((attacker level + owned A count) * 10
             / (10 + target level + target team's owned D count)))
```

M validates a free path within the effective range. A move is atomic: control is
updated at its destination, not at intermediate path cells. Its legality uses
the bonuses held before moving, and gaining/losing buffs does not reset turn
budgets. Read `stats()` again after a capture to get updated effective values.

## Bot API

```python
from ucbc.games.ucbc2027 import ArtifactKind, EnvironmentArtifact

if isinstance(handle.environment(x, y), EnvironmentArtifact):
    owner = handle.artifact_owner(x, y)  # team number, or None if unclaimed
    kind = handle.artifact_kind(x, y)   # ArtifactKind.ATTACK/DEFENSE/SIGHT/MOVEMENT
controlled = handle.artifacts()          # your team's total
projected_points = handle.points()       # your team's projected final score
bonuses = handle.buffs()                 # .attack, .defense, .sight, .movement
effective = handle.stats()               # dinos only: .attack, .defense, .vision,
                                        # .move_range, .attack_range, .action_range
```

Terrain, kind, and owner queries require a visible, on-board tile. The kind/owner
queries reject non-artifact tiles. Your own total, buffs, and score are available everywhere;
there is no global enemy-ownership query. The full replay contains all owners.

## Maps and tooling

The map protobuf uses `ENVIRONMENT_ARTIFACT = 3` for A, and values 4, 5, 6 for
`ENVIRONMENT_ARTIFACT_DEFENSE`, `ENVIRONMENT_ARTIFACT_SIGHT`, and
`ENVIRONMENT_ARTIFACT_MOVEMENT`. Old untyped artifacts become A artifacts;
older maps without artifacts are unchanged. Ground fossils on any artifact tile
are rejected. Use the editor's **A attack / D defense / S sight / M movement**
brushes to place or mirror hills, then run with `--map YOUR.map`. Editor tiles
and replay markers show their A/D/S/M character even when unclaimed. Old replays
without a type default to the A label and without buff totals show zero bonuses.

```bash
make build
uv run ucbc editor artifact-test.map
# Save a map with two 2x2 labs and your artifact placement, then stop the editor.
uv run ucbc run bots/ucbc2027/local-tests/brawler bots/ucbc2027/local-tests/thief \
  --game ucbc2027 --map artifact-test.map --sets 2 --max-ticks 300 \
  --step-ms 100 --view
```

Use a locally ignored map path if the map is only for personal testing. The local
test bots discover/avoid artifacts through `can_move`, but do not specifically
optimize for hill control.

## Verification

`games/ucbc2027/tests/artifacts.rs` tests diagonal claims, contested ownership,
movement, guard death/failure, merging away, splitting guards, current-only
scoring, and visibility. Map, editor, viewer, and Python API tests cover the
new terrain, serialized fields, dynamic ownership display, and query shapes.
Tests also verify all four stacked bonuses, live damage, visibility loss, movement
path validation, turn budgets, mixed types, and post-merge/split reply stats.
