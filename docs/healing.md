# Self-healing and private HP queries

Only a dino can heal, and it heals **itself**, never another dino or a lab.

```python
current_hp = handle.health()       # also already available as handle.me().health
maximum_hp = handle.max_health()

if handle.can_heal():
    restored = handle.heal()       # request 1 HP by default

# On another turn:
if handle.can_heal(12):
    restored = handle.heal(12)     # up to 12 HP, limited by missing HP and bones

# Request a full heal, on another unused turn:
missing_hp = handle.max_health() - handle.health()
if handle.can_heal(missing_hp):
    restored = handle.heal(missing_hp)
```

The action returns the **actual HP restored**, not the new HP total. Omitting
`amount`, passing `None`, or sending JSON `null` requests **1 HP**. A request above the affordable or missing amount is partially fulfilled. Full health or insufficient bones for one healing turn rejects the action without changing anything.

## Whole-turn budget

Healing requires an unused turn and consumes the dino's **entire** action budget:

- No moving, attacking, merging, splitting, grabbing, or dropping before healing.
- No such actions, or another heal, after successful healing that turn.
- `can_move`, `can_attack`, `can_merge`, `can_split`, and `can_heal` return false
  after healing. Normal queries still work and do not spend the turn.
- `noop()` is allowed but neither spends nor resets the budget. Rejected actions
  do not spend it either. The next bot/turn gets a fresh budget as usual.

Healing only changes the acting dino's HP and its team's shared bones. Completed
sets reject healing, just like other actions.

## Configurable cost and HP cap

Tune these positive integer constants in `games/ucbc2027/src/rules.rs`:

```rust
pub const HEAL_COST: NonZeroU32 = NonZeroU32::new(1).unwrap();
pub const HEAL_PER_COST: NonZeroU32 = NonZeroU32::new(1).unwrap();
```

Defaults: **1 bone per 1 HP**. For example, cost 2 and per-cost 3 means **2 bones
per charge of up to 3 HP**. A partially used final charge is rounded up:

```text
affordable HP = floor(bones / HEAL_COST) × HEAL_PER_COST
restored HP = min(requested HP, missing HP, affordable HP)
bone charge = ceil(restored HP / HEAL_PER_COST) × HEAL_COST
```

Only bones needed for the actual restored HP are used. Unaffordable healing
is not bought. A nonzero request can still be rejected if no healing is
affordable. The default `heal()` always requests 1 HP, even if rates are changed.
Bots can query current settings through `heal_cost()` and `heal_per_cost()`.

`DINO_MAX_HEALTH` is the shared dino HP cap, currently **50**, independent of
level. New dinos still start with `DINO_HEALTH = 10`; they can heal up to that
50-HP cap. This preserves the existing independent split-health/level rules.
`max_health()` returns this cap for dinos, or `LAB_HEALTH` (100) for labs, but
labs cannot use `heal`. Run `make build` after changing rules.

## HP privacy

- `health()` and `me().health`: only the calling bot's current HP.
- `max_health()`: only the calling bot's maximum HP.
- `health_of(bot_id)`: current HP of a **visible friendly dino**, including self.
  Enemy dinos, labs, unseen friendly dinos, and nonexistent IDs are rejected. WE MAY RECONSIDER THIS

## Tests

`src/healing.rs` tests default and alternative rates, partial charges, limits,
and extreme values without changing live rules. `tests/healing.rs` tests public
actions, complete-turn exclusion, invalid requests, resource limits, and HP
privacy. `tests/matches.rs` verifies scheduling, costs, and replay HP/actions.
Paths in this paragraph are relative to `games/ucbc2027/`.

```bash
cargo test -p ucbc-2027
uv run pytest --noconftest tests/test_ucbc2027_handle.py
```
