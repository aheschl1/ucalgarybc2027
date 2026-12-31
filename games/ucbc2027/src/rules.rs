use std::num::NonZeroU32;

use crate::damage::DamageAlgorithm;

// Change this one line to switch live combat. Formulas are in damage.rs. VERY IMPORTANT
pub const DAMAGE_ALGORITHM: DamageAlgorithm = DamageAlgorithm::RevisedMultiplicative;

// Revised multiplicative armor scaling; must be positive. Calculator default: 10.
pub const DEFENSE_SCALE: NonZeroU32 = NonZeroU32::new(10).unwrap();

// Keep the existing public entry point available to bots' integration tests/tools.
pub use crate::damage::damage;

pub const START_BONES: u32 = 50;
/// One shared health pool for all four cells of a team's lab.
pub const LAB_HEALTH: u32 = 100;
pub const DINO_HEALTH: u32 = 10;
pub const DINO_MAX_HEALTH: u32 = 50;
/// Bones charged per healing unit. Both healing settings must be positive.
pub const HEAL_COST: NonZeroU32 = NonZeroU32::new(1).unwrap();
/// HP restored per healing unit; a partially used unit is rounded up when billed.
pub const HEAL_PER_COST: NonZeroU32 = NonZeroU32::new(1).unwrap();
pub const MERGES_OR_SPLITS_PER_TURN: u32 = 1;
pub const ATTACKS_PER_TURN: u32 = 1;
pub const ATTACK_COST: u32 = 5;
pub const ATTACK_RANGE: usize = 1;
pub const EQUAL_LEVEL_DAMAGE: u32 = 2;
pub const MIN_DAMAGE: u32 = 1;
pub const SPAWN_COST: u32 = 10;
/// Combined level of living friendly dinos at which spawn prices start increasing.
pub const SPAWN_COST_THRESHOLD: u32 = 10;
/// Each subsequent block of this many living levels shares one price.
pub const SPAWN_COST_LEVEL_STEP: NonZeroU32 = NonZeroU32::new(2).unwrap();
pub const SPAWN_COST_INCREMENT: u32 = 5;
pub const MOVE_RANGE: usize = 1;
pub const ACTION_RANGE: usize = 1;
pub const BASE_INCOME: u32 = 1;
pub const INCOME_PER_FOSSIL: u32 = 1;
/// Awarded for each artifact controlled at the end, not accumulated per tick.
pub const POINTS_PER_ARTIFACT: u32 = 100;
