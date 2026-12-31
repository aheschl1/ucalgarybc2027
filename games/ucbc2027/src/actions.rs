//! Each action checks everything before it changes anything, so a refused action
//! leaves the set as it was.

use ucbc_engine::{ActionError, BotId, Outcome, TeamId};

use crate::coord::Coord;
use crate::damage;
use crate::game::{SplitTarget, Ucbc2027};
use crate::healing::{self, HealQuote};
use crate::map::Environment;
use crate::movement;
use crate::rules;
use crate::state::Item;
use crate::unit::{Dino, Unit};
use crate::view::{Dropped, ItemView, Spawned};

fn invalid(message: &str) -> ActionError {
    ActionError::Invalid(message.into())
}

impl Ucbc2027 {
    pub(crate) fn check_heal(
        &self,
        bot: BotId,
        amount: Option<u32>,
    ) -> Result<HealQuote, ActionError> {
        let unit = &self.bots[bot];
        let dino = unit
            .as_dino()
            .ok_or_else(|| invalid("only a dino can heal itself"))?;
        if self.turn.acted || self.turn.healed {
            return Err(invalid("healing requires an unused full turn"));
        }
        let amount = amount.unwrap_or(1);
        if amount == 0 {
            return Err(invalid("healing amount must be at least 1"));
        }
        if dino.health >= rules::DINO_MAX_HEALTH {
            return Err(invalid("already at maximum health"));
        }
        healing::quote(
            dino.health,
            rules::DINO_MAX_HEALTH,
            amount,
            self.state.team(unit.team()).bones,
            rules::HEAL_COST,
            rules::HEAL_PER_COST,
        )
        .ok_or_else(|| invalid("not enough bones for healing"))
    }

    pub(crate) fn heal(&mut self, bot: BotId, amount: Option<u32>) -> Result<u32, ActionError> {
        let quote = self.check_heal(bot, amount)?;
        let team = self.bots[bot].team();
        self.bots[bot].as_dino_mut().expect("checked above").health += quote.health;
        self.state.team_mut(team).bones -= quote.cost;
        self.turn.healed = true;
        Ok(quote.health)
    }

    pub(crate) fn spawn(&mut self, bot: BotId, at: Coord) -> Result<Spawned, ActionError> {
        let team = self.bots[bot].team();
        let lab = self.bots[bot]
            .as_lab()
            .ok_or_else(|| invalid("only a lab can spawn"))?;
        if self.turn.spawned {
            return Err(invalid("already spawned this turn"));
        }
        if !lab.borders(at) {
            return Err(invalid("must spawn next to the lab"));
        }
        if !self.state.is_free(at) {
            return Err(invalid("the tile is not free"));
        }
        let cost = self.spawn_cost(team);
        if self.state.team(team).bones < cost {
            return Err(invalid("not enough bones"));
        }
        let dino = Dino::new(at);
        self.state.team_mut(team).bones -= cost;
        let id = self.bots.spawn(team, Unit::Dino(dino));
        self.state.items[at] = Some(Item::Dino(id));
        self.turn.spawned = true;
        Ok(Spawned { bot_id: id.0, at })
    }

    /// Read-only validation shared by move and can_move.
    pub(crate) fn check_move(&self, bot: BotId, to: Coord) -> Result<(), ActionError> {
        let dino = self.bots[bot]
            .as_dino()
            .ok_or_else(|| invalid("only a dino can move"))?;
        if self.turn.moved {
            return Err(invalid("already moved this turn"));
        }
        movement::validate_move(
            dino.pos,
            to,
            self.dino_stats(bot).expect("checked above").move_range,
            self.state.map.width(),
            self.state.map.height(),
            |at| self.state.is_free(at),
        )
        .map_err(|error| invalid(&error.to_string()))
    }

    pub(crate) fn move_to(&mut self, bot: BotId, to: Coord) -> Result<Coord, ActionError> {
        self.check_move(bot, to)?;
        let dino = self.bots[bot].as_dino_mut().expect("checked above");
        self.state.items[to] = self.state.items[dino.pos].take();
        dino.pos = to;
        self.turn.moved = true;
        Ok(to)
    }

