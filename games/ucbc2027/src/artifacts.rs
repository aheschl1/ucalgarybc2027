//! Artifacts and beacons are one kind of hill. Reconcile after each successful
//! action, not at tick end: action order determines who reaches a neutral hill first.

use crate::coord::Coord;
use crate::game::Ucbc2027;
use crate::state::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The permanent effect of an artifact: A, D, S, or M.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    #[default]
    Attack,
    Defense,
    Sight,
    Movement,
}

/// Team-wide additive bonuses from currently controlled artifacts. Dinos only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Buffs {
    pub attack: u32,
    pub defense: u32,
    pub sight: u32,
    pub movement: u32,
}

impl Buffs {
    pub(crate) fn add(&mut self, kind: ArtifactKind) {
        let stat = match kind {
            ArtifactKind::Attack => &mut self.attack,
            ArtifactKind::Defense => &mut self.defense,
            ArtifactKind::Sight => &mut self.sight,
            ArtifactKind::Movement => &mut self.movement,
        };
        *stat = stat.saturating_add(1);
    }
}

impl Ucbc2027 {
    pub(crate) fn update_artifacts(&mut self) {
        if self.outcome.is_some() {
            return;
        }
        for artifact in &mut self.state.artifacts {
            let mut present = [false; 2];
            let Coord { x, y } = artifact.pos;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let (Some(x), Some(y)) = (x.checked_add_signed(dx), y.checked_add_signed(dy))
                    else {
                        continue;
                    };
                    if let Some(Some(Item::Dino(id))) = self.state.items.get(Coord::new(x, y)) {
                        let bot = &self.bots[*id];
                        if bot.as_dino().is_some_and(|dino| dino.health > 0) {
                            present[bot.team().0 as usize] = true;
                        }
                    }
                }
            }
            // The incumbent wins a contest while any friendly dino is touching.
            // An empty hill retains its last owner; no periodic points are earned.
            if artifact.owner.is_some_and(|owner| present[owner as usize]) {
                continue;
            }
            match present {
                [true, false] => artifact.owner = Some(0),
                [false, true] => artifact.owner = Some(1),
                _ => {}
            }
        }
    }
}
