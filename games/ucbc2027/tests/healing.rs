//! Healing is self-only, costs bones, and excludes all other actions in that step.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use prost::Message;
use serde_json::{Value, json};
use ucbc_2027::{Ucbc2027, proto};
use ucbc_engine::{BotFailure, BotId, DynGame, Game, SetSetup, TeamId};

const LAB0: BotId = BotId(0);
const LAB1: BotId = BotId(1);

fn game() -> Box<dyn DynGame> {
    let rows = [
        "........", ".LL..LL.", ".LL..LL.", "...f....", "........", "........",
    ];
    let map = proto::Map {
        width: 8,
        height: 6,
        tiles: rows
            .concat()
            .chars()
            .map(|ch| proto::Tile {
                environment: if ch == 'L' {
                    proto::Environment::Lab
                } else {
                    proto::Environment::Empty
                } as i32,
                item: if ch == 'f' {
                    proto::Item::Fossil
                } else {
                    proto::Item::None
                } as i32,
            })
            .collect(),
    };
    Box::new(
        Ucbc2027::create(&SetSetup::new(
            0,
            vec![TeamId(0), TeamId(1)],
            0,
            Some(json!({"maps": [BASE64.encode(map.encode_to_vec())]})),
        ))
        .unwrap(),
    )
}

fn query(g: &dyn DynGame, bot: BotId, payload: Value) -> Value {
    g.handle_query(bot, &payload).unwrap()
}

fn act(g: &mut dyn DynGame, bot: BotId, payload: Value) -> Value {
    let reply = g.apply_action(bot, &payload).unwrap();
    g.end_step(bot);
    reply
}

fn spawn(g: &mut dyn DynGame, lab: BotId, x: usize, y: usize) -> BotId {
    BotId(
        act(g, lab, json!({"type": "spawn", "x": x, "y": y}))["bot_id"]
            .as_u64()
            .unwrap(),
    )
}

fn health(g: &dyn DynGame, bot: BotId) -> u64 {
    query(g, bot, json!({"type": "health"})).as_u64().unwrap()
}

fn bones(g: &dyn DynGame, bot: BotId) -> u64 {
    query(g, bot, json!({"type": "bones"})).as_u64().unwrap()
}

fn can_heal(g: &dyn DynGame, bot: BotId) -> bool {
    query(g, bot, json!({"type": "can_heal"}))
        .as_bool()
        .unwrap()
}

/// Level-2 actor at (3, 2), carrying a fossil, next to an ally and an enemy.
fn arena() -> (Box<dyn DynGame>, BotId, BotId, BotId) {
    let mut g = game();
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    act(g.as_mut(), a, json!({"type": "grab", "x": 3, "y": 3}));
    let absorbed = spawn(g.as_mut(), LAB0, 3, 1);
    act(
        g.as_mut(),
        a,
        json!({"type": "merge", "bot_id": absorbed.0}),
    );
    act(g.as_mut(), a, json!({"type": "move", "x": 3, "y": 2}));
    let ally = spawn(g.as_mut(), LAB0, 3, 1);
    let enemy = spawn(g.as_mut(), LAB1, 4, 2);
    (g, a, ally, enemy)
}

#[test]
fn omitted_or_null_amount_heals_one_and_queries_do_not_spend_the_turn() {
    for payload in [
        json!({"type": "heal"}),
        json!({"type": "heal", "amount": null}),
    ] {
        let mut g = game();
        let a = spawn(g.as_mut(), LAB0, 3, 2);
        assert_eq!(health(g.as_ref(), a), 10);
        assert_eq!(
            query(g.as_ref(), a, json!({"type": "max_health"})),
            json!(50)
        );
        assert_eq!(query(g.as_ref(), a, json!({"type": "heal_cost"})), json!(1));
        assert_eq!(
            query(g.as_ref(), a, json!({"type": "heal_per_cost"})),
            json!(1)
        );
        let before = g.snapshot();
        for _ in 0..3 {
            assert!(can_heal(g.as_ref(), a));
            assert_eq!(g.snapshot(), before);
        }
        assert_eq!(g.apply_action(a, &payload).unwrap(), json!(1));
        assert_eq!(health(g.as_ref(), a), 11);
        assert_eq!(
            query(g.as_ref(), a, json!({"type": "me"}))["health"],
            json!(11)
        );
        assert_eq!(bones(g.as_ref(), a), 39);
        assert!(!can_heal(g.as_ref(), a));
    }
}

