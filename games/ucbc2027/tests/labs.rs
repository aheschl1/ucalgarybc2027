//! Lab combat, exercised through the same queries/actions used by bot handles.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use prost::Message;
use serde_json::{Value, json};
use ucbc_2027::damage::damage;
use ucbc_2027::rules::{ATTACK_COST, LAB_HEALTH};
use ucbc_2027::{Ucbc2027, proto};
use ucbc_engine::{
    ActionError, BotFailure, BotId, DynGame, Game, GameStatus, Reason, SetSetup, TeamId,
};

const LAB0: BotId = BotId(0);
const LAB1: BotId = BotId(1);

// A simple map with two labs, each in a corner, and a single spawnable tile next to both labs.
fn game(teams: Vec<TeamId>) -> Box<dyn DynGame> {
    let rows = [
        "........", "........", ".LL.LL..", ".LL.LL..", "........", "........",
    ];
    let tiles = rows
        .concat()
        .chars()
        .map(|ch| proto::Tile {
            environment: if ch == 'L' {
                proto::Environment::Lab as i32
            } else {
                proto::Environment::Empty as i32
            },
            item: proto::Item::None as i32,
        })
        .collect();
    let map = proto::Map {
        width: 8,
        height: 6,
        tiles,
    };
    let setup = SetSetup::new(
        0,
        teams,
        0,
        Some(json!({"maps": [BASE64.encode(map.encode_to_vec())]})),
    );
    Box::new(Ucbc2027::create(&setup).unwrap())
}

fn query(g: &dyn DynGame, bot: BotId, payload: Value) -> Value {
    g.handle_query(bot, &payload).unwrap()
}

fn act(g: &mut dyn DynGame, bot: BotId, payload: Value) -> Value {
    g.apply_action(bot, &payload).unwrap()
}

fn health(g: &dyn DynGame, bot: BotId) -> u64 {
    query(g, bot, json!({"type": "me"}))["health"]
        .as_u64()
        .unwrap()
}

fn bones(g: &dyn DynGame, bot: BotId) -> u64 {
    query(g, bot, json!({"type": "bones"})).as_u64().unwrap()
}

fn fund(g: &mut dyn DynGame, lab: BotId, amount: u64) {
    while bones(g, lab) < amount {
        g.end_tick();
    }
}

fn walk(g: &mut dyn DynGame, dino: BotId, path: &[(u64, u64)]) {
    for &(x, y) in path {
        act(g, dino, json!({"type": "move", "x": x, "y": y}));
        g.end_step(dino);
    }
}

/// A team-0 dino of the requested level at (3, 2), next to both labs.
fn attacker(level: u32) -> (Box<dyn DynGame>, BotId) {
    let mut g = game(vec![TeamId(0), TeamId(1)]);
    let spawned = act(g.as_mut(), LAB0, json!({"type": "spawn", "x": 3, "y": 2}));
    g.end_step(LAB0);
    let dino = BotId(spawned["bot_id"].as_u64().unwrap());
    for _ in 1..level {
        let cost = query(g.as_ref(), LAB0, json!({"type": "spawn_cost"}))
            .as_u64()
            .unwrap();
        fund(g.as_mut(), LAB0, cost);
        let other = act(g.as_mut(), LAB0, json!({"type": "spawn", "x": 3, "y": 3}));
        g.end_step(LAB0);
        act(
            g.as_mut(),
            dino,
            json!({"type": "merge", "bot_id": other["bot_id"]}),
        );
        g.end_step(dino);
        walk(g.as_mut(), dino, &[(3, 2)]);
    }
    (g, dino)
}

fn hit(g: &mut dyn DynGame, attacker: BotId, target: BotId) {
    assert_eq!(
        query(
            g,
            attacker,
            json!({"type": "can_attack", "bot_id": target.0})
        ),
        json!(true)
    );
    act(g, attacker, json!({"type": "attack", "bot_id": target.0}));
}

#[test]
fn lab_hits_deal_exactly_attacker_level_not_the_dino_damage_formula() {
    for level in [1, 3, 7] {
        let (mut g, dino) = attacker(level);
        fund(g.as_mut(), LAB0, u64::from(ATTACK_COST));
        let before = bones(g.as_ref(), dino);
        hit(g.as_mut(), dino, LAB1);
        assert_eq!(health(g.as_ref(), LAB1), u64::from(LAB_HEALTH - level));
        assert_eq!(bones(g.as_ref(), dino), before - u64::from(ATTACK_COST));
        if level > 1 {
            assert_ne!(level, damage(level, 1));
        }
        let after = g.snapshot();
        assert_eq!(
            query(
                g.as_ref(),
                dino,
                json!({"type": "can_attack", "bot_id": LAB1.0})
            ),
            json!(false)
        );
        assert!(
            g.apply_action(dino, &json!({"type": "attack", "bot_id": LAB1.0}))
                .is_err()
        );
        assert_eq!(g.snapshot(), after);
    }
}

