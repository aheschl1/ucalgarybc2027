//! Self-healing quotes: limit by requested HP, missing HP, and affordable charges.

use std::num::NonZeroU32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HealQuote {
    pub health: u32,
    pub cost: u32,
}

pub(crate) fn quote(
    current: u32,
    maximum: u32,
    requested: u32,
    bones: u32,
    cost: NonZeroU32,
    per_cost: NonZeroU32,
) -> Option<HealQuote> {
    let cost = u64::from(cost.get());
    let per_cost = u64::from(per_cost.get());
    let affordable = u64::from(bones) / cost * per_cost;
    let health = u64::from(requested.min(maximum.saturating_sub(current))).min(affordable);
    if health == 0 {
        return None;
    }
    // Both results fit u32: health <= requested, charge <= the available bones.
    Some(HealQuote {
        health: health as u32,
        cost: (health.div_ceil(per_cost) * cost) as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn price(
        health: u32,
        requested: u32,
        bones: u32,
        cost: u32,
        per_cost: u32,
    ) -> Option<HealQuote> {
        quote(
            health,
            50,
            requested,
            bones,
            NonZeroU32::new(cost).unwrap(),
            NonZeroU32::new(per_cost).unwrap(),
        )
    }

    #[test]
    fn defaults_cost_one_bone_per_actual_hp() {
        assert_eq!(
            price(10, 1, 40, 1, 1),
            Some(HealQuote { health: 1, cost: 1 })
        );
        assert_eq!(
            price(49, 20, 40, 1, 1),
            Some(HealQuote { health: 1, cost: 1 })
        );
        assert_eq!(
            price(10, 40, 7, 1, 1),
            Some(HealQuote { health: 7, cost: 7 })
        );
    }

    #[test]
    fn cost_and_health_per_cost_are_independently_tunable() {
        // 2 bones -> up to 3 HP, rounding partial final charges up.
        assert_eq!(
            price(10, 5, 20, 2, 3),
            Some(HealQuote { health: 5, cost: 4 })
        );
        assert_eq!(
            price(10, 20, 5, 2, 3),
            Some(HealQuote { health: 6, cost: 4 })
        );
        assert_eq!(
            price(49, 20, 5, 2, 3),
            Some(HealQuote { health: 1, cost: 2 })
        );
        assert_eq!(price(10, 1, 1, 2, 3), None);
    }

    #[test]
    fn invalid_or_impossible_healing_has_no_quote() {
        for (health, requested, bones) in [(50, 10, 50), (51, 10, 50), (10, 0, 50), (10, 50, 0)] {
            assert_eq!(price(health, requested, bones, 1, 1), None);
        }
    }

    #[test]
    fn extreme_settings_do_not_overflow_or_charge_more_than_available() {
        for cost in [1, 2, u32::MAX] {
            for per_cost in [1, 3, u32::MAX] {
                let quoted = quote(
                    0,
                    u32::MAX,
                    u32::MAX,
                    u32::MAX,
                    NonZeroU32::new(cost).unwrap(),
                    NonZeroU32::new(per_cost).unwrap(),
                )
                .unwrap();
                assert!(quoted.health > 0);
                assert!(quoted.cost > 0);
                assert_eq!(
                    u64::from(quoted.cost),
                    u64::from(quoted.health).div_ceil(u64::from(per_cost)) * u64::from(cost)
                );
            }
        }
    }
}
