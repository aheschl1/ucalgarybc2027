# Damage formulas

## Switching the live game

The attack action calls `damage::damage` in `games/ucbc2027/src/damage.rs`.
That entry point connects to the formula selected by
`DAMAGE_ALGORITHM` in `games/ucbc2027/src/rules.rs`:

```rust
pub const DAMAGE_ALGORITHM: DamageAlgorithm = DamageAlgorithm::RevisedMultiplicative;
```

This is the active live model. To restore the old quadratic rule, change that line to:

```rust
pub const DAMAGE_ALGORITHM: DamageAlgorithm = DamageAlgorithm::Old;
```

Available variants: `Old`, `StandardRpg`, `Subtractive`, `Multiplicative`,
`Multiplicative2`, and `RevisedMultiplicative`. Rebuild the engine after changing
the selection (`make build`). The default is Revised multiplicative defense; selecting a formula on the
website does **not** change the game. That is for testing only.

`rules::damage` remains an alias for the same selected entry point
tests/tools. `damage::old_damage` always evaluates Old, regardless of selection.

## Revised multiplicative defense

With the current level-based stats, no artifact bonuses, and K = 10, live damage is
`max(1, floor(attacker_level * 10 / (10 + receiver_level)))`.

```text
max(1, floor((base attack + attack bonus) * K
             / (K + base defense + defense bonus)))
```

- `CombatStats::from_level` currently sets base attack and base defense equal to
  dino level. Each currently controlled A artifact adds 1 attack bonus to all
  friendly dinos; each D artifact adds 1 defense bonus. Identical artifacts stack
  and losing control removes their bonuses immediately (see `artifacts.md`).
- The stat mapping lives separately from the formulas so future weapon/artifact
  systems can supply effective stats without rewriting the math.
- `DEFENSE_SCALE` in `rules.rs` sets K, initially **10**. Its `NonZeroU32` type
  prevents zero scaling. This is a tunable starting value, not a claim of balance.
- Defense is independent of the level gap. More attack cannot reduce damage;
  more armor cannot increase it. Larger K reduces armor's effect.
- Damage is floored, with a minimum of 1. Unlike Old, equal-level hits are not
  fixed at 2. With default stats, fresh level-1 dinos deal 1 damage in this model.
- Live stats are nonnegative integers; wide intermediate arithmetic prevents
  overflow, and results saturate at `u32::MAX`. Health still saturates at zero.

## Calculator and tests

`/damage-calculator` includes all six presets and custom formulas. For the new
model, edit **Receiver base defense (R)** and **Defense scaling constant (K)**.
Changing receiver level presets R to that level; it can then be overridden.
Old proposals retain their original absolute-gap defense D; R and K do not affect
them. Custom formulas can use R and K too, and include an editable example of the
new model. The sandbox also allows fractional base stats/bonuses for experiments;
the live engine uses integers.

Rust formulas and `ucbc-web/src/damage.ts` share integer test vectors in
`games/ucbc2027/tests/damage_cases.json`. Both suites evaluate every preset against
them to catch differences between the calculator and the engine.

```bash
cargo test -p ucbc-2027
npm test -w ucbc-web
```