    pub(crate) fn grab(&mut self, bot: BotId, at: Coord) -> Result<ItemView, ActionError> {
        let dino = self.bots[bot]
            .as_dino_mut()
            .ok_or_else(|| invalid("only a dino can grab"))?;
        if dino.held.is_some() {
            return Err(invalid("already holding something"));
        }
        if dino.pos.dist(at) > dino.stats().action_range {
            return Err(invalid("out of range"));
        }
        let item = match self.state.map.env(at) {
            None => return Err(invalid("off the board")),
            Some(Environment::Lab { team }) => {
                let fossil = self
                    .state
                    .team_mut(TeamId(team))
                    .take_fossil()
                    .ok_or_else(|| invalid("the lab has no stored fossils"))?;
                Item::Fossil(fossil)
            }
            Some(_) => {
                let item = self.state.items[at].ok_or_else(|| invalid("nothing there"))?;
                if !item.carriable() {
                    return Err(invalid("cannot carry that"));
                }
                self.state.items[at] = None;
                item
            }
        };
        dino.held = Some(item);
        Ok(self.item_view(item))
    }

    pub(crate) fn drop(&mut self, bot: BotId, at: Coord) -> Result<Dropped, ActionError> {
        let team = self.bots[bot].team();
        let dino = self.bots[bot]
            .as_dino_mut()
            .ok_or_else(|| invalid("only a dino can drop"))?;
        let Some(item) = dino.held else {
            return Err(invalid("holding nothing"));
        };
        if dino.pos.dist(at) > dino.stats().action_range {
            return Err(invalid("out of range"));
        }
        let deposit = match self.state.map.env(at) {
            None => return Err(invalid("off the board")),
            Some(Environment::Lab { team: owner }) if owner != team.0 => {
                return Err(invalid("not your lab"));
            }
            Some(Environment::Lab { .. }) => match item {
                Item::Fossil(id) => Some(id),
                _ => return Err(invalid("only fossils go in the lab")),
            },
            Some(_) if !self.state.is_free(at) => return Err(invalid("the tile is not free")),
            Some(_) => None,
        };
        dino.held = None;
        if let Some(fossil) = deposit {
            let team = self.state.team_mut(team);
            team.deposit_fossil(fossil);
            Ok(Dropped::Deposited {
                fossils: team.fossil_count(),
            })
        } else {
            self.state.items[at] = Some(item);
            Ok(Dropped::Placed)
        }
    }

    pub(crate) fn check_merge(&self, bot: BotId, target: BotId) -> Result<(), ActionError> {
        let team = self.bots[bot].team();
        let dino = self.bots[bot]
            .as_dino()
            .ok_or_else(|| invalid("only a dino can merge"))?;
        if self.turn.merges_or_splits >= rules::MERGES_OR_SPLITS_PER_TURN {
            return Err(invalid("already merged or split this turn"));
        }
        if target == bot {
            return Err(invalid("cannot merge with itself"));
        }
        let other = self
            .bots
            .get(target)
            .ok_or_else(|| invalid("no such bot"))?;
        if other.team() != team {
            return Err(invalid("not your team"));
        }
        let other = other
            .as_dino()
            .ok_or_else(|| invalid("can only merge with a dino"))?;
        if dino.pos.dist(other.pos) > dino.stats().action_range {
            return Err(invalid("out of range"));
        }
        if dino.level.checked_add(other.level).is_none() {
            return Err(invalid("combined level exceeds the supported limit"));
        }
        Ok(())
    }

    pub(crate) fn merge(&mut self, bot: BotId, target: BotId) -> Result<BotId, ActionError> {
        self.check_merge(bot, target)?;
        let other = self.bots[target].as_dino().expect("checked above");
        let (at, level, health, held) = (other.pos, other.level, other.health, other.held);
        self.bots.remove(target);
        let dino = self.bots[bot].as_dino_mut().expect("checked above");
        let from = dino.pos;
        dino.pos = at;
        dino.level += level;
        dino.health = dino
            .health
            .saturating_add(health)
            .min(rules::DINO_MAX_HEALTH);
        let left = match held {
            Some(_) => std::mem::replace(&mut dino.held, held),
            None => None,
        };
        self.state.items[from] = left;
        self.state.items[at] = Some(Item::Dino(bot));
        self.turn.merges_or_splits += 1;
        Ok(bot)
    }

