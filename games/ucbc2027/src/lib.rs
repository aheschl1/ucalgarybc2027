//! The UCBC 2027 competition game.

mod actions;
mod artifacts;
mod coord;
pub mod damage;
pub mod economy;
mod game;
mod grid;
mod healing;
mod map;
mod movement;
pub mod rules;
mod state;
mod unit;
mod view;

pub use artifacts::{ArtifactKind, Buffs};
pub use coord::Coord;
pub use game::{Action, Queries, Ucbc2027};
pub use map::{Environment, proto};
pub use unit::Stats;
pub use view::{Dropped, ItemView, Snapshot, Spawned, TeamView, UnitEntry, UnitView};
