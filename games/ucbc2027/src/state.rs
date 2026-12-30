use ucbc_engine::{BotId, TeamId};

use crate::coord::Coord;
use crate::grid::Grid;
use crate::map::Map;
use crate::rules;
use crate::unit::Dino;

/// A fossil's identity for the set, preserved on the ground, while carried, and
/// through lab deposits, withdrawals, theft, and recovery after death.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FossilId(pub u64);

/// The one movable thing a tile can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Dino(BotId),
    Fossil(FossilId),
}

impl Item {
    /// Whether a dino can pick it up.
    pub fn carriable(self) -> bool {
        matches!(self, Item::Fossil(_))
    }
}

pub struct TeamState {
    pub bones: u32,
    /// Actual fossils stored in this team's sole lab, not a lifetime collection count.
    lab_inventory: Vec<FossilId>,
}

impl TeamState {
    pub fn new() -> Self {
        Self {
            bones: rules::START_BONES,
            lab_inventory: Vec::new(),
        }
    }

    pub fn points(&self) -> u32 {
        self.bones
    }

    pub fn fossil_count(&self) -> u32 {
        // A map has at most MAX_SIDE² fossils, and actions only move existing IDs.
        self.lab_inventory.len() as u32
    }

    pub fn deposit_fossil(&mut self, fossil: FossilId) {
        self.lab_inventory.push(fossil);
    }

    /// Take the most recently deposited fossil; all four lab tiles share this inventory.
    pub fn take_fossil(&mut self) -> Option<FossilId> {
        self.lab_inventory.pop()
    }

    /// Bones the team earns per tick.
    pub fn income(&self) -> u32 {
        rules::BASE_INCOME + rules::INCOME_PER_FOSSIL * self.fossil_count()
    }
}

/// Everything about a set except the bots' own data, which is in the `BotManager`.
pub struct State {
    pub tick: u32,
    pub map: Map,
    pub items: Grid<Option<Item>>,
    /// Indexed by team.
    pub teams: Vec<TeamState>,
}

impl State {
    /// The map's fossils laid out and numbered in the map's order, and a fresh team
    /// for each of its labs.
    pub fn new(map: Map) -> Self {
        let mut items = Grid::filled(map.width(), map.height(), None);
        for (id, &at) in map.fossils().iter().enumerate() {
            items[at] = Some(Item::Fossil(FossilId(id as u64)));
        }
        let teams = (0..map.teams()).map(|_| TeamState::new()).collect();
        Self {
            tick: 0,
            map,
            items,
            teams,
        }
    }

    /// On the board, walkable, and nothing on it.
    pub fn is_free(&self, at: Coord) -> bool {
        self.map.walkable(at) && self.items.get(at) == Some(&None)
    }

    /// Clears the dino's tile, leaving whatever it held there. The caller removes
    /// the bot itself.
    pub fn clear_dino(&mut self, dino: &Dino) {
        self.items[dino.pos] = dino.held;
    }

    pub fn team_ids(&self) -> Vec<TeamId> {
        (0..self.teams.len() as u32).map(TeamId).collect()
    }

    pub fn team(&self, team: TeamId) -> &TeamState {
        &self.teams[team.0 as usize]
    }

    pub fn team_mut(&mut self, team: TeamId) -> &mut TeamState {
        &mut self.teams[team.0 as usize]
    }
}
