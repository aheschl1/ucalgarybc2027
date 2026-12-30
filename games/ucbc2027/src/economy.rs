//! Spawn pricing from the combined level of the team's living dinos.

use crate::rules;

/// Price before the next spawn: combined level 0–9 costs 10, 10–11 costs 15,
/// 12–13 costs 20, etc. Labs are excluded; deaths can lower the price again.
pub fn spawn_cost(army_level: u64) -> u32 {
    let increases = if army_level < u64::from(rules::SPAWN_COST_THRESHOLD) {
        0
    } else {
        u128::from(army_level - u64::from(rules::SPAWN_COST_THRESHOLD))
            / u128::from(rules::SPAWN_COST_LEVEL_STEP.get())
            + 1
    };
    // Wide arithmetic prevents large armies/settings from wrapping to cheap prices.
    // Error checking ensures positive
    let cost = u128::from(rules::SPAWN_COST) + increases * u128::from(rules::SPAWN_COST_INCREMENT);
    cost.min(u128::from(u32::MAX)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_increase_by_five_per_two_living_levels_at_the_threshold() {
        for army_level in 0..10 {
            assert_eq!(spawn_cost(army_level), 10);
        }
        for (army_level, expected) in [(10, 15), (11, 15), (12, 20), (13, 20), (14, 25), (15, 25)] {
            assert_eq!(spawn_cost(army_level), expected);
        }
    }

    #[test]
    fn extreme_armies_do_not_overflow_or_reduce_prices() {
        assert!(spawn_cost(u64::MAX) >= spawn_cost(u64::MAX - 1));
        assert_eq!(spawn_cost(u64::MAX), u32::MAX);
    }
}
