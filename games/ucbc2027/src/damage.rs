//! Pure damage formulas and the single entry point used by combat.
//!
//! Select the live formula in `rules::DAMAGE_ALGORITHM`; callers do not choose it.
//! The website's calculator uses these formulas

use std::num::NonZeroU32;

use crate::rules;

/// i think this is how you do it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageAlgorithm {
    Old,
    StandardRpg,
    Subtractive,
    Multiplicative,
    Multiplicative2,
    RevisedMultiplicative,
}

/// combat stats, independent of a dino's health, inventory, or position.
/// Artifact control supplies additive bonuses without changing base dino levels.
#[derive(Clone, Copy, Debug)]
pub struct CombatStats {
    pub level: u32,
    pub attack: u32,
    pub defense: u32,
    pub attack_bonus: u32,
    pub defense_bonus: u32,
}

impl CombatStats {
    /// Initial stat policy: base attack and base defense equal level; no bonuses.
    /// Change this mapping rather than changing the attack action or each formula.
    pub fn from_level(level: u32) -> Self {
        Self {
            level,
            attack: level,
            defense: level,
            attack_bonus: 0,
            defense_bonus: 0,
        }
    }
}

/// All live dino attacks go through this selection point.
pub fn damage(attacker_level: u32, target_level: u32) -> u32 {
    damage_with_bonuses(attacker_level, target_level, 0, 0)
}

/// The same live selection point with currently controlled team artifact bonuses.
pub fn damage_with_bonuses(
    attacker_level: u32,
    target_level: u32,
    attack_bonus: u32,
    defense_bonus: u32,
) -> u32 {
    rules::DAMAGE_ALGORITHM.calculate(
        CombatStats {
            attack_bonus,
            ..CombatStats::from_level(attacker_level)
        },
        CombatStats {
            defense_bonus,
            ..CombatStats::from_level(target_level)
        },
        rules::DEFENSE_SCALE,
    )
}

/// The original 2026-11-14 level-gap formula, regardless of the selected live rule.
pub fn old_damage(attacker_level: u32, target_level: u32) -> u32 {
    // Widen before squaring so high levels cannot overflow or panic.
    let gap_squared = i128::from(attacker_level.abs_diff(target_level)).pow(2);
    let raw = match attacker_level.cmp(&target_level) {
        std::cmp::Ordering::Equal => i128::from(rules::EQUAL_LEVEL_DAMAGE),
        std::cmp::Ordering::Greater => gap_squared,
        std::cmp::Ordering::Less => gap_squared / 2,
    };
    bounded(raw.max(i128::from(rules::MIN_DAMAGE)))
}

/// The live formulas are all in this impl block, but the original formula is still available.
impl DamageAlgorithm {
    /// Integer arithmetic floors damage deterministically, with wide intermediates.
    /// Levels must be positive for the original multiplicative formulas.
    pub fn calculate(self, attacker: CombatStats, target: CombatStats, scale: NonZeroU32) -> u32 {
        let attack = i128::from(attacker.attack);
        let bonus = i128::from(attacker.attack_bonus);
        let level = i128::from(target.level);
        let defense_bonus = i128::from(target.defense_bonus);
        let gap_defense = (i128::from(attacker.level) - level - defense_bonus).abs(); // positive value
        let raw = match self {
            Self::Old => return old_damage(attacker.level, target.level),
            // Euclidean division implements floor even when the result is negative.
            Self::StandardRpg => (3 * attack + 2 * bonus - 2 * gap_defense).div_euclid(2),
            Self::Subtractive => (attack + bonus - gap_defense).max(1),
            Self::Multiplicative | Self::Multiplicative2 => {
                assert!(target.level > 0, "receiver level must be positive");
                if self == Self::Multiplicative {
                    (attack + bonus) * level / (level + gap_defense)
                } else {
                    attack * level / (level + gap_defense) + bonus - defense_bonus
                }
            }
            Self::RevisedMultiplicative => {
                let k = i128::from(scale.get());
                ((attack + bonus) * k / (k + i128::from(target.defense) + defense_bonus)).max(1)
            }
        };
        bounded(raw)
    }
}

/// Health is u32. Make sure damage is bounded check
fn bounded(damage: i128) -> u32 {
    damage.clamp(0, i128::from(u32::MAX)) as u32
}
/// tests are in actions.rs because they need to call the attack action
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_entry_point_uses_the_configured_algorithm_and_stat_mapping() {
        for attacker in 1..=10 {
            for target in 1..=10 {
                assert_eq!(
                    damage(attacker, target),
                    rules::DAMAGE_ALGORITHM.calculate(
                        CombatStats::from_level(attacker),
                        CombatStats::from_level(target),
                        rules::DEFENSE_SCALE,
                    )
                );
            }
        }
    }

    #[test]
    fn revised_damage_is_monotone_in_attack_and_defense() {
        let attacker = CombatStats::from_level(20);
        let target = CombatStats::from_level(5);
        let formula = DamageAlgorithm::RevisedMultiplicative;
        let baseline = formula.calculate(attacker, target, rules::DEFENSE_SCALE);
        for bonus in 0..=100 {
            assert!(
                formula.calculate(
                    CombatStats {
                        attack_bonus: bonus,
                        ..attacker
                    },
                    target,
                    rules::DEFENSE_SCALE
                ) >= baseline
            );
            assert!(
                formula.calculate(
                    attacker,
                    CombatStats {
                        defense_bonus: bonus,
                        ..target
                    },
                    rules::DEFENSE_SCALE
                ) <= baseline
            );
        }
    }

    #[test]
    fn extreme_stats_do_not_overflow() {
        assert_eq!(old_damage(u32::MAX, 1), u32::MAX);
        let attacker = CombatStats {
            attack_bonus: u32::MAX,
            ..CombatStats::from_level(u32::MAX)
        };
        let target = CombatStats {
            defense: 0,
            ..CombatStats::from_level(1)
        };
        assert_eq!(
            DamageAlgorithm::RevisedMultiplicative.calculate(
                attacker,
                target,
                NonZeroU32::new(u32::MAX).unwrap()
            ),
            u32::MAX
        );
    }

    #[test]
    fn matches_the_website_calculator_vectors() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../tests/damage_cases.json")).unwrap();
        for case in cases.as_array().unwrap() {
            let value = |name: &str| u32::try_from(case[name].as_u64().unwrap()).unwrap();
            let attacker = CombatStats {
                attack: value("attack"),
                attack_bonus: value("attackBuff"),
                ..CombatStats::from_level(value("attackerLevel"))
            };
            let target = CombatStats {
                defense: value("baseDefense"),
                defense_bonus: value("defenseBuff"),
                ..CombatStats::from_level(value("receiverLevel"))
            };
            let scale = NonZeroU32::new(value("defenseScale")).unwrap();
            for (name, algorithm) in [
                ("old", DamageAlgorithm::Old),
                ("rpg", DamageAlgorithm::StandardRpg),
                ("subtractive", DamageAlgorithm::Subtractive),
                ("multiplicative", DamageAlgorithm::Multiplicative),
                ("multiplicative2", DamageAlgorithm::Multiplicative2),
                (
                    "revisedMultiplicative",
                    DamageAlgorithm::RevisedMultiplicative,
                ),
            ] {
                assert_eq!(
                    u64::from(algorithm.calculate(attacker, target, scale)),
                    case["expected"][name].as_u64().unwrap(),
                    "{}: {name}",
                    case["name"]
                );
            }
        }
    }
}
