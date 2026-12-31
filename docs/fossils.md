# Lab fossil inventory and theft

Deposited fossils are stored as actual `FossilId` values, not destroyed and
converted into a lifetime counter. Each team has one lab; its inventory lives
in `TeamState` (`games/ucbc2027/src/state.rs`). All four lab tiles share it.

## Deposit, withdraw, or steal

- `drop(x, y)` onto your own lab deposits the carried fossil.
- An empty-handed dino within action distance can `grab(x, y)` on **any lab
  tile** to take one stored fossil, whether the lab is friendly or hostile.
- The most recently deposited fossil is taken first. Its original ID is kept
  through deposit, theft, ground drops, carrier death, recovery, and redeposit.
- You cannot deposit at an enemy lab, carry more than one item, or grab from an
  empty lab. Labs themselves cannot grab; only dinos can.
- Invalid grabs/drops leave inventory and the board unchanged. Grabs and drops
  retain their existing free-action behavior; this step adds no separate theft
  limit or bone cost. Each successful grab transfers just one fossil.

```python
# An enemy lab tile is within action distance and the dino's hand is empty.
stolen = handle.grab(enemy_lab_x, enemy_lab_y)
# Carry it home, then deposit it at any tile of your own lab.
handle.drop(own_lab_x, own_lab_y)
```

The existing `grab` and `drop` are unchanged. Trying to grab an empty
lab raises an action error, which the bot can handle normally.

## Income and scoring

`handle.fossils()` returns the number **currently stored in your own lab**.
It does not include carried fossils, ground fossils, past deposits that have
since been removed, or the enemy's inventory.

Team income each tick remains:

```text
BASE_INCOME + INCOME_PER_FOSSIL * current_lab_inventory_count
```

With current settings, that is 1 base bone + 1 bone per stored fossil per tick.
Theft or withdrawal immediately lowers the stored count, so the next income
payment uses the lower amount. Carrying a stolen fossil earns no income; the
new owner benefits only after depositing it at their own lab. Theft does not
refund bones previously earned by the victim.

At the tick limit, after points (remaining bones plus controlled artifacts) tie, the team with **more fossils
currently in its lab inventory** wins the fossil tie-break. Lifetime collections
do not count. Replay team counts use this same current inventory count; lab
inventory contents are not exposed as new enemy-global queries or ground items.

## Code and validation

- `src/state.rs`: inventory storage, count, deposit/withdrawal, and income.
- `src/actions.rs`: ground grabs, lab withdrawals/theft, and deposits.
- `src/game.rs`: own-team count query, scoring, and replay counts.
- `games/ucbc2027/tests/rules.rs`: transfers, identity, income, shared lab tiles,
  invalid requests, carrier recovery, and current-inventory tie-breaks.

Source paths above are under `games/ucbc2027/`. Run `cargo test -p ucbc-2027`
to validate the game, and `make build` before running local Python matches.

Lab health/combat and movement validation are unchanged in this step.