#[test]
fn healing_clamps_to_requested_missing_or_affordable_hp() {
    let mut g = game();
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    assert_eq!(
        act(g.as_mut(), a, json!({"type": "heal", "amount": 5})),
        json!(5)
    );
    assert_eq!(health(g.as_ref(), a), 15);
    assert_eq!(bones(g.as_ref(), a), 35);
    assert_eq!(
        act(g.as_mut(), a, json!({"type": "heal", "amount": u32::MAX})),
        json!(35)
    );
    assert_eq!(health(g.as_ref(), a), 50);
    assert_eq!(bones(g.as_ref(), a), 0);
    assert!(!can_heal(g.as_ref(), a));
    let before = g.snapshot();
    assert!(g.apply_action(a, &json!({"type": "heal"})).is_err());
    assert_eq!(g.snapshot(), before);
    // A failed full-health heal does not consume the movement allowance.
    assert_eq!(
        query(g.as_ref(), a, json!({"type": "can_move", "x": 4, "y": 3})),
        json!(true)
    );
}

#[test]
fn insufficient_bones_produce_partial_healing_without_overdraft() {
    let mut g = game();
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    spawn(g.as_mut(), LAB0, 3, 1);
    assert_eq!(bones(g.as_ref(), a), 30);
    assert_eq!(
        act(g.as_mut(), a, json!({"type": "heal", "amount": 50})),
        json!(30)
    );
    assert_eq!(health(g.as_ref(), a), 40);
    assert_eq!(bones(g.as_ref(), a), 0);
    let before = g.snapshot();
    assert!(!can_heal(g.as_ref(), a));
    assert!(g.apply_action(a, &json!({"type": "heal"})).is_err());
    assert_eq!(g.snapshot(), before);
    g.end_tick();
    assert!(can_heal(g.as_ref(), a));
    assert_eq!(
        act(g.as_mut(), a, json!({"type": "heal", "amount": 50})),
        json!(1)
    );
}

#[test]
fn healing_blocks_every_other_action_including_inventory_and_second_heals() {
    let (mut g, a, ally, enemy) = arena();
    for payload in [
        json!({"type": "can_move", "x": 4, "y": 3}),
        json!({"type": "can_attack", "bot_id": enemy.0}),
        json!({"type": "can_merge", "bot_id": ally.0}),
        json!({"type": "can_split", "x": 3, "y": 3, "level": 1}),
    ] {
        assert_eq!(query(g.as_ref(), a, payload), json!(true));
    }
    let before = query(g.as_ref(), a, json!({"type": "me"}));
    assert_eq!(
        g.apply_action(a, &json!({"type": "heal", "amount": 2}))
            .unwrap(),
        json!(2)
    );
    let after = query(g.as_ref(), a, json!({"type": "me"}));
    for field in ["pos", "level", "held", "vision"] {
        assert_eq!(before[field], after[field]);
    }
    for payload in [
        json!({"type": "move", "x": 4, "y": 3}),
        json!({"type": "attack", "bot_id": enemy.0}),
        json!({"type": "merge", "bot_id": ally.0}),
        json!({"type": "split", "x": 3, "y": 3, "level": 1}),
        json!({"type": "grab", "x": 3, "y": 3}),
        json!({"type": "drop", "x": 3, "y": 3}),
        json!({"type": "heal"}),
    ] {
        let snapshot = g.snapshot();
        let mut can = payload.clone();
        let kind = can["type"].as_str().unwrap().to_string();
        if ["move", "attack", "merge", "split", "heal"].contains(&kind.as_str()) {
            can["type"] = json!(format!("can_{kind}"));
            assert_eq!(query(g.as_ref(), a, can), json!(false));
        }
        assert!(g.apply_action(a, &payload).is_err());
        assert_eq!(g.snapshot(), snapshot);
    }
    g.apply_action(a, &json!({"type": "noop"})).unwrap();
    assert!(!can_heal(g.as_ref(), a));
    g.end_step(a);
    assert!(can_heal(g.as_ref(), ally)); // Different bot gets its own full budget.
    g.apply_action(ally, &json!({"type": "heal"})).unwrap();
}