#[test]
fn attacks_from_opposite_corners_damage_the_same_pool() {
    let (mut g, dino) = attacker(3);
    hit(g.as_mut(), dino, LAB1);
    g.end_step(dino);
    walk(
        g.as_mut(),
        dino,
        &[(3, 1), (4, 1), (5, 1), (6, 1), (6, 2), (6, 3), (6, 4)],
    );
    // The origin (4, 2) is two away, but the nearest corner (5, 3) is one away.
    assert_eq!(
        query(g.as_ref(), dino, json!({"type": "lab_id", "x": 4, "y": 2})),
        json!(LAB1.0)
    );
    hit(g.as_mut(), dino, LAB1);
    assert_eq!(health(g.as_ref(), LAB1), u64::from(LAB_HEALTH - 6));
    assert_eq!(health(g.as_ref(), LAB0), u64::from(LAB_HEALTH));
}

#[test]
fn lab_id_is_visibility_limited_and_independent_of_team_and_spawn_order() {
    let mut g = game(vec![TeamId(1), TeamId(0)]);
    // Team 0's lab is bot 1 when the other team is scheduled first.
    let spawned = act(
        g.as_mut(),
        BotId(1),
        json!({"type": "spawn", "x": 3, "y": 2}),
    );
    g.end_step(BotId(1));
    let dino = BotId(spawned["bot_id"].as_u64().unwrap());
    let before = g.snapshot();
    for (x, y) in [(4, 2), (5, 2), (4, 3), (5, 3)] {
        assert_eq!(
            query(g.as_ref(), dino, json!({"type": "lab_id", "x": x, "y": y})),
            json!(0)
        );
    }
    assert!(
        g.handle_query(dino, &json!({"type": "lab_id", "x": 3, "y": 1}))
            .is_err()
    );
    assert!(
        g.handle_query(dino, &json!({"type": "lab_id", "x": 99, "y": 0}))
            .is_err()
    );
    assert_eq!(g.snapshot(), before, "looking up IDs is read-only");
    walk(g.as_mut(), dino, &[(3, 1), (2, 0), (1, 0), (0, 0)]);
    assert!(
        g.handle_query(dino, &json!({"type": "lab_id", "x": 4, "y": 2}))
            .is_err()
    );
    assert_eq!(
        query(g.as_ref(), dino, json!({"type": "lab_id", "x": 1, "y": 2})),
        json!(1)
    );
}

#[test]
fn invalid_lab_attacks_do_not_spend_bones_or_use_the_attack_budget() {
    let (mut g, dino) = attacker(1);
    let before = g.snapshot();
    for (actor, target) in [(LAB0, LAB1), (dino, LAB0), (dino, BotId(999))] {
        assert_eq!(
            query(
                g.as_ref(),
                actor,
                json!({"type": "can_attack", "bot_id": target.0})
            ),
            json!(false)
        );
        assert!(
            g.apply_action(actor, &json!({"type": "attack", "bot_id": target.0}))
                .is_err()
        );
        assert_eq!(g.snapshot(), before);
    }
    walk(g.as_mut(), dino, &[(3, 1), (2, 0)]);
    let before = g.snapshot();
    assert!(
        g.apply_action(dino, &json!({"type": "attack", "bot_id": LAB1.0}))
            .is_err()
    );
    assert_eq!(g.snapshot(), before);
    walk(g.as_mut(), dino, &[(3, 1), (3, 2)]);
    // Spend the remaining 40 bones on four valid spawns, leaving none for attacks.
    for (x, y) in [(0, 1), (1, 1), (2, 1), (0, 2)] {
        act(g.as_mut(), LAB0, json!({"type": "spawn", "x": x, "y": y}));
        g.end_step(LAB0);
    }
    let before = g.snapshot();
    assert_eq!(bones(g.as_ref(), LAB0), 0);
    assert_eq!(
        query(
            g.as_ref(),
            dino,
            json!({"type": "can_attack", "bot_id": LAB1.0})
        ),
        json!(false)
    );
    assert!(
        g.apply_action(dino, &json!({"type": "attack", "bot_id": LAB1.0}))
            .is_err()
    );
    assert_eq!(g.snapshot(), before);
    fund(g.as_mut(), LAB0, u64::from(ATTACK_COST));
    hit(g.as_mut(), dino, LAB1);
    assert_eq!(health(g.as_ref(), LAB1), u64::from(LAB_HEALTH - 1));
}

