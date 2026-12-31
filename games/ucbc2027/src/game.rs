use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use ucbc_engine::{
    ActionError, Answer, BotFailure, BotId, BotManager, EngineError, Game, GameStatus, Outcome,
    QueryError, Request, SetSetup, TeamId,
};

use crate::artifacts::{ArtifactKind, Buffs};
use crate::coord::Coord;
use crate::economy;
use crate::map::{Environment, Map};
use crate::state::{Item, State};
use crate::unit::{Lab, Stats, Unit};
use crate::view::{Dropped, ItemView, Snapshot, Spawned, TeamView, UnitEntry, UnitView};

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Queries {
    Me(Request<(), UnitView>),
    /// Your current HP. Enemy health is not exposed by this query.
    Health(Request<(), u32>),
    /// Your HP cap (50 for dinos, 100 for labs with the default rules).
    MaxHealth(Request<(), u32>),
    /// Bones per healing charge; tune HEAL_COST in the rules.
    HealCost(Request<(), u32>),
    /// HP per healing charge; tune HEAL_PER_COST in the rules.
    HealPerCost(Request<(), u32>),
    /// Current HP of a visible friendly dino. Enemy dinos and labs are rejected.
    HealthOf(Request<Target, u32>),
    Bones(Request<(), u32>),
    /// Next spawn price based on your living dinos' combined level, excluding labs.
    SpawnCost(Request<(), u32>),
    /// Fossils currently stored in your team's lab, not carried or collected historically.
    Fossils(Request<(), u32>),
    /// Number of artifacts/beacons currently controlled by your team.
    Artifacts(Request<(), u32>),
    /// Current bones plus the end-game value of artifacts controlled now.
    Points(Request<(), u32>),
    /// Owner of a visible artifact/beacon tile, or null if never claimed.
    ArtifactOwner(Request<Coord, Option<u32>>),
    /// Type of a visible artifact: attack, defense, sight, or movement.
    ArtifactKind(Request<Coord, ArtifactKind>),
    /// Additive artifact bonuses currently applying to all your team's dinos.
    Buffs(Request<(), Buffs>),
    /// Your dino's effective stats/ranges, including artifacts. Labs cannot use this.
    Stats(Request<(), Stats>),
    Item(Request<Coord, Option<ItemView>>),
    Environment(Request<Coord, Environment>),
    /// Bot ID of the lab on a visible lab tile; use it with can_attack/attack.
    LabId(Request<Coord, u64>),
    Width(Request<(), usize>),
    Height(Request<(), usize>),
    /// Whether a move to this tile is legal now, without using movement or changing state.
    CanMove(Request<Coord, bool>),
    CanMerge(Request<Target, bool>),
    CanSplit(Request<SplitTarget, bool>),
    CanAttack(Request<Target, bool>),
    /// Whether self-healing can restore HP now, without spending anything.
    CanHeal(Request<Heal, bool>),
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Noop(Request<(), ()>),
    Spawn(Request<Coord, Spawned>),
    /// Move to a free tile reachable within movement range, without crossing occupied or blocked cells.
    Move(Request<Coord, Coord>),
    /// Take a ground item or one stored fossil from any lab tile within action range.
    Grab(Request<Coord, ItemView>),
    Drop(Request<Coord, Dropped>),
    Merge(Request<Target, UnitView>),
    Split(Request<SplitTarget, UnitView>),
    /// Attack an enemy dino or lab. Labs take damage equal to attacker level, ignoring buffs.
    Attack(Request<Target, ()>),
    /// Heal yourself (default 1 HP), using your entire turn. Returns actual HP restored.
    Heal(Request<Heal, u32>),
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
pub struct Heal {
    /// HP requested, not number of charges. Omit or pass null for 1 HP.
    pub amount: Option<u32>,
}

/// Another bot, by the id from `item` for dinos or `lab_id` for labs.
#[derive(Deserialize, JsonSchema)]
pub struct Target {
    pub bot_id: u64,
}

/// A split: the new dino's tile, level, and optional health allocation.
#[derive(Clone, Copy, Deserialize, JsonSchema)]
pub struct SplitTarget {
    pub x: usize,
    pub y: usize,
    pub level: u32,
    /// Explicit health allocation; the original keeps the remainder, both at least 1.
    /// Omit or use null to split health evenly; the original keeps any odd point.
    pub health: Option<u32>,
}

impl SplitTarget {
    pub fn at(self) -> Coord {
        Coord::new(self.x, self.y)
    }
}

pub struct Ucbc2027 {
    pub(crate) bots: BotManager<Unit>,
    pub(crate) state: State,
    pub(crate) turn: Turn,
    /// Latched on lab destruction or forfeit; later cleanup cannot change the winner.
    pub(crate) outcome: Option<Outcome>,
    seed: u64,
}

/// What the stepping bot has used of its turn. It belongs to the step, not the bot.
#[derive(Default)]
pub(crate) struct Turn {
    /// Any successful non-noop action, including free inventory actions.
    pub acted: bool,
    /// Healing locks every other non-noop action until the next step.
    pub healed: bool,
    pub spawned: bool,
    pub moved: bool,
    /// Merges and splits together.
    pub merges_or_splits: u32,
    pub attacks: u32,
}

impl Ucbc2027 {
    pub(crate) fn dino_stats(&self, bot: BotId) -> Option<Stats> {
        let unit = &self.bots[bot];
        let mut stats = unit.as_dino()?.stats();
        let buffs = self.state.buffs(unit.team());
        stats.attack = stats.attack.saturating_add(buffs.attack);
        stats.defense = stats.defense.saturating_add(buffs.defense);
        stats.vision = stats.vision.saturating_add(buffs.sight as usize);
        stats.move_range = stats.move_range.saturating_add(buffs.movement as usize);
        Some(stats)
    }

    fn vision(&self, bot: BotId) -> usize {
        self.dino_stats(bot)
            .map_or_else(|| self.bots[bot].vision(), |stats| stats.vision)
    }

    /// Derive from live bots so every removal path immediately updates pricing,
    /// without keeping a separate counter in sync across deaths, merges, and splits.
    pub(crate) fn spawn_cost(&self, team: TeamId) -> u32 {
        let army_level = self
            .bots
            .ids()
            .into_iter()
            .map(|id| &self.bots[id])
            .filter(|bot| bot.team() == team)
            .filter_map(|bot| bot.as_dino())
            .filter(|dino| dino.health > 0)
            .fold(0u64, |total, dino| {
                total.saturating_add(u64::from(dino.level))
            });
        economy::spawn_cost(army_level)
    }

    pub(crate) fn item_view(&self, item: Item) -> ItemView {
        match item {
            Item::Dino(id) => {
                let bot = &self.bots[id];
                let Unit::Dino(dino) = &**bot else {
                    unreachable!("bot {id} on the board is not a dino")
                };
                ItemView::Dino {
                    id: id.0,
                    team: bot.team().0,
                    level: dino.level,
                }
            }
            Item::Fossil(id) => ItemView::Fossil { id: id.0 },
        }
    }

    pub(crate) fn unit_view(&self, bot: BotId) -> UnitView {
        let unit = &*self.bots[bot];
        match unit {
            Unit::Lab(lab) => UnitView::Lab {
                id: bot.0,
                origin: lab.origin,
                health: lab.health,
                vision: self.vision(bot),
            },
            Unit::Dino(dino) => UnitView::Dino {
                id: bot.0,
                pos: dino.pos,
                level: dino.level,
                health: dino.health,
                held: dino.held.map(|item| self.item_view(item)),
                vision: self.vision(bot),
            },
        }
    }

    /// The team's highest dino level, 0 with no dinos.
    fn top_level(&self, team: TeamId) -> u32 {
        self.bots
            .ids()
            .into_iter()
            .map(|id| &self.bots[id])
            .filter(|bot| bot.team() == team)
            .filter_map(|bot| bot.as_dino())
            .map(|dino| dino.level)
            .max()
            .unwrap_or(0)
    }
}

/// The teams in `field` with the highest `score`.
fn most(field: Vec<TeamId>, score: impl Fn(TeamId) -> u32) -> Vec<TeamId> {
    let top = field.iter().map(|&team| score(team)).max();
    field
        .into_iter()
        .filter(|&team| Some(score(team)) == top)
        .collect()
}

/// The set's map from `game_config`, `{"maps": ["<a map file in base64>", ...]}`: one map
/// plays every set, otherwise set `i` plays `maps[i]`. Without `maps`, the standard one.
fn map_from(config: Option<&Value>, set_index: u32) -> Result<Map, EngineError> {
    let Some(maps) = config.and_then(|c| c.get("maps")) else {
        return Ok(Map::standard());
    };
    let bad = |why: String| EngineError::Config(format!("game_config.maps: {why}"));
    let maps = maps
        .as_array()
        .ok_or_else(|| bad("expected a list of base64 strings".into()))?;
    let i = if maps.len() == 1 {
        0
    } else {
        set_index as usize
    };
    let map = maps.get(i).ok_or_else(|| {
        bad(format!(
            "set {set_index} has no map; give 1 map or one per set, got {}",
            maps.len()
        ))
    })?;
    let bad = |why: String| EngineError::Config(format!("game_config.maps[{i}]: {why}"));
    let bytes = map
        .as_str()
        .ok_or_else(|| bad("expected a base64 string".into()))
        .and_then(|s| BASE64.decode(s).map_err(|e| bad(e.to_string())))?;
    Map::decode(&bytes).map_err(|e| bad(e.to_string()))
}

impl Game for Ucbc2027 {
    const NAME: &'static str = "ucbc2027";
    type Query = Queries;
    type Action = Action;
    type Snapshot = Snapshot;
    type Bot = Unit;

    fn create(setup: &SetSetup) -> Result<Self, EngineError> {
        if setup.teams.len() != 2 {
            return Err(EngineError::Config(format!(
                "ucbc2027 needs exactly 2 teams, got {}",
                setup.teams.len()
            )));
        }
        let map = map_from(setup.game_config.as_ref(), setup.set_index)?;
        let mut bots = BotManager::new();
        // In step order, so the first team's lab steps first.
        for &team in &setup.teams {
            bots.spawn(team, Unit::Lab(Lab::new(map.lab(team))));
        }
        Ok(Self {
            bots,
            state: State::new(map),
            turn: Turn::default(),
            outcome: None,
            seed: setup.seed,
        })
    }

    fn bots(&self) -> &BotManager<Unit> {
        &self.bots
    }

    fn bots_mut(&mut self) -> &mut BotManager<Unit> {
        &mut self.bots
    }

    fn handle_query(&self, bot: BotId, query: Queries) -> Result<Answer, QueryError> {
        let off_board = |at: Coord| QueryError::Rejected(format!("{at} is off the board"));
        let unseen = |at: Coord| QueryError::Rejected(format!("{at} is out of vision"));
        let sees = |at: Coord| {
            if self.bots[bot].as_dino().is_some() {
                self.bots[bot].distance_from(at) <= self.vision(bot)
            } else {
                self.bots[bot].sees(at)
            }
        };
        match query {
            Queries::Me(q) => Ok(q.reply(self.unit_view(bot))),
            Queries::Health(q) => Ok(q.reply(match &*self.bots[bot] {
                Unit::Dino(dino) => dino.health,
                Unit::Lab(lab) => lab.health,
            })),
            Queries::HealCost(q) => Ok(q.reply(crate::rules::HEAL_COST.get())),
            Queries::HealPerCost(q) => Ok(q.reply(crate::rules::HEAL_PER_COST.get())),
            Queries::MaxHealth(q) => Ok(q.reply(if self.bots[bot].as_dino().is_some() {
                crate::rules::DINO_MAX_HEALTH
            } else {
                crate::rules::LAB_HEALTH
            })),
            Queries::HealthOf(q) => {
                let target = self.bots.get(BotId(q.bot_id)).ok_or_else(|| {
                    QueryError::Rejected("no visible friendly dino with that id".into())
                })?;
                if target.team() != self.bots[bot].team() {
                    return Err(QueryError::Rejected(
                        "no visible friendly dino with that id".into(),
                    ));
                }
                let dino = target
                    .as_dino()
                    .filter(|dino| sees(dino.pos))
                    .ok_or_else(|| {
                        QueryError::Rejected("no visible friendly dino with that id".into())
                    })?;
                Ok(q.reply(dino.health))
            }
            Queries::Bones(q) => Ok(q.reply(self.state.team(self.bots[bot].team()).bones)),
            Queries::SpawnCost(q) => Ok(q.reply(self.spawn_cost(self.bots[bot].team()))),
            Queries::Fossils(q) => {
                Ok(q.reply(self.state.team(self.bots[bot].team()).fossil_count()))
            }
            Queries::Artifacts(q) => Ok(q.reply(self.state.artifact_count(self.bots[bot].team()))),
            Queries::Points(q) => Ok(q.reply(self.state.points(self.bots[bot].team()))),
            Queries::Buffs(q) => Ok(q.reply(self.state.buffs(self.bots[bot].team()))),
            Queries::Stats(q) => Ok(q.reply(
                self.dino_stats(bot)
                    .ok_or_else(|| QueryError::Rejected("only a dino has combat stats".into()))?,
            )),
            Queries::ArtifactKind(q) => {
                let env = self.state.map.env(*q).ok_or_else(|| off_board(*q))?;
                if !sees(*q) {
                    return Err(unseen(*q));
                }
                if env != Environment::Artifact {
                    return Err(QueryError::Rejected(format!(
                        "{} is not an artifact tile",
                        *q
                    )));
                }
                let artifact = self
                    .state
                    .artifacts
                    .iter()
                    .find(|artifact| artifact.pos == *q)
                    .expect("every artifact tile has ownership state");
                Ok(q.reply(artifact.kind))
            }
            Queries::ArtifactOwner(q) => {
                let env = self.state.map.env(*q).ok_or_else(|| off_board(*q))?;
                if !sees(*q) {
                    return Err(unseen(*q));
                }
                if env != Environment::Artifact {
                    return Err(QueryError::Rejected(format!(
                        "{} is not an artifact tile",
                        *q
                    )));
                }
                let artifact = self
                    .state
                    .artifacts
                    .iter()
                    .find(|artifact| artifact.pos == *q)
                    .expect("every artifact tile has ownership state");
                Ok(q.reply(artifact.owner))
            }
            Queries::Item(q) => {
                let item = self.state.items.get(*q).ok_or_else(|| off_board(*q))?;
                if !sees(*q) {
                    return Err(unseen(*q));
                }
                Ok(q.reply(item.map(|item| self.item_view(item))))
            }
            Queries::Environment(q) => {
                let env = self.state.map.env(*q).ok_or_else(|| off_board(*q))?;
                if !sees(*q) {
                    return Err(unseen(*q));
                }
                Ok(q.reply(env))
            }
            // checks for a lab tile and returns the bot id of the lab on it, if any. The bot must be visible or this doesn't work.
            Queries::LabId(q) => {
                let env = self.state.map.env(*q).ok_or_else(|| off_board(*q))?;
                if !sees(*q) {
                    return Err(unseen(*q));
                }
                let Environment::Lab { team } = env else {
                    return Err(QueryError::Rejected(format!("{} is not a lab tile", *q)));
                };
                let id = self
                    .bots
                    .ids()
                    .into_iter()
                    .find(|&id| {
                        self.bots[id].team() == TeamId(team) && self.bots[id].as_lab().is_some()
                    })
                    .ok_or_else(|| QueryError::Rejected("no lab at this tile".into()))?;
                Ok(q.reply(id.0))
            }
            Queries::Width(q) => Ok(q.reply(self.state.map.width())),
            Queries::Height(q) => Ok(q.reply(self.state.map.height())),
            Queries::CanMove(q) => Ok(q.reply(
                self.outcome.is_none() && !self.turn.healed && self.check_move(bot, *q).is_ok(),
            )),
            Queries::CanMerge(q) => Ok(q.reply(
                self.outcome.is_none()
                    && !self.turn.healed
                    && self.check_merge(bot, BotId(q.bot_id)).is_ok(),
            )),
            Queries::CanSplit(q) => Ok(q.reply(
                self.outcome.is_none() && !self.turn.healed && self.check_split(bot, *q).is_ok(),
            )),
            Queries::CanAttack(q) => Ok(q.reply(
                self.outcome.is_none()
                    && !self.turn.healed
                    && self.check_attack(bot, BotId(q.bot_id)).is_ok(),
            )),
            Queries::CanHeal(q) => {
                Ok(q.reply(self.outcome.is_none() && self.check_heal(bot, q.amount).is_ok()))
            }
        }
    }

    fn apply_action(&mut self, bot: BotId, action: Action) -> Result<Answer, ActionError> {
        if self.outcome.is_some() {
            return Err(ActionError::SetOver);
        }
        let noop = matches!(&action, Action::Noop(_));
        if self.turn.healed && !noop {
            return Err(ActionError::Invalid("healing used the entire turn".into()));
        }
        let answer = match action {
            Action::Noop(a) => a.reply(()),
            Action::Spawn(a) => a.reply(self.spawn(bot, *a)?),
            Action::Move(a) => a.reply(self.move_to(bot, *a)?),
            Action::Grab(a) => a.reply(self.grab(bot, *a)?),
            Action::Drop(a) => a.reply(self.drop(bot, *a)?),
            Action::Merge(a) => {
                let id = self.merge(bot, BotId(a.bot_id))?;
                self.turn.acted = true;
                self.update_artifacts();
                // The reply must include sight gained or lost by this merge.
                return Ok(a.reply(self.unit_view(id)));
            }
            Action::Split(a) => {
                let id = self.split(bot, *a)?;
                self.turn.acted = true;
                self.update_artifacts();
                return Ok(a.reply(self.unit_view(id)));
            }
            Action::Attack(a) => a.reply(self.attack(bot, BotId(a.bot_id))?),
            Action::Heal(a) => a.reply(self.heal(bot, a.amount)?),
        };
        self.turn.acted |= !noop;
        self.update_artifacts();
        Ok(answer)
    }

    fn end_step(&mut self, _bot: BotId) {
        self.turn = Turn::default();
    }

    fn bot_failed(&mut self, bot: BotId, failure: &BotFailure) {
        self.turn = Turn::default();
        match &*self.bots[bot] {
            Unit::Dino(dino) => self.state.clear_dino(dino),
            Unit::Lab(_) if self.outcome.is_none() => {
                let loser = self.bots[bot].team();
                let winner = self
                    .state
                    .team_ids()
                    .into_iter()
                    .find(|&team| team != loser)
                    .expect("the game has exactly two teams");
                self.outcome = Some(Outcome::forfeit(
                    winner,
                    format!("team {loser} lab failed: {}", failure.detail()),
                ));
            }
            Unit::Lab(_) => {} // Cleanup must never overturn a completed result.
        }
        // Dino cleanup has already cleared its tile; the engine removes the bot next.
        self.update_artifacts();
    }

    fn end_tick(&mut self) {
        if self.outcome.is_some() {
            return;
        }
        for team in &mut self.state.teams {
            team.bones += team.income();
        }
        self.state.tick += 1;
    }

    fn status(&self) -> GameStatus {
        match &self.outcome {
            Some(outcome) => GameStatus::Complete(outcome.clone()),
            None => GameStatus::InProgress,
        }
    }

    /// Most points wins, then most fossils currently in the lab, then the highest level dino,
    /// then a coin toss.
    fn tick_limit(&self, _max_ticks: u32) -> Outcome {
        if let Some(outcome) = &self.outcome {
            return outcome.clone();
        }
        let field = self.state.team_ids();
        let field = most(field, |team| self.state.points(team));
        if let [winner] = field[..] {
            return Outcome::win(winner).with_detail("most points");
        }
        let field = most(field, |team| self.state.team(team).fossil_count());
        if let [winner] = field[..] {
            return Outcome::win(winner).with_detail("most fossils");
        }
        let field = most(field, |team| self.top_level(team));
        if let [winner] = field[..] {
            return Outcome::win(winner).with_detail("highest level dino");
        }
        let winner = field[(self.seed % field.len() as u64) as usize];
        Outcome::win(winner).with_detail("coin toss")
    }

    fn snapshot(&self) -> Snapshot {
        let state = &self.state;
        Snapshot {
            tick: state.tick,
            environment: state.map.rows().map(<[_]>::to_vec).collect(),
            units: self
                .bots
                .ids()
                .into_iter()
                .map(|id| UnitEntry {
                    team: self.bots[id].team().0,
                    unit: self.unit_view(id),
                })
                .collect(),
            fossils: state
                .items
                .iter()
                .filter(|&(_, item)| matches!(item, Some(Item::Fossil(_))))
                .map(|(at, _)| at)
                .collect(),
            artifacts: state.artifacts.clone(),
            teams: state
                .teams
                .iter()
                .enumerate()
                .map(|(team, t)| TeamView {
                    bones: t.bones,
                    fossils: t.fossil_count(),
                    artifacts: state.artifact_count(TeamId(team as u32)),
                    points: state.points(TeamId(team as u32)),
                    buffs: state.buffs(TeamId(team as u32)),
                })
                .collect(),
        }
    }
}
