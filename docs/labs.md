# Destructible labs

Each team has one lab occupying a 2×2 square. The four cells share **one health
pool**, initially 100. Change `LAB_HEALTH` in `games/ucbc2027/src/rules.rs` and
rebuild with `make build` to tune it.

## Attacking

Only dinos attack, and only enemy units may be targeted. The existing attack
action now accepts a lab ID as well as a dino ID:

```python
# (x, y) is any visible tile of an enemy lab.
target = handle.lab_id(x, y)
if handle.can_attack(target):
    handle.attack(target)
```

`lab_id(x, y)` is a read-only, vision-limited query. Non-lab tiles, off-board
coordinates, and unseen tiles raise a query error. All four cells of a lab return
the same bot ID. Do not assume bot IDs equal team numbers: the first-moving
team changes between sets. No new enemy inventory/global-health query is added.

Attack range is measured to the **nearest of the four lab cells**, including
diagonals, not only its top-left corner. Existing range, attack cost, and
once-per-turn limits still apply: currently range 1, cost 5 bones, one attack.
Rejected attacks change neither health nor bones and do not use the turn budget.

Lab damage is exactly:

```text
damage = attacking dino's level
```

This bypasses the selected dino-vs-dino formula, armor, and artifact/weapon damage
bonuses. A level-3 dino therefore deals 3 lab damage, even though Revised
multiplicative defense would deal 2 against a level-1 dino. This step adds no
healing action and does not change the dino combat model.

## Destruction and game end

Health saturates at 0. The hit reducing lab health to zero immediately records a
win for the attacker's team, overriding points and the tick limit. The winner is
latched so later runtime cleanup cannot overturn the result.

The engine skips later scheduled bots and does not pay end-of-tick income after
the lethal attack. Further actions, even within the winning bot's current step,
are refused with `SetOver`; bot code is not forcibly halted. Availability queries
(`can_attack`, `can_merge`, `can_split`) return false after the result is final.

The destroyed lab remains as a zero-health unit in the final replay snapshot.
Its footprint stays fixed terrain; the match has ended, so there is no subsequent
movement, spawning, or fossil handling at a destroyed lab. The existing lab
controller runtime-failure policy is unchanged; this step adds combat destruction.

## Files and tests

- `games/ucbc2027/src/actions.rs`: target validation and dino/lab damage dispatch.
- `games/ucbc2027/src/unit.rs`: distance to a unit's footprint, shared with vision.
- `games/ucbc2027/src/game.rs`: lab ID discovery, immediate result, post-game guards.
- `games/ucbc2027/tests/labs.rs`: damage, shared pool, far corners, IDs, validation,
  health saturation, and outcome persistence.
- `games/ucbc2027/tests/matches.rs`: real engine scheduling stops after destruction.

```bash
cargo test -p ucbc-2027 --test labs
cargo test -p ucbc-2027 --test matches lab_destruction
```

The SDK adds `lab_id(x, y)`; existing attack signatures and replay data shapes
remain compatible. Regenerate with `make sdk viewer-types` and rebuild the
installed engine/runtime with `make build` before running Python matches.