#[test]
fn destroying_a_lab_saturates_health_and_latches_an_immediate_win() {
    let (mut g, dino) = attacker(3);
    let hits = LAB_HEALTH.div_ceil(3);
    fund(g.as_mut(), LAB0, u64::from(hits * ATTACK_COST));
    assert!(bones(g.as_ref(), LAB0) < bones(g.as_ref(), LAB1));
    for hit_index in 1..=hits {
        hit(g.as_mut(), dino, LAB1);
        assert_eq!(
            health(g.as_ref(), LAB1),
            u64::from(LAB_HEALTH.saturating_sub(hit_index * 3))
        );
        if hit_index < hits {
            assert_eq!(g.status(), GameStatus::InProgress);
        }
        g.end_step(dino);
    }
    let GameStatus::Complete(outcome) = g.status() else {
        panic!("destroying a lab must end the set");
    };
    assert_eq!(outcome.winner, Some(TeamId(0)));
    assert_eq!(outcome.detail, "lab destroyed");
    assert_eq!(g.tick_limit(1000), outcome);
    let before = g.snapshot();
    for (actor, payload) in [
        (dino, json!({"type": "noop"})),
        (dino, json!({"type": "move", "x": 3, "y": 1})),
        (dino, json!({"type": "attack", "bot_id": LAB1.0})),
        (LAB1, json!({"type": "spawn", "x": 6, "y": 2})),
    ] {
        assert!(matches!(
            g.apply_action(actor, &payload),
            Err(ActionError::SetOver)
        ));
        assert_eq!(g.snapshot(), before);
    }
    assert_eq!(
        query(
            g.as_ref(),
            dino,
            json!({"type": "can_attack", "bot_id": LAB1.0})
        ),
        json!(false)
    );
    assert_eq!(
        query(
            g.as_ref(),
            dino,
            json!({"type": "can_move", "x": 3, "y": 1})
        ),
        json!(false)
    );
    g.end_tick();
    assert_eq!(
        g.snapshot(),
        before,
        "no income or extra ticks after the lethal hit"
    );
    // Runtime cleanup after the winning action cannot overturn the result.
    assert_eq!(
        query(g.as_ref(), dino, json!({"type": "can_heal"})),
        json!(false)
    );
    assert!(matches!(
        g.apply_action(dino, &json!({"type": "heal"})),
        Err(ActionError::SetOver)
    ));
    g.bot_failed(
        dino,
        &BotFailure::exception("test", "failure after winning"),
    );
    assert_eq!(g.status(), GameStatus::Complete(outcome.clone()));
    g.bot_failed(
        LAB0,
        &BotFailure::exception("RuntimeError", "late lab failure"),
    );
    assert_eq!(g.status(), GameStatus::Complete(outcome));
}

#[test]
fn lab_failures_forfeit_to_the_other_team_independent_of_bot_ids() {
    for teams in [vec![TeamId(0), TeamId(1)], vec![TeamId(1), TeamId(0)]] {
        for lab in [LAB0, LAB1] {
            for failure in [
                BotFailure::exception("RuntimeError", "boom"),
                BotFailure::exception("TimeoutError", "instruction budget exceeded"),
                BotFailure::Crash("runtime stopped".into()),
            ] {
                let mut g = game(teams.clone());
                let loser = g.team_of(lab).unwrap();
                let other = if lab == LAB0 { LAB1 } else { LAB0 };
                let winner = g.team_of(other).unwrap();
                let before = g.snapshot();
                g.bot_failed(lab, &failure);
                let GameStatus::Complete(outcome) = g.status() else {
                    panic!("lab failure must end the set");
                };
                assert_eq!(outcome.winner, Some(winner));
                assert_eq!(outcome.reason, Reason::Forfeit);
                assert_eq!(
                    outcome.detail,
                    format!("team {loser} lab failed: {}", failure.detail())
                );
                assert_eq!(g.tick_limit(1000), outcome);
                assert!(g.team_of(lab).is_none());
                assert!(matches!(
                    g.apply_action(other, &json!({"type": "noop"})),
                    Err(ActionError::SetOver)
                ));
                g.end_tick();
                assert_eq!(g.snapshot()["tick"], before["tick"]);
                assert_eq!(g.snapshot()["teams"], before["teams"]);
                // A second failure during cleanup must not replace the first result.
                g.bot_failed(
                    other,
                    &BotFailure::exception("RuntimeError", "second failure"),
                );
                assert_eq!(g.status(), GameStatus::Complete(outcome));
            }
        }
    }
}