    pub(crate) fn check_split(&self, bot: BotId, target: SplitTarget) -> Result<(), ActionError> {
        let dino = self.bots[bot]
            .as_dino()
            .ok_or_else(|| invalid("only a dino can split"))?;
        if self.turn.merges_or_splits >= rules::MERGES_OR_SPLITS_PER_TURN {
            return Err(invalid("already merged or split this turn"));
        }
        if dino.level <= 1 {
            return Err(invalid("cannot split a level 1 dino"));
        }
        if target.level == 0 || target.level >= dino.level {
            return Err(invalid(
                "the new dino's level must be at least 1 and below this dino's",
            ));
        }
        let health = target.health.unwrap_or(dino.health / 2);
        if health == 0 || health >= dino.health {
            return Err(invalid(
                "the new dino's health must be at least 1 and below this dino's current health",
            ));
        }
        let at = target.at();
        if dino.pos.dist(at) > dino.stats().action_range {
            return Err(invalid("out of range"));
        }
        if !self.state.is_free(at) {
            return Err(invalid("the tile is not free"));
        }
        Ok(())
    }

    pub(crate) fn split(&mut self, bot: BotId, target: SplitTarget) -> Result<BotId, ActionError> {
        self.check_split(bot, target)?;
        let team = self.bots[bot].team();
        let dino = self.bots[bot].as_dino_mut().expect("checked above");
        dino.level -= target.level;
        let health = target.health.unwrap_or(dino.health / 2);
        // Default to an even split, with any odd point retained by the original.
        dino.health -= health;
        let at = target.at();
        let new = Dino {
            pos: at,
            level: target.level,
            health,
            held: None,
        };
        let id = self.bots.spawn(team, Unit::Dino(new));
        self.state.items[at] = Some(Item::Dino(id));
        self.turn.merges_or_splits += 1;
        Ok(id)
    }

    /// Why `bot` may not attack `target` now, if it may not. The attack action and
    /// the `can_attack` query both ask this.
    pub(crate) fn check_attack(&self, bot: BotId, target: BotId) -> Result<(), ActionError> {
        let team = self.bots[bot].team();
        let dino = self.bots[bot]
            .as_dino()
            .ok_or_else(|| invalid("only a dino can attack"))?;
        if self.turn.attacks >= rules::ATTACKS_PER_TURN {
            return Err(invalid("already attacked this turn"));
        }
        let other = self
            .bots
            .get(target)
            .ok_or_else(|| invalid("no such bot"))?;
        if other.team() == team {
            return Err(invalid("cannot attack your own team"));
        }
        if other.distance_from(dino.pos) > dino.stats().attack_range {
            return Err(invalid("out of range"));
        }
        if self.state.team(team).bones < rules::ATTACK_COST {
            return Err(invalid("not enough bones"));
        }
        Ok(())
    }

    /// Dino deaths drop carried items. A lab at zero health ends the game immediately;
    /// its zero-health record remains in the final snapshot for replay inspection.
    pub(crate) fn attack(&mut self, bot: BotId, target: BotId) -> Result<(), ActionError> {
        self.check_attack(bot, target)?;
        let team = self.bots[bot].team();
        let attacker_level = self.bots[bot].as_dino().expect("checked above").level;
        let amount = match &*self.bots[target] {
            Unit::Dino(other) => damage::damage_with_bonuses(
                attacker_level,
                other.level,
                self.state.buffs(team).attack,
                self.state.buffs(self.bots[target].team()).defense,
            ),
            // Deliberately bypass all dino damage formulas, armor, and artifact buffs.
            Unit::Lab(_) => attacker_level,
        };
        self.state.team_mut(team).bones -= rules::ATTACK_COST;
        self.turn.attacks += 1;
        match &mut *self.bots[target] {
            Unit::Dino(other) => {
                other.health = other.health.saturating_sub(amount);
                if other.health == 0 {
                    self.state.clear_dino(other);
                    self.bots.remove(target);
                }
            }
            // bypass all dino damage formulas, armor, and artifact buffs.
            Unit::Lab(lab) => {
                lab.health = lab.health.saturating_sub(amount);
                if lab.health == 0 {
                    self.outcome = Some(Outcome::win(team).with_detail("lab destroyed"));
                }
            }
        }
        Ok(())
    }
}
