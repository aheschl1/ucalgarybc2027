# Spawn-cost scaling

Spawn price depends on the **sum of levels of all living friendly dinos**,
excluding labs. It is neither lifetime production nor the number of dinos.
One level-10 dino and ten level-1 dinos therefore produce the same next-spawn price.

| Current combined dino level | Next spawn cost in bones |
| --- | --- |
| 0–9 | 10 |
| 10–11 | 15 |
| 12–13 | 20 |
| 14–15 | 25 |
| 16–17 | 30 |
...

The first increase applies when the living army reaches a combined level of 10.
Every additional block of 2 levels adds another flat 5 bones. This is not percentage
growth. Prices are calculated immediately **before** the spawn. A successful spawn
adds its actual level to the living army; current lab spawns create level-1 dinos.

## Configuration

Edit these constants in `games/ucbc2027/src/rules.rs` and rebuild with `make build`:

```rust
pub const SPAWN_COST: u32 = 10;
pub const SPAWN_COST_THRESHOLD: u32 = 10;
pub const SPAWN_COST_LEVEL_STEP: NonZeroU32 = NonZeroU32::new(2).unwrap();
pub const SPAWN_COST_INCREMENT: u32 = 5;
```

`games/ucbc2027/src/economy.rs::spawn_cost` implements pricing separately from
the spawn action. `Ucbc2027::spawn_cost` derives the army total directly from the
live bot registry.

Spawning increases the total; deaths and bot failures reduce it. Merging and
splitting conserve total level, so they leave pricing unchanged. Movement, health
loss without death, fossil deposits, and rejected actions do not change it.

Each team's price is independent. A new set starts with no dinos and the base
spawn price. The existing once-per-turn lab spawn limit remains.

For example, losing 4 levels from an army totaling 12 reduces it to 8, dropping
the next spawn price from **20 bones to 10**. If all dinos die, replacements
return to the base price. Losing dinos is not a refund; previously spent bones
are not returned.

## Bot API

Any bot can ask for **its own team's** current next-spawn price, without spending
bones or using an action:

```python
if handle.bones() >= handle.spawn_cost():
    handle.spawn(x, y)  # Only a lab can actually spawn; placement rules still apply.
```

This adds a `spawn_cost` query; existing `spawn(x, y)` calls still work, but the
engine now checks and deducts the current price rather than always charging 10.
The new query is available after regenerating/rebuilding the SDK and engine.

No changes to fossil storage/income, lab damage, movement, or the selected damage
algorithm are included in this step.