#[test]
fn healing_cannot_follow_any_successful_non_noop_action() {
    for kind in ["move", "attack", "merge", "split", "grab", "drop"] {
        let (mut g, a, ally, enemy) = arena();
        if kind == "grab" {
            act(g.as_mut(), a, json!({"type": "drop", "x": 3, "y": 3}));
        }
        let payload = match kind {
            "move" => json!({"type": "move", "x": 4, "y": 3}),
            "attack" => json!({"type": "attack", "bot_id": enemy.0}),
            "merge" => json!({"type": "merge", "bot_id": ally.0}),
            "split" => json!({"type": "split", "x": 3, "y": 3, "level": 1}),
            _ => json!({"type": kind, "x": 3, "y": 3}),
        };
        g.apply_action(a, &payload).unwrap();
        let before = g.snapshot();
        assert!(!can_heal(g.as_ref(), a), "healing followed {kind}");
        assert!(g.apply_action(a, &json!({"type": "heal"})).is_err());
        assert_eq!(g.snapshot(), before);
        g.end_step(a);
        assert!(can_heal(g.as_ref(), a));
    }
}

#[test]
fn rejected_actions_zero_amounts_and_noops_do_not_spend_the_turn() {
    let mut g = game();
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    let before = g.snapshot();
    for payload in [
        json!({"type": "heal", "amount": 0}),
        json!({"type": "heal", "amount": -1}),
        json!({"type": "heal", "amount": 1.5}),
        json!({"type": "heal", "amount": "all"}),
        json!({"type": "heal", "amount": u64::MAX}),
        json!({"type": "move", "x": 1, "y": 1}),
    ] {
        assert!(g.apply_action(a, &payload).is_err());
        assert_eq!(g.snapshot(), before);
        assert!(can_heal(g.as_ref(), a));
    }
    assert_eq!(
        query(g.as_ref(), a, json!({"type": "can_heal", "amount": 0})),
        json!(false)
    );
    g.apply_action(a, &json!({"type": "noop"})).unwrap();
    g.apply_action(a, &json!({"type": "heal"})).unwrap();
}

#[test]
fn health_is_self_or_visible_friendly_only_and_enemy_item_views_stay_private() {
    let (mut g, a, ally, enemy) = arena();
    for bot in [a, ally] {
        assert_eq!(
            query(g.as_ref(), a, json!({"type": "health_of", "bot_id": bot.0})),
            json!(health(g.as_ref(), bot))
        );
    }
    for (viewer, target) in [(a, enemy), (enemy, a), (a, LAB0), (a, BotId(999))] {
        assert!(
            g.handle_query(viewer, &json!({"type": "health_of", "bot_id": target.0}))
                .is_err()
        );
    }
    let item = query(g.as_ref(), a, json!({"type": "item", "x": 4, "y": 2}));
    assert!(item.get("health").is_none());
    assert!(item.get("max_health").is_none());
    // Seeing an enemy doesn't allow healing it: the action only changes the actor.
    let enemy_before = health(g.as_ref(), enemy);
    act(g.as_mut(), a, json!({"type": "heal", "amount": 1}));
    assert_eq!(health(g.as_ref(), enemy), enemy_before);
    for (x, y) in [(4, 0), (5, 0), (6, 0), (7, 0)] {
        act(g.as_mut(), ally, json!({"type": "move", "x": x, "y": y}));
    }
    assert!(
        g.handle_query(a, &json!({"type": "health_of", "bot_id": ally.0}))
            .is_err()
    );
}

#[test]
fn labs_have_readable_own_health_but_cannot_heal_and_failures_reset_the_next_budget() {
    let mut g = game();
    assert_eq!(health(g.as_ref(), LAB0), 100);
    assert_eq!(
        query(g.as_ref(), LAB0, json!({"type": "max_health"})),
        json!(100)
    );
    let before = g.snapshot();
    assert!(!can_heal(g.as_ref(), LAB0));
    assert!(g.apply_action(LAB0, &json!({"type": "heal"})).is_err());
    assert_eq!(g.snapshot(), before);
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    let ally = spawn(g.as_mut(), LAB0, 3, 1);
    g.apply_action(a, &json!({"type": "heal"})).unwrap();
    g.bot_failed(a, &BotFailure::exception("test", "healer failed"));
    assert!(can_heal(g.as_ref(), ally));
}
