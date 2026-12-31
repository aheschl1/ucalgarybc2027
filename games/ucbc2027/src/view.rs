//! What leaves the game: query replies and the replay snapshot. Ids are plain
//! integers here, as the bot's handle has them.

use schemars::JsonSchema;
use serde::Serialize;

use crate::artifacts::{ArtifactKind, Buffs};
use crate::coord::Coord;
use crate::map::Environment;

/// What is on a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ItemView {
    Dino { id: u64, team: u32, level: u32 },
    Fossil { id: u64 },
}

/// A bot: in `me` replies and the snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UnitView {
    Lab {
        id: u64,
        /// Top-left of its four tiles.
        origin: Coord,
        health: u32,
        vision: usize,
    },
    Dino {
        id: u64,
        pos: Coord,
        level: u32,
        health: u32,
        held: Option<ItemView>,
        vision: usize,
    },
}

/// Where a dropped item went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Dropped {
    /// Left on the tile.
    Placed,
    /// Into your lab; the number of fossils currently stored there.
    Deposited { fossils: u32 },
}

/// The dino a spawn created.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Spawned {
    pub bot_id: u64,
    pub at: Coord,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct UnitEntry {
    pub team: u32,
    #[serde(flatten)]
    pub unit: UnitView,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TeamView {
    pub bones: u32,
    /// Currently stored in the lab; decreases when fossils are withdrawn or stolen.
    pub fossils: u32,
    /// Artifacts currently controlled; no per-tick income is awarded for these.
    #[serde(default)]
    pub artifacts: u32,
    /// Bones plus the end-game value of currently controlled artifacts.
    #[serde(default)]
    pub points: u32,
    #[serde(default)]
    pub buffs: Buffs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ArtifactView {
    pub pos: Coord,
    /// Legacy untyped artifacts are attack artifacts.
    #[serde(default)]
    pub kind: ArtifactKind,
    /// None until the first dino claims this hill. Ownership persists when empty.
    pub owner: Option<u32>,
}

/// The whole set after a tick.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Snapshot {
    pub tick: u32,
    /// Rows of tiles, `environment[y][x]`.
    pub environment: Vec<Vec<Environment>>,
    /// Units in step order, including a destroyed lab at zero health in the final snapshot.
    pub units: Vec<UnitEntry>,
    /// Fossils lying on the board.
    pub fossils: Vec<Coord>,
    /// Artifacts/beacons and their current controlling teams.
    #[serde(default)]
    pub artifacts: Vec<ArtifactView>,
    /// Indexed by team.
    pub teams: Vec<TeamView>,
}
