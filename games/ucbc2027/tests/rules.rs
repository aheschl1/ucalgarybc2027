//! The game's rules, driven directly: one set, both labs, no runtimes.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use prost::Message;
use serde_json::{Value, json};
use ucbc_2027::damage::old_damage; // either live or old_damage can be used to calculate damage, but the live one is used in the game
use ucbc_2027::rules::{
    ATTACK_COST, ATTACKS_PER_TURN, BASE_INCOME, DINO_HEALTH, DINO_MAX_HEALTH, EQUAL_LEVEL_DAMAGE,
    INCOME_PER_FOSSIL, LAB_HEALTH, MERGES_OR_SPLITS_PER_TURN, SPAWN_COST, START_BONES, damage,
};
use ucbc_2027::{Coord, Ucbc2027, UnitView, proto};
use ucbc_engine::{
    ActionError, BotFailure, BotId, DynGame, EngineError, Game, QueryError, SetSetup, TeamId,
};

const LAB0: BotId = BotId(0);
const LAB1: BotId = BotId(1);

/// Team 0 steps first. Its lab's top-left is (1, 7); team 1's is (13, 7).
fn game() -> Box<dyn DynGame> {
    let setup = SetSetup::new(0, vec![TeamId(0), TeamId(1)], 0, None);
    Box::new(Ucbc2027::create(&setup).unwrap())
}

fn spawn(game: &mut dyn DynGame, bot: BotId, x: u64, y: u64) -> Result<Value, ActionError> {
    game.apply_action(bot, &json!({"type": "spawn", "x": x, "y": y}))
}

fn go(game: &mut dyn DynGame, bot: BotId, x: u64, y: u64) -> Result<Value, ActionError> {
    let can = game
        .handle_query(bot, &json!({"type": "can_move", "x": x, "y": y}))
        .unwrap();
    let result = game.apply_action(bot, &json!({"type": "move", "x": x, "y": y}));
    assert_eq!(can, json!(result.is_ok()), "can_move disagrees: {result:?}");
    result
}

fn grab(game: &mut dyn DynGame, bot: BotId, x: u64, y: u64) -> Result<Value, ActionError> {
    game.apply_action(bot, &json!({"type": "grab", "x": x, "y": y}))
}

fn put(game: &mut dyn DynGame, bot: BotId, x: u64, y: u64) -> Result<Value, ActionError> {
    game.apply_action(bot, &json!({"type": "drop", "x": x, "y": y}))
}

/// One move per turn along `path`.
fn walk(game: &mut dyn DynGame, bot: BotId, path: &[(u64, u64)]) {
    for &(x, y) in path {
        go(game, bot, x, y).unwrap();
        game.end_step(bot);
    }
}

fn held(game: &dyn DynGame, bot: BotId) -> Value {
    game.handle_query(bot, &json!({"type": "me"})).unwrap()["held"].clone()
}

/// A team 0 dino at (5, 6), next to the fossil at (6, 7).
fn by_fossil(game: &mut dyn DynGame) -> BotId {
    let dino = dino_at(game, 3, 7);
    walk(game, dino, &[(4, 6), (5, 6)]);
    dino
}

/// What `bot` sees on (x, y).
fn item(game: &dyn DynGame, bot: BotId, x: u64, y: u64) -> Value {
    game.handle_query(bot, &json!({"type": "item", "x": x, "y": y}))
        .unwrap()
}

/// The fossil `bot` sees on (x, y), id and all, to recognise it again later.
#[track_caller]
fn fossil(game: &dyn DynGame, bot: BotId, x: u64, y: u64) -> Value {
    let seen = item(game, bot, x, y);
    assert_eq!(
        seen["type"],
        json!("fossil"),
        "no fossil on ({x}, {y}): {seen}"
    );
    seen
}

/// Team 0's lab spawns a dino at (x, y) and ends its turn; the dino's id.
fn dino_at(game: &mut dyn DynGame, x: u64, y: u64) -> BotId {
    let spawned = spawn(game, LAB0, x, y).unwrap();
    game.end_step(LAB0);
    BotId(spawned["bot_id"].as_u64().unwrap())
}

/// Asks `can_<kind>` first and checks the action agrees.
#[track_caller]
fn checked(
    game: &mut dyn DynGame,
    kind: &str,
    bot: BotId,
    target: BotId,
) -> Result<Value, ActionError> {
    let can = game
        .handle_query(
            bot,
            &json!({"type": format!("can_{kind}"), "bot_id": target.0}),
        )
        .unwrap();
    let result = game.apply_action(bot, &json!({"type": kind, "bot_id": target.0}));
    assert_eq!(
        can,
        json!(result.is_ok()),
        "can_{kind} disagrees: {result:?}"
    );
    result
}

#[track_caller]
fn merge(game: &mut dyn DynGame, bot: BotId, target: BotId) -> Result<Value, ActionError> {
    checked(game, "merge", bot, target)
}

#[track_caller]
fn attack(game: &mut dyn DynGame, bot: BotId, target: BotId) -> Result<Value, ActionError> {
    checked(game, "attack", bot, target)
}

/// Asks `can_split` first and checks the action agrees.
#[track_caller]
fn split(
    game: &mut dyn DynGame,
    bot: BotId,
    x: u64,
    y: u64,
    level: u64,
    health: u64,
) -> Result<Value, ActionError> {
    let can = game
        .handle_query(
            bot,
            &json!({"type": "can_split", "x": x, "y": y, "level": level, "health": health}),
        )
        .unwrap();
    let result = game.apply_action(
        bot,
        &json!({"type": "split", "x": x, "y": y, "level": level, "health": health}),
    );
    assert_eq!(
        can,
        json!(result.is_ok()),
        "can_split disagrees: {result:?}"
    );
    result
}

/// A team 0 dino at (3, 8) of level `level`, built by merging fresh spawns, with its
/// turn ended.
fn stacked(game: &mut dyn DynGame, level: u32) -> BotId {
    let dino = dino_at(game, 3, 8);
    for _ in 1..level {
        while bones(game, LAB0) < spawn_cost(game, LAB0) {
            game.end_tick();
        }
        let other = dino_at(game, 3, 7);
        merge(game, dino, other).unwrap();
        game.end_step(dino);
        go(game, dino, 3, 8).unwrap();
        game.end_step(dino);
    }
    dino
}

/// A team 0 dino at (9, 6) facing a team 1 dino at (10, 6) that holds the fossil
/// from (9, 7).
fn face_off(game: &mut dyn DynGame) -> (BotId, BotId) {
    let ours = dino_at(game, 3, 7);
    let spawned = spawn(game, LAB1, 12, 6).unwrap();
    game.end_step(LAB1);
    let theirs = BotId(spawned["bot_id"].as_u64().unwrap());
    walk(game, theirs, &[(11, 6), (10, 6)]);
    grab(game, theirs, 9, 7).unwrap();
    let path: Vec<(u64, u64)> = (4..=9).map(|x| (x, 6)).collect();
    walk(game, ours, &path);
    (ours, theirs)
}

fn me(game: &dyn DynGame, bot: BotId) -> Value {
    game.handle_query(bot, &json!({"type": "me"})).unwrap()
}

fn bones(game: &dyn DynGame, bot: BotId) -> u64 {
    game.handle_query(bot, &json!({"type": "bones"}))
        .unwrap()
        .as_u64()
        .unwrap()
}

fn spawn_cost(game: &dyn DynGame, bot: BotId) -> u64 {
    game.handle_query(bot, &json!({"type": "spawn_cost"}))
        .unwrap()
        .as_u64()
        .unwrap()
}
/// WARNING: I MADE THESE TESTS WITH AI, THEY ARE NOT FULLY COMPLETED
fn fossils(game: &dyn DynGame, bot: BotId) -> u64 {
    game.handle_query(bot, &json!({"type": "fossils"}))
        .unwrap()
        .as_u64()
        .unwrap()
}

/// A compact board with a fossil deposited in team 0's lab. The owner stands at
/// (4, 3), and an empty-handed enemy at (3, 2), beside the stocked lab's right edge.
fn stocked_lab() -> (Box<dyn DynGame>, BotId, BotId, Value) {
    let map = drawn(&[
        ".........",
        ".LL...LL.",
        ".LL.f.LL.",
        ".........",
        ".........",
    ]);
    let mut g: Box<dyn DynGame> = Box::new(with_config(json!({"maps": [map]})).unwrap());
    let owner = dino_at(g.as_mut(), 3, 2);
    let spawned = spawn(g.as_mut(), LAB1, 5, 2).unwrap();
    g.end_step(LAB1);
    let thief = BotId(spawned["bot_id"].as_u64().unwrap());
    let fossil = grab(g.as_mut(), owner, 4, 2).unwrap();
    put(g.as_mut(), owner, 2, 2).unwrap();
    walk(g.as_mut(), owner, &[(4, 3)]);
    walk(g.as_mut(), thief, &[(4, 2), (3, 2)]);
    (g, owner, thief, fossil)
}

#[track_caller]
fn refused(result: Result<Value, ActionError>, why: &str) {
    match result {
        Err(ActionError::Invalid(message)) => assert!(message.contains(why), "{message}"),
        other => panic!("expected a refusal for {why:?}, got {other:?}"),
    }
}

#[test]
fn a_spawn_costs_bones_and_happens_once_per_turn() {
    let mut g = game();
    let start = u64::from(START_BONES);
    let cost = u64::from(SPAWN_COST);
    let spawned = spawn(g.as_mut(), LAB0, 0, 7).unwrap();
    assert_eq!(spawned, json!({"bot_id": 2, "at": {"x": 0, "y": 7}}));
    assert_eq!(bones(g.as_ref(), LAB0), start - cost);
    assert_eq!(bones(g.as_ref(), LAB1), start);
    refused(spawn(g.as_mut(), LAB0, 0, 6), "already spawned");
    g.end_step(LAB0);
    spawn(g.as_mut(), LAB0, 0, 6).unwrap();
    assert_eq!(bones(g.as_ref(), LAB0), start - 2 * cost);
}

#[test]
fn a_refused_spawn_spends_nothing() {
    let mut g = game();
    spawn(g.as_mut(), LAB0, 0, 7).unwrap();
    g.end_step(LAB0);
    let before = bones(g.as_ref(), LAB0);
    refused(spawn(g.as_mut(), LAB0, 0, 7), "not free");
    refused(spawn(g.as_mut(), LAB0, 1, 7), "next to the lab");
    refused(spawn(g.as_mut(), LAB0, 5, 7), "next to the lab");
    refused(spawn(g.as_mut(), LAB0, 99, 7), "next to the lab");
    refused(spawn(g.as_mut(), BotId(2), 0, 6), "only a lab");
    assert_eq!(bones(g.as_ref(), LAB0), before);
    // The turn was not used up either.
    spawn(g.as_mut(), LAB0, 0, 6).unwrap();
}

#[test]
fn spawn_prices_follow_combined_living_levels_and_are_team_specific() {
    let mut g = game();
    assert_eq!(spawn_cost(g.as_ref(), LAB0), 10);
    let anchor = stacked(g.as_mut(), 9);
    assert_eq!(spawn_cost(g.as_ref(), LAB0), 10);
    assert_eq!(spawn_cost(g.as_ref(), anchor), 10);
    for expected in [10, 15, 15, 20, 20, 25, 25] {
        assert_eq!(spawn_cost(g.as_ref(), LAB0), expected);
        assert_eq!(spawn_cost(g.as_ref(), LAB1), 10);
        while bones(g.as_ref(), LAB0) < expected {
            g.end_tick();
        }
        let before = bones(g.as_ref(), LAB0);
        let child = dino_at(g.as_mut(), 3, 7);
        assert_eq!(bones(g.as_ref(), LAB0), before - expected);
        let quoted = spawn_cost(g.as_ref(), LAB0);
        merge(g.as_mut(), anchor, child).unwrap();
        assert_eq!(spawn_cost(g.as_ref(), anchor), quoted);
        g.end_step(anchor);
        go(g.as_mut(), anchor, 3, 8).unwrap();
        g.end_step(anchor);
    }
    assert_eq!(spawn_cost(g.as_ref(), LAB0), 30);
    // A new set starts at the base price again.
    let fresh = game();
    assert_eq!(spawn_cost(fresh.as_ref(), LAB0), 10);
    assert_eq!(spawn_cost(fresh.as_ref(), LAB1), 10);
}

#[test]
fn rejected_spawns_neither_charge_nor_advance_the_price_schedule() {
    let mut g = game();
    let anchor = stacked(g.as_mut(), 10);
    assert_eq!(bones(g.as_ref(), LAB0), 0);
    for _ in 0..10 {
        g.end_tick();
    }
    // The old base cost would be affordable, but the new price is 15.
    assert_eq!(bones(g.as_ref(), LAB0), 10);
    let before = g.snapshot();
    refused(spawn(g.as_mut(), LAB0, 3, 7), "not enough bones");
    refused(spawn(g.as_mut(), LAB0, 3, 8), "not free");
    refused(spawn(g.as_mut(), LAB0, 99, 7), "next to the lab");
    refused(spawn(g.as_mut(), anchor, 3, 7), "only a lab");
    assert_eq!(g.snapshot(), before);
    assert_eq!(spawn_cost(g.as_ref(), LAB0), 15);
    for _ in 0..5 {
        g.end_tick();
    }
    let first = spawn(g.as_mut(), LAB0, 3, 7).unwrap();
    let before = g.snapshot();
    refused(spawn(g.as_mut(), LAB0, 0, 7), "already spawned");
    assert_eq!(g.snapshot(), before);
    assert_eq!(spawn_cost(g.as_ref(), LAB0), 15);
    g.end_step(LAB0);
    merge(g.as_mut(), anchor, BotId(first["bot_id"].as_u64().unwrap())).unwrap();
    g.end_step(anchor);
    go(g.as_mut(), anchor, 3, 8).unwrap();
    g.end_step(anchor);
    while bones(g.as_ref(), LAB0) < 15 {
        g.end_tick();
    }
    dino_at(g.as_mut(), 3, 7);
    assert_eq!(spawn_cost(g.as_ref(), LAB0), 20);
}

#[test]
fn merging_and_splitting_preserve_prices_while_bot_removal_makes_replacements_cheaper() {
    let mut g = game();
    let anchor = stacked(g.as_mut(), 10);
    let child = split(g.as_mut(), anchor, 3, 7, 1, 10).unwrap();
    assert_eq!(spawn_cost(g.as_ref(), LAB0), 15);
    assert_eq!(
        spawn_cost(g.as_ref(), BotId(child["id"].as_u64().unwrap())),
        15
    );
    g.end_step(anchor);
    merge(g.as_mut(), anchor, BotId(child["id"].as_u64().unwrap())).unwrap();
    assert_eq!(spawn_cost(g.as_ref(), LAB0), 15);
    g.end_step(anchor);
    g.bot_failed(anchor, &BotFailure::exception("test", "remove merged dino"));
    assert_eq!(spawn_cost(g.as_ref(), LAB0), 10);
    // Even after substantial past production, an empty army gets the base price.
    for _ in 0..2 {
        while bones(g.as_ref(), LAB0) < 10 {
            g.end_tick();
        }
        let before = bones(g.as_ref(), LAB0);
        let dino = dino_at(g.as_mut(), 3, 7);
        assert_eq!(bones(g.as_ref(), LAB0), before - 10);
        g.bot_failed(dino, &BotFailure::exception("test", "remove dino"));
        assert_eq!(spawn_cost(g.as_ref(), LAB0), 10);
    }
}

#[test]
fn combat_losses_reduce_spawn_cost_but_nonlethal_damage_does_not() {
    let mut g = game();
    let anchor = stacked(g.as_mut(), 12);
    let child = split(g.as_mut(), anchor, 3, 7, 4, 2).unwrap();
    let target = BotId(child["id"].as_u64().unwrap());
    g.end_step(anchor);
    assert_eq!(spawn_cost(g.as_ref(), LAB0), 20);
    let spawned = spawn(g.as_mut(), LAB1, 12, 6).unwrap();
    let enemy = BotId(spawned["bot_id"].as_u64().unwrap());
    g.end_step(LAB1);
    walk(
        g.as_mut(),
        enemy,
        &[
            (11, 6),
            (10, 6),
            (9, 6),
            (8, 6),
            (7, 6),
            (6, 6),
            (5, 6),
            (4, 6),
        ],
    );
    attack(g.as_mut(), enemy, target).unwrap();
    assert_eq!(me(g.as_ref(), target)["health"], json!(1));
    assert_eq!(spawn_cost(g.as_ref(), LAB0), 20);
    g.end_step(enemy);
    attack(g.as_mut(), enemy, target).unwrap();
    assert!(g.team_of(target).is_none());
    assert_eq!(me(g.as_ref(), anchor)["level"], json!(8));
    assert_eq!(spawn_cost(g.as_ref(), LAB0), 10);
    assert_eq!(spawn_cost(g.as_ref(), LAB1), 10);
}

#[test]
fn the_next_bot_gets_a_fresh_turn_after_a_dino_failure() {
    let mut g = game();
    let dino = dino_at(g.as_mut(), 0, 7);
    let next = dino_at(g.as_mut(), 0, 8);
    go(g.as_mut(), dino, 0, 6).unwrap();
    g.bot_failed(dino, &BotFailure::exception("RuntimeError", "boom"));
    go(g.as_mut(), next, 0, 9).unwrap();
}

#[test]
fn a_lab_runs_out_of_bones() {
    let mut g = game();
    let ring = (6..=9)
        .flat_map(|y| [(0, y), (3, y)])
        .chain([(1, 6), (2, 6), (1, 9), (2, 9)]);
    let mut spawned = 0;
    for (x, y) in ring {
        let before = bones(g.as_ref(), LAB0);
        let result = spawn(g.as_mut(), LAB0, x, y);
        g.end_step(LAB0);
        if result.is_err() {
            refused(result, "not enough bones");
            assert_eq!(bones(g.as_ref(), LAB0), before);
            break;
        }
        spawned += 1;
    }
    assert_eq!(spawned, START_BONES / SPAWN_COST);
}

#[test]
fn every_team_earns_bones_each_tick() {
    let mut g = game();
    g.end_tick();
    let after = u64::from(START_BONES + BASE_INCOME);
    assert_eq!(bones(g.as_ref(), LAB0), after);
    assert_eq!(bones(g.as_ref(), LAB1), after);
    assert_eq!(g.snapshot()["teams"][0]["bones"], json!(after));
}

#[test]
fn a_dino_moves_once_per_turn_diagonals_included() {
    let mut g = game();
    let dino = dino_at(g.as_mut(), 3, 7);
    assert_eq!(go(g.as_mut(), dino, 4, 6).unwrap(), json!({"x": 4, "y": 6}));
    let me = g.handle_query(dino, &json!({"type": "me"})).unwrap();
    assert_eq!(me["pos"], json!({"x": 4, "y": 6}));
    assert_eq!(item(g.as_ref(), dino, 3, 7), Value::Null);
    assert_eq!(
        item(g.as_ref(), dino, 4, 6),
        json!({"type": "dino", "id": dino.0, "team": 0, "level": 1})
    );
    refused(go(g.as_mut(), dino, 4, 7), "already moved");
    g.end_step(dino);
    go(g.as_mut(), dino, 4, 7).unwrap();
}

#[test]
fn a_move_must_be_in_range_onto_a_free_tile() {
    let mut g = game();
    let dino = dino_at(g.as_mut(), 3, 7);
    dino_at(g.as_mut(), 3, 8);
    refused(go(g.as_mut(), dino, 5, 7), "out of range");
    refused(go(g.as_mut(), dino, 2, 7), "not free"); // the lab
    refused(go(g.as_mut(), dino, 3, 8), "not free"); // another dino
    refused(go(g.as_mut(), dino, 3, 7), "not free"); // itself
    let negative = json!({"type": "move", "x": -1, "y": 7});
    assert!(matches!(
        g.apply_action(dino, &negative),
        Err(ActionError::Malformed(_))
    ));
    refused(go(g.as_mut(), LAB0, 0, 7), "only a dino");
    assert_eq!(item(g.as_ref(), dino, 3, 7)["type"], "dino");
    // None of that used the turn; walk up to the wall at (5, 5), then the fossil
    // at (6, 7).
    go(g.as_mut(), dino, 4, 6).unwrap();
    g.end_step(dino);
    refused(go(g.as_mut(), dino, 5, 5), "not free");
    go(g.as_mut(), dino, 5, 6).unwrap();
    g.end_step(dino);
    refused(go(g.as_mut(), dino, 6, 7), "not free");
}

#[test]
fn a_move_stays_on_the_board() {
    let mut g = game();
    let spawned = spawn(g.as_mut(), LAB1, 15, 7).unwrap();
    let dino = BotId(spawned["bot_id"].as_u64().unwrap());
    refused(go(g.as_mut(), dino, 16, 7), "off the board");
}
// WARNING: AI MADE THIS ONE | it compiles and i got rid of the debug statements
#[test]
fn can_move_is_read_only_and_reflects_the_once_per_turn_budget() {
    let mut g = game();
    let dino = by_fossil(g.as_mut());
    grab(g.as_mut(), dino, 6, 7).unwrap();
    let carried = held(g.as_ref(), dino);
    let before = g.snapshot();
    for _ in 0..3 {
        assert_eq!(
            g.handle_query(dino, &json!({"type": "can_move", "x": 4, "y": 6}))
                .unwrap(),
            json!(true)
        );
        assert_eq!(g.snapshot(), before);
    }
    assert_eq!(
        g.handle_query(LAB0, &json!({"type": "can_move", "x": 0, "y": 7}))
            .unwrap(),
        json!(false)
    );
    let health = me(g.as_ref(), dino)["health"].clone();
    let balance = bones(g.as_ref(), dino);
    go(g.as_mut(), dino, 4, 6).unwrap();
    assert_eq!(held(g.as_ref(), dino), carried);
    assert_eq!(me(g.as_ref(), dino)["health"], health);
    assert_eq!(bones(g.as_ref(), dino), balance);
    assert_eq!(item(g.as_ref(), dino, 5, 6), Value::Null);
    assert_eq!(item(g.as_ref(), dino, 4, 6)["id"], json!(dino.0));
    assert_eq!(
        g.handle_query(dino, &json!({"type": "can_move", "x": 5, "y": 6}))
            .unwrap(),
        json!(false)
    );
    g.end_step(dino);
    assert_eq!(
        g.handle_query(dino, &json!({"type": "can_move", "x": 5, "y": 6}))
            .unwrap(),
        json!(true)
    );
}

#[test]
fn movement_rechecks_occupancy_after_a_carried_item_is_dropped_or_grabbed() {
    let mut g = game();
    let dino = by_fossil(g.as_mut());
    grab(g.as_mut(), dino, 6, 7).unwrap();
    assert_eq!(
        g.handle_query(dino, &json!({"type": "can_move", "x": 6, "y": 6}))
            .unwrap(),
        json!(true)
    );
    put(g.as_mut(), dino, 6, 6).unwrap();
    let before = g.snapshot();
    refused(go(g.as_mut(), dino, 6, 6), "not free");
    assert_eq!(g.snapshot(), before);
    grab(g.as_mut(), dino, 6, 6).unwrap();
    go(g.as_mut(), dino, 6, 6).unwrap();
}

#[test]
fn enemy_dinos_block_movement_and_vacated_tiles_become_available() {
    let mut g = game();
    let (ours, theirs) = face_off(g.as_mut());
    let before = g.snapshot();
    refused(go(g.as_mut(), ours, 10, 6), "not free");
    assert_eq!(g.snapshot(), before);
    go(g.as_mut(), theirs, 11, 6).unwrap();
    g.end_step(theirs);
    go(g.as_mut(), ours, 10, 6).unwrap();
    assert_eq!(me(g.as_ref(), ours)["pos"], json!({"x": 10, "y": 6}));
}

// DINOS CAN PASS THROUGH DIAGNAL WALL CORNERS, BUT NOT THROUGH WALLS THEMSELVES
#[test]
fn dinos_can_pass_diagonally_between_two_wall_corners() {
    let map = drawn(&["........", ".LL...LL", ".LL.#.LL", "...#....", "........"]);
    let mut g: Box<dyn DynGame> = Box::new(with_config(json!({"maps": [map]})).unwrap());
    let dino = dino_at(g.as_mut(), 3, 2);
    refused(go(g.as_mut(), dino, 4, 2), "not free");
    refused(go(g.as_mut(), dino, 3, 3), "not free");
    go(g.as_mut(), dino, 4, 3).unwrap();
}

#[test]
fn grab_and_put_are_free_and_hold_one_thing() {
    let mut g = game();
    let dino = by_fossil(g.as_mut());
    let the_fossil = fossil(g.as_ref(), dino, 6, 7);
    assert_eq!(grab(g.as_mut(), dino, 6, 7).unwrap(), the_fossil);
    assert_eq!(held(g.as_ref(), dino), the_fossil);
    assert_eq!(item(g.as_ref(), dino, 6, 7), Value::Null);
    refused(grab(g.as_mut(), dino, 6, 7), "already holding");
    assert_eq!(
        put(g.as_mut(), dino, 6, 6).unwrap(),
        json!({"type": "placed"})
    );
    refused(put(g.as_mut(), dino, 6, 6), "holding nothing");
    assert_eq!(item(g.as_ref(), dino, 6, 6), the_fossil);
    // Again in the same turn, and the move is still unused.
    grab(g.as_mut(), dino, 6, 6).unwrap();
    put(g.as_mut(), dino, 6, 7).unwrap();
    go(g.as_mut(), dino, 5, 7).unwrap();
}

#[test]
fn fossils_are_numbered_by_the_map_and_keep_their_id() {
    let mut g = game();
    let dino = by_fossil(g.as_mut());
    let the_fossil = fossil(g.as_ref(), dino, 6, 7);
    let id = the_fossil["id"].as_u64().expect("an id");
    assert!(
        id < 6,
        "six fossils on the standard map, numbered from 0: {id}"
    );
    grab(g.as_mut(), dino, 6, 7).unwrap();
    walk(g.as_mut(), dino, &[(6, 6), (7, 6)]);
    put(g.as_mut(), dino, 8, 7).unwrap();
    assert_eq!(item(g.as_ref(), dino, 8, 7), the_fossil);
    // The snapshot lists where fossils lie, and no more.
    let lying = &g.snapshot()["fossils"];
    assert!(lying.as_array().unwrap().contains(&json!({"x": 8, "y": 7})));
}

#[test]
fn grab_and_put_refuse_what_the_rules_forbid() {
    let mut g = game();
    let dino = by_fossil(g.as_mut());
    let other = dino_at(g.as_mut(), 3, 7);
    walk(g.as_mut(), other, &[(4, 7)]);
    refused(grab(g.as_mut(), dino, 7, 7), "out of range");
    refused(grab(g.as_mut(), dino, 6, 6), "nothing there");
    refused(grab(g.as_mut(), dino, 4, 7), "cannot carry");
    refused(grab(g.as_mut(), dino, 5, 6), "cannot carry"); // itself
    refused(grab(g.as_mut(), LAB0, 0, 7), "only a dino");
    assert_eq!(item(g.as_ref(), dino, 4, 7)["type"], "dino");
    let the_fossil = fossil(g.as_ref(), dino, 6, 7);
    grab(g.as_mut(), dino, 6, 7).unwrap();
    refused(put(g.as_mut(), dino, 4, 7), "not free");
    refused(put(g.as_mut(), dino, 5, 5), "not free"); // a wall
    refused(put(g.as_mut(), dino, 5, 6), "not free"); // itself
    refused(put(g.as_mut(), dino, 7, 7), "out of range");
    refused(put(g.as_mut(), LAB0, 0, 7), "only a dino");
    assert_eq!(held(g.as_ref(), dino), the_fossil);
}

#[test]
fn a_fossil_dropped_on_your_lab_raises_income() {
    let mut g = game();
    let dino = by_fossil(g.as_mut());
    grab(g.as_mut(), dino, 6, 7).unwrap();
    walk(g.as_mut(), dino, &[(4, 6), (3, 7)]);
    let deposited = put(g.as_mut(), dino, 2, 7).unwrap();
    assert_eq!(deposited, json!({"type": "deposited", "fossils": 1}));
    let fossils = |g: &dyn DynGame, bot| g.handle_query(bot, &json!({"type": "fossils"})).unwrap();
    assert_eq!(fossils(g.as_ref(), LAB0), json!(1));
    assert_eq!(fossils(g.as_ref(), LAB1), json!(0));
    assert_eq!(held(g.as_ref(), dino), Value::Null);
    let before = bones(g.as_ref(), LAB0);
    g.end_tick();
    let earned = bones(g.as_ref(), LAB0) - before;
    assert_eq!(earned, u64::from(BASE_INCOME + INCOME_PER_FOSSIL));
    let teams = &g.snapshot()["teams"];
    assert_eq!(teams[0]["fossils"], json!(1));
    assert_eq!(teams[1]["fossils"], json!(0));
}

#[test]
fn stealing_moves_the_original_fossil_and_income_follows_current_lab_ownership() {
    let (mut g, owner, thief, fossil) = stocked_lab();
    assert_eq!(fossils(g.as_ref(), owner), 1);
    assert_eq!(fossils(g.as_ref(), thief), 0);
    let before0 = bones(g.as_ref(), LAB0);
    let before1 = bones(g.as_ref(), LAB1);
    g.end_tick();
    assert_eq!(
        bones(g.as_ref(), LAB0) - before0,
        u64::from(BASE_INCOME + INCOME_PER_FOSSIL)
    );
    assert_eq!(bones(g.as_ref(), LAB1) - before1, u64::from(BASE_INCOME));

    assert_eq!(grab(g.as_mut(), thief, 2, 2).unwrap(), fossil);
    assert_eq!(held(g.as_ref(), thief), fossil);
    assert_eq!(fossils(g.as_ref(), LAB0), 0);
    assert_eq!(
        fossils(g.as_ref(), thief),
        0,
        "carrying a stolen fossil does not earn income"
    );
    assert_eq!(g.snapshot()["teams"][0]["fossils"], json!(0));
    let before0 = bones(g.as_ref(), LAB0);
    let before1 = bones(g.as_ref(), LAB1);
    g.end_tick();
    assert_eq!(bones(g.as_ref(), LAB0) - before0, u64::from(BASE_INCOME));
    assert_eq!(bones(g.as_ref(), LAB1) - before1, u64::from(BASE_INCOME));

    walk(g.as_mut(), thief, &[(4, 2), (5, 2)]);
    assert_eq!(
        put(g.as_mut(), thief, 6, 2).unwrap(),
        json!({"type": "deposited", "fossils": 1})
    );
    assert_eq!(fossils(g.as_ref(), LAB1), 1);
    assert_eq!(g.snapshot()["teams"][1]["fossils"], json!(1));
    let before0 = bones(g.as_ref(), LAB0);
    let before1 = bones(g.as_ref(), LAB1);
    g.end_tick();
    assert_eq!(bones(g.as_ref(), LAB0) - before0, u64::from(BASE_INCOME));
    assert_eq!(
        bones(g.as_ref(), LAB1) - before1,
        u64::from(BASE_INCOME + INCOME_PER_FOSSIL)
    );
    assert_eq!(
        grab(g.as_mut(), thief, 6, 1).unwrap(),
        fossil,
        "redepositing never assigns a new fossil ID"
    );
}

#[test]
fn all_four_lab_tiles_share_one_inventory() {
    for (x, y, path) in [
        (2, 2, vec![]),
        (2, 1, vec![]),
        (1, 2, vec![(3, 3), (2, 3), (1, 3)]),
        (1, 1, vec![(3, 3), (2, 3), (1, 3), (0, 3), (0, 2), (0, 1)]),
    ] {
        let (mut g, _, thief, fossil) = stocked_lab();
        walk(g.as_mut(), thief, &path);
        assert_eq!(grab(g.as_mut(), thief, x, y).unwrap(), fossil);
        assert_eq!(fossils(g.as_ref(), LAB0), 0);
        assert_eq!(g.snapshot()["fossils"], json!([]));
    }
}

#[test]
fn owners_can_withdraw_and_redeposit_without_creating_fossils() {
    let (mut g, owner, _, fossil) = stocked_lab();
    walk(g.as_mut(), owner, &[(3, 3), (2, 3)]);
    for _ in 0..5 {
        assert_eq!(grab(g.as_mut(), owner, 2, 2).unwrap(), fossil);
        assert_eq!(fossils(g.as_ref(), owner), 0);
        assert_eq!(
            put(g.as_mut(), owner, 1, 2).unwrap(),
            json!({"type": "deposited", "fossils": 1})
        );
        assert_eq!(held(g.as_ref(), owner), Value::Null);
        assert_eq!(fossils(g.as_ref(), owner), 1);
    }
}

#[test]
fn lab_grabs_require_a_dino_free_hands_range_and_a_nonempty_inventory() {
    let (mut g, owner, thief, fossil) = stocked_lab();
    let before = g.snapshot();
    refused(grab(g.as_mut(), LAB0, 2, 2), "only a dino");
    refused(grab(g.as_mut(), owner, 2, 2), "out of range");
    refused(grab(g.as_mut(), thief, 1, 1), "out of range");
    assert_eq!(g.snapshot(), before);
    assert_eq!(grab(g.as_mut(), thief, 2, 2).unwrap(), fossil);
    let before = g.snapshot();
    refused(grab(g.as_mut(), thief, 2, 1), "already holding");
    assert_eq!(g.snapshot(), before);
    put(g.as_mut(), thief, 4, 2).unwrap();
    let before = g.snapshot();
    refused(grab(g.as_mut(), thief, 2, 1), "no stored fossils");
    assert_eq!(g.snapshot(), before);
    assert_eq!(held(g.as_ref(), thief), Value::Null);
    assert_eq!(fossils(g.as_ref(), LAB0), 0);
    assert_eq!(item(g.as_ref(), thief, 4, 2), fossil);
    // As with ground grabs/drops, these operations do not use movement.
    go(g.as_mut(), thief, 3, 3).unwrap();
}

#[test]
fn multiple_stored_fossils_are_taken_once_each_in_reverse_deposit_order() {
    let map = drawn(&[
        ".........",
        ".LL...LL.",
        ".LL.ffLL.",
        ".........",
        ".........",
    ]);
    let mut g: Box<dyn DynGame> = Box::new(with_config(json!({"maps": [map]})).unwrap());
    let owner = dino_at(g.as_mut(), 3, 2);
    let first = grab(g.as_mut(), owner, 4, 2).unwrap();
    put(g.as_mut(), owner, 2, 2).unwrap();
    walk(g.as_mut(), owner, &[(3, 3), (4, 3)]);
    let second = grab(g.as_mut(), owner, 5, 2).unwrap();
    assert_ne!(first, second);
    walk(g.as_mut(), owner, &[(3, 3)]);
    put(g.as_mut(), owner, 2, 2).unwrap();
    assert_eq!(fossils(g.as_ref(), LAB0), 2);
    assert_eq!(grab(g.as_mut(), owner, 2, 2).unwrap(), second);
    let before = g.snapshot();
    refused(grab(g.as_mut(), owner, 2, 2), "already holding");
    assert_eq!(g.snapshot(), before);
    assert_eq!(fossils(g.as_ref(), LAB0), 1);
    put(g.as_mut(), owner, 3, 2).unwrap();
    walk(g.as_mut(), owner, &[(2, 3)]);
    assert_eq!(grab(g.as_mut(), owner, 1, 2).unwrap(), first);
    assert_eq!(fossils(g.as_ref(), LAB0), 0);
    put(g.as_mut(), owner, 2, 4).unwrap();
    let before = g.snapshot();
    refused(grab(g.as_mut(), owner, 2, 2), "no stored fossils");
    assert_eq!(g.snapshot(), before);
    assert_eq!(g.snapshot()["fossils"].as_array().unwrap().len(), 2);
}

#[test]
fn stolen_fossils_drop_on_carrier_death_and_can_be_recovered() {
    let (mut g, owner, thief, fossil) = stocked_lab();
    grab(g.as_mut(), thief, 2, 2).unwrap();
    g.bot_failed(thief, &BotFailure::exception("test", "carrier died"));
    assert_eq!(fossil, item(g.as_ref(), owner, 3, 2));
    assert_eq!(fossils(g.as_ref(), LAB0), 0);
    assert_eq!(fossils(g.as_ref(), LAB1), 0);
    assert_eq!(grab(g.as_mut(), owner, 3, 2).unwrap(), fossil);
    walk(g.as_mut(), owner, &[(3, 3)]);
    put(g.as_mut(), owner, 2, 2).unwrap();
    assert_eq!(fossils(g.as_ref(), LAB0), 1);
}

#[test]
fn fossil_tie_break_uses_current_lab_inventory_not_lifetime_deposits() {
    let (mut g, _, thief, _) = stocked_lab();
    assert_eq!(
        verdict(g.as_ref()),
        (Some(TeamId(0)), "most fossils".into())
    );
    grab(g.as_mut(), thief, 2, 2).unwrap();
    assert_eq!(
        verdict(g.as_ref()).1,
        "coin toss",
        "carried fossils do not count for either lab"
    );
    walk(g.as_mut(), thief, &[(4, 2), (5, 2)]);
    put(g.as_mut(), thief, 6, 2).unwrap();
    assert_eq!(
        verdict(g.as_ref()),
        (Some(TeamId(1)), "most fossils".into())
    );
}

#[test]
fn a_fossil_cannot_go_into_the_enemy_lab() {
    let mut g = game();
    let dino = by_fossil(g.as_mut());
    let the_fossil = fossil(g.as_ref(), dino, 6, 7);
    grab(g.as_mut(), dino, 6, 7).unwrap();
    let path: Vec<(u64, u64)> = (6..=12).map(|x| (x, 6)).collect();
    walk(g.as_mut(), dino, &path);
    refused(put(g.as_mut(), dino, 13, 7), "not your lab");
    assert_eq!(held(g.as_ref(), dino), the_fossil);
    assert_eq!(g.snapshot()["teams"][1]["fossils"], json!(0));
}

#[test]
fn grab_stays_on_the_board() {
    let mut g = game();
    let spawned = spawn(g.as_mut(), LAB1, 15, 7).unwrap();
    let dino = BotId(spawned["bot_id"].as_u64().unwrap());
    refused(grab(g.as_mut(), dino, 16, 7), "off the board");
}

#[test]
fn a_failed_carrier_leaves_its_fossil_behind() {
    let mut g = game();
    let dino = by_fossil(g.as_mut());
    grab(g.as_mut(), dino, 6, 7).unwrap();
    g.bot_failed(dino, &BotFailure::exception("RuntimeError", "boom"));
    let fossils = g.snapshot()["fossils"].as_array().unwrap().clone();
    assert!(fossils.contains(&json!({"x": 5, "y": 6})));
    assert!(!fossils.contains(&json!({"x": 6, "y": 7})));
}

fn with_config(config: Value) -> Result<Ucbc2027, EngineError> {
    in_set(0, config)
}

fn in_set(set_index: u32, config: Value) -> Result<Ucbc2027, EngineError> {
    Ucbc2027::create(&SetSetup::new(
        set_index,
        vec![TeamId(0), TeamId(1)],
        0,
        Some(config),
    ))
}

/// A map file in base64: `L` lab, `f` fossil, `#` wall, anything else empty.
fn drawn(rows: &[&str]) -> String {
    use proto::{Environment, Item};
    let tiles = rows
        .concat()
        .chars()
        .map(|ch| {
            let (environment, item) = match ch {
                'L' => (Environment::Lab, Item::None),
                'f' => (Environment::Empty, Item::Fossil),
                '#' => (Environment::Wall, Item::None),
                _ => (Environment::Empty, Item::None),
            };
            proto::Tile {
                environment: environment as i32,
                item: item as i32,
            }
        })
        .collect();
    let file = proto::Map {
        width: rows[0].len() as u32,
        height: rows.len() as u32,
        tiles,
    };
    BASE64.encode(file.encode_to_vec())
}

#[test]
fn a_set_plays_on_the_map_in_game_config() {
    let map = drawn(&["LL....", "LL..LL", "...fLL"]);
    let g = with_config(json!({"maps": [map]})).unwrap();
    let state = Game::snapshot(&g);
    assert_eq!(state.environment.len(), 3);
    assert_eq!(state.environment[0].len(), 6);
    assert_eq!(state.fossils, [Coord::new(3, 2)]);
    let lab1 = &state.units[1].unit;
    assert_eq!(
        *lab1,
        UnitView::Lab {
            id: 1,
            origin: Coord::new(4, 1),
            health: LAB_HEALTH,
            vision: 2,
        }
    );
}

#[test]
fn one_map_plays_every_set_and_several_one_each() {
    let wide = drawn(&["LL....", "LL..LL", "....LL"]);
    let tall = drawn(&["LL", "LL", "..", "LL", "LL"]);
    let width = |g: Ucbc2027| Game::snapshot(&g).environment[0].len();
    for set in 0..3 {
        assert_eq!(width(in_set(set, json!({"maps": [wide]})).unwrap()), 6);
    }
    let both = json!({"maps": [wide, tall]});
    assert_eq!(width(in_set(0, both.clone()).unwrap()), 6);
    assert_eq!(width(in_set(1, both.clone()).unwrap()), 2);
    match in_set(2, both) {
        Err(EngineError::Config(message)) => {
            assert!(message.contains("set 2 has no map"), "{message}")
        }
        Err(other) => panic!("expected a config error, got {other}"),
        Ok(_) => panic!("set 2 has no map"),
    }
}

#[test]
fn a_bad_map_in_game_config_is_a_config_error() {
    for (config, why) in [
        (json!({"maps": "x"}), "expected a list"),
        (json!({"maps": []}), "set 0 has no map"),
        (json!({"maps": [3]}), "expected a base64 string"),
        (json!({"maps": ["not base64!"]}), "Invalid"),
        (
            json!({"maps": [BASE64.encode([0xff, 0xff])]}),
            "not a map file",
        ),
    ] {
        match with_config(config) {
            Err(EngineError::Config(message)) => {
                assert!(message.starts_with("game_config.maps"), "{message}");
                assert!(message.contains(why), "{message:?} should say {why:?}");
            }
            Err(other) => panic!("expected a config error, got {other}"),
            Ok(_) => panic!("expected {why:?}"),
        }
    }
    // Without a map, the standard one.
    let standard = with_config(json!({})).unwrap();
    assert_eq!(Game::snapshot(&standard).environment.len(), 16);
}

/// The set's outcome if it ended now: (winner, detail).
fn verdict(game: &dyn DynGame) -> (Option<TeamId>, String) {
    let outcome = game.tick_limit(1000);
    (outcome.winner, outcome.detail)
}

#[test]
fn the_most_points_win_at_the_tick_limit() {
    let mut g = game();
    dino_at(g.as_mut(), 0, 7);
    assert_eq!(verdict(g.as_ref()), (Some(TeamId(1)), "most points".into()));
}

#[test]
fn even_points_go_to_the_most_fossils() {
    let mut g = game();
    let dino = by_fossil(g.as_mut());
    grab(g.as_mut(), dino, 6, 7).unwrap();
    walk(g.as_mut(), dino, &[(4, 6), (3, 7)]);
    put(g.as_mut(), dino, 2, 7).unwrap();
    spawn(g.as_mut(), LAB1, 15, 7).unwrap();
    assert_eq!(
        verdict(g.as_ref()),
        (Some(TeamId(0)), "most fossils".into())
    );
}

#[test]
fn then_to_the_highest_level_dino() {
    let mut g = game();
    dino_at(g.as_mut(), 0, 7);
    let spawned = spawn(g.as_mut(), LAB1, 15, 7).unwrap();
    let dino = BotId(spawned["bot_id"].as_u64().unwrap());
    g.bot_failed(dino, &BotFailure::exception("RuntimeError", "boom"));
    let detail = "highest level dino".to_string();
    assert_eq!(verdict(g.as_ref()), (Some(TeamId(0)), detail));
}

#[test]
fn a_full_tie_is_a_coin_toss_on_the_seed() {
    let toss = |seed| {
        let setup = SetSetup::new(0, vec![TeamId(0), TeamId(1)], seed, None);
        verdict(&Ucbc2027::create(&setup).unwrap())
    };
    assert_eq!(toss(0), (Some(TeamId(0)), "coin toss".into()));
    assert_eq!(toss(1), (Some(TeamId(1)), "coin toss".into()));
}

#[test]
fn a_merge_adds_levels_and_takes_the_target_tile() {
    let mut g = game();
    let dino = dino_at(g.as_mut(), 3, 7);
    let other = dino_at(g.as_mut(), 3, 8);
    assert_eq!(item(g.as_ref(), dino, 3, 8)["id"], json!(other.0));
    let merged = merge(g.as_mut(), dino, other).unwrap();
    let health = 2 * DINO_HEALTH;
    assert_eq!(
        merged,
        json!({"type": "dino", "id": dino.0, "pos": {"x": 3, "y": 8}, "level": 2, "health": health, "held": null, "vision": 3})
    );
    assert_eq!(item(g.as_ref(), dino, 3, 7), Value::Null);
    assert_eq!(
        item(g.as_ref(), dino, 3, 8),
        json!({"type": "dino", "id": dino.0, "team": 0, "level": 2})
    );
    assert!(g.team_of(other).is_none());
    let ids: Vec<Value> = g.snapshot()["units"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["id"].clone())
        .collect();
    assert_eq!(ids, [json!(0), json!(1), json!(dino.0)]);
    // The move is still unused.
    go(g.as_mut(), dino, 4, 8).unwrap();
}

#[test]
fn merges_per_turn_are_limited() {
    let mut g = game();
    let dino = dino_at(g.as_mut(), 0, 8);
    let others: Vec<BotId> = (0..=MERGES_OR_SPLITS_PER_TURN)
        .map(|i| dino_at(g.as_mut(), 0, 7 - u64::from(i)))
        .collect();
    for &other in &others[..MERGES_OR_SPLITS_PER_TURN as usize] {
        merge(g.as_mut(), dino, other).unwrap();
    }
    let last = *others.last().unwrap();
    refused(merge(g.as_mut(), dino, last), "already merged");
    g.end_step(dino);
    merge(g.as_mut(), dino, last).unwrap();
}

#[test]
fn a_merge_refuses_what_the_rules_forbid() {
    let mut g = game();
    let dino = dino_at(g.as_mut(), 3, 7);
    let far = dino_at(g.as_mut(), 3, 9);
    let spawned = spawn(g.as_mut(), LAB1, 12, 7).unwrap();
    let enemy = BotId(spawned["bot_id"].as_u64().unwrap());
    refused(merge(g.as_mut(), LAB0, dino), "only a dino");
    refused(merge(g.as_mut(), dino, dino), "itself");
    refused(merge(g.as_mut(), dino, BotId(99)), "no such bot");
    refused(merge(g.as_mut(), dino, LAB0), "only merge with a dino");
    refused(merge(g.as_mut(), dino, LAB1), "not your team");
    refused(merge(g.as_mut(), dino, enemy), "not your team");
    refused(merge(g.as_mut(), dino, far), "out of range");
    assert_eq!(me(g.as_ref(), dino)["level"], json!(1));
    assert_eq!(item(g.as_ref(), dino, 3, 9)["id"], json!(far.0));
    // None of that used the merge.
    walk(g.as_mut(), far, &[(3, 8)]);
    merge(g.as_mut(), dino, far).unwrap();
}

#[test]
fn a_split_allocates_levels_and_health_and_queues_the_new_dino() {
    let mut g = game();
    let dino = stacked(g.as_mut(), 3);
    assert_eq!(me(g.as_ref(), dino)["health"], json!(3 * DINO_HEALTH));
    let new = split(g.as_mut(), dino, 3, 7, 1, 7).unwrap();
    let id = new["id"].as_u64().unwrap();
    assert_eq!(
        new,
        json!({"type": "dino", "id": id, "pos": {"x": 3, "y": 7}, "level": 1, "health": 7, "held": null, "vision": 3})
    );
    let rest = me(g.as_ref(), dino);
    assert_eq!(rest["level"], json!(2));
    assert_eq!(rest["health"], json!(3 * DINO_HEALTH - 7));
    assert_eq!(rest["pos"], json!({"x": 3, "y": 8}));
    assert_eq!(
        item(g.as_ref(), dino, 3, 7),
        json!({"type": "dino", "id": id, "team": 0, "level": 1})
    );
    assert_eq!(g.team_of(BotId(id)), Some(TeamId(0)));
    let ids: Vec<Value> = g.snapshot()["units"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["id"].clone())
        .collect();
    assert_eq!(*ids.last().unwrap(), json!(id));
    // The move is still unused.
    go(g.as_mut(), dino, 4, 8).unwrap();
}

#[test]
fn merges_and_splits_share_one_budget() {
    let mut g = game();
    let dino = stacked(g.as_mut(), 2);
    let other = dino_at(g.as_mut(), 3, 9);
    split(g.as_mut(), dino, 3, 7, 1, 10).unwrap();
    refused(merge(g.as_mut(), dino, other), "already merged or split");
    g.end_step(dino);
    merge(g.as_mut(), dino, other).unwrap();
    refused(
        split(g.as_mut(), dino, 3, 8, 1, 10),
        "already merged or split",
    );
    g.end_step(dino);
    split(g.as_mut(), dino, 3, 8, 1, 10).unwrap();
}

#[test]
fn a_level_four_dino_can_allocate_levels_and_health_independently() {
    for (level, health) in [(2, 20), (1, 7), (3, 39), (1, 1), (2, 31)] {
        let mut g = game();
        let dino = stacked(g.as_mut(), 4);
        let new = split(g.as_mut(), dino, 3, 7, level, health).unwrap();
        let original = me(g.as_ref(), dino);
        assert_eq!(new["level"], json!(level));
        assert_eq!(new["health"], json!(health));
        assert_eq!(original["level"], json!(4 - level));
        assert_eq!(
            original["health"],
            json!(4 * u64::from(DINO_HEALTH) - health)
        );
        assert_eq!(
            new["health"].as_u64().unwrap() + original["health"].as_u64().unwrap(),
            4 * u64::from(DINO_HEALTH)
        );
    }
}

#[test]
fn repeated_splits_and_merges_do_not_create_health() {
    let mut g = game();
    let dino = stacked(g.as_mut(), 2);
    for _ in 0..10 {
        let new = split(g.as_mut(), dino, 3, 7, 1, 7).unwrap();
        let child = BotId(new["id"].as_u64().unwrap());
        assert_eq!(me(g.as_ref(), dino)["health"], json!(2 * DINO_HEALTH - 7));
        g.end_step(dino);
        merge(g.as_mut(), dino, child).unwrap();
        assert_eq!(me(g.as_ref(), dino)["health"], json!(2 * DINO_HEALTH));
        assert_eq!(me(g.as_ref(), dino)["level"], json!(2));
        g.end_step(dino);
        go(g.as_mut(), dino, 3, 8).unwrap();
        g.end_step(dino);
    }
}

#[test]
fn a_dino_with_one_health_cannot_split() {
    let mut g = game();
    let dino = stacked(g.as_mut(), 3);
    split(g.as_mut(), dino, 3, 7, 1, u64::from(3 * DINO_HEALTH - 1)).unwrap();
    g.end_step(dino);
    let before = g.snapshot();
    refused(split(g.as_mut(), dino, 4, 8, 1, 1), "health must be");
    assert_eq!(g.snapshot(), before);
    for omitted in [true, false] {
        let mut query = json!({"type": "can_split", "x": 4, "y": 8, "level": 1});
        if !omitted {
            query["health"] = Value::Null;
        }
        assert_eq!(g.handle_query(dino, &query).unwrap(), json!(false));
        query["type"] = json!("split");
        refused(g.apply_action(dino, &query), "health must be");
        assert_eq!(g.snapshot(), before);
    }
}

#[test]
fn omitted_or_null_split_health_is_even_and_conserved() {
    for omitted in [true, false] {
        for health in [40, 39, 3, 2] {
            let mut g = game();
            let original = stacked(g.as_mut(), 4);
            let dino = if health < 40 {
                let allocated = split(g.as_mut(), original, 3, 7, 3, health).unwrap();
                g.end_step(original);
                BotId(allocated["id"].as_u64().unwrap())
            } else {
                original
            };
            let level = me(g.as_ref(), dino)["level"].as_u64().unwrap();
            let mut query = json!({"type": "can_split", "x": 4, "y": 8, "level": 1});
            if !omitted {
                query["health"] = Value::Null;
            }
            assert_eq!(g.handle_query(dino, &query).unwrap(), json!(true));
            query["type"] = json!("split");
            let child = g.apply_action(dino, &query).unwrap();
            assert_eq!(child["level"], json!(1));
            assert_eq!(child["health"], json!(health / 2));
            let original = me(g.as_ref(), dino);
            assert_eq!(original["level"], json!(level - 1));
            assert_eq!(original["health"], json!(health - health / 2));
            assert_eq!(
                original["health"].as_u64().unwrap() + child["health"].as_u64().unwrap(),
                health
            );
        }
    }
}

#[test]
fn split_rejects_invalid_explicit_health_fields() {
    let mut g = game();
    let dino = stacked(g.as_mut(), 2);
    let before = g.snapshot();
    for health in [json!(-1), json!(1.5), json!(u64::from(u32::MAX) + 1)] {
        assert!(
            g.apply_action(
                dino,
                &json!({"type": "split", "x": 3, "y": 7, "level": 1, "health": health})
            )
            .is_err()
        );
        assert_eq!(g.snapshot(), before);
    }
    // Rejected payloads do not use the action budget.
    split(g.as_mut(), dino, 3, 7, 1, 5).unwrap();
}

#[test]
fn merging_uses_current_health_not_the_health_of_fresh_dinos() {
    let mut g = game();
    let (dino, enemy) = face_off(g.as_mut());
    let friend = dino_at(g.as_mut(), 3, 7);
    walk(
        g.as_mut(),
        friend,
        &[(4, 6), (5, 6), (6, 6), (7, 6), (8, 6)],
    );
    attack(g.as_mut(), enemy, dino).unwrap();
    g.end_step(enemy);
    let expected = me(g.as_ref(), dino)["health"].as_u64().unwrap()
        + me(g.as_ref(), friend)["health"].as_u64().unwrap();
    assert!(expected < u64::from(2 * DINO_HEALTH));
    merge(g.as_mut(), dino, friend).unwrap();
    assert_eq!(me(g.as_ref(), dino)["health"], json!(expected));
}

#[test]
fn splitting_keeps_the_carried_item_with_the_original_dino() {
    let mut g = game();
    let carrier = by_fossil(g.as_mut());
    grab(g.as_mut(), carrier, 6, 7).unwrap();
    let carried = held(g.as_ref(), carrier);
    let friend = dino_at(g.as_mut(), 3, 7);
    walk(g.as_mut(), friend, &[(4, 6)]);
    merge(g.as_mut(), carrier, friend).unwrap();
    g.end_step(carrier);
    let new = split(g.as_mut(), carrier, 5, 6, 1, 7).unwrap();
    assert_eq!(held(g.as_ref(), carrier), carried);
    assert_eq!(new["held"], Value::Null);
}

#[test]
fn a_split_refuses_what_the_rules_forbid() {
    let mut g = game();
    let small = dino_at(g.as_mut(), 0, 7);
    refused(split(g.as_mut(), small, 0, 6, 1, 5), "level 1 dino");
    let dino = stacked(g.as_mut(), 2);
    let other = dino_at(g.as_mut(), 3, 9);
    refused(split(g.as_mut(), LAB0, 3, 7, 1, 5), "only a dino");
    refused(split(g.as_mut(), dino, 3, 7, 0, 5), "level must be");
    refused(split(g.as_mut(), dino, 3, 7, 2, 5), "level must be");
    refused(split(g.as_mut(), dino, 3, 6, 1, 5), "out of range");
    refused(split(g.as_mut(), dino, 3, 9, 1, 5), "not free");
    refused(split(g.as_mut(), dino, 2, 8, 1, 5), "not free");
    refused(split(g.as_mut(), dino, 99, 8, 1, 5), "out of range");
    for health in [0, 20, 21, u64::from(u32::MAX)] {
        let before = g.snapshot();
        refused(split(g.as_mut(), dino, 3, 7, 1, health), "health must be");
        assert_eq!(
            g.snapshot(),
            before,
            "a refused split must not change state"
        );
    }
    assert_eq!(me(g.as_ref(), dino)["level"], json!(2));
    assert_eq!(item(g.as_ref(), dino, 3, 9)["id"], json!(other.0));
    // None of that used the split.
    split(g.as_mut(), dino, 3, 7, 1, 5).unwrap();
}

#[test]
fn merged_health_is_capped() {
    let mut g = game();
    for _ in 0..SPAWN_COST {
        g.end_tick();
    }
    let ring = [(0, 9), (0, 8), (0, 7), (0, 6), (1, 6), (2, 6)];
    let dinos: Vec<BotId> = ring
        .iter()
        .map(|&(x, y)| dino_at(g.as_mut(), x, y))
        .collect();
    for &other in &dinos[1..] {
        merge(g.as_mut(), dinos[0], other).unwrap();
        g.end_step(dinos[0]);
    }
    let me = me(g.as_ref(), dinos[0]);
    const { assert!(DINO_HEALTH * 6 > DINO_MAX_HEALTH) };
    assert_eq!(me["level"], json!(6));
    assert_eq!(me["health"], json!(DINO_MAX_HEALTH));
    assert_eq!(me["pos"], json!({"x": 2, "y": 6}));
}

#[test]
fn a_merge_takes_the_target_load_and_leaves_its_own() {
    // The target holds; the merger holds nothing.
    let mut g = game();
    let carrier = by_fossil(g.as_mut());
    let the_fossil = fossil(g.as_ref(), carrier, 6, 7);
    grab(g.as_mut(), carrier, 6, 7).unwrap();
    let dino = dino_at(g.as_mut(), 3, 7);
    walk(g.as_mut(), dino, &[(4, 6)]);
    merge(g.as_mut(), dino, carrier).unwrap();
    assert_eq!(held(g.as_ref(), dino), the_fossil);
    assert_eq!(item(g.as_ref(), dino, 4, 6), Value::Null);

    // The merger holds; the target holds nothing.
    let mut g = game();
    let carrier = by_fossil(g.as_mut());
    let the_fossil = fossil(g.as_ref(), carrier, 6, 7);
    grab(g.as_mut(), carrier, 6, 7).unwrap();
    let dino = dino_at(g.as_mut(), 3, 7);
    walk(g.as_mut(), dino, &[(4, 6)]);
    merge(g.as_mut(), carrier, dino).unwrap();
    assert_eq!(held(g.as_ref(), carrier), the_fossil);
    assert_eq!(item(g.as_ref(), carrier, 5, 6), Value::Null);

    // Both hold: the merger's goes down where it stood.
    let mut g = game();
    let first = by_fossil(g.as_mut());
    let near = fossil(g.as_ref(), first, 6, 7);
    grab(g.as_mut(), first, 6, 7).unwrap();
    walk(g.as_mut(), first, &[(6, 6), (7, 6), (8, 6)]);
    put(g.as_mut(), first, 7, 7).unwrap();
    let far = fossil(g.as_ref(), first, 9, 7);
    assert_ne!(near, far, "two fossils, two ids");
    grab(g.as_mut(), first, 9, 7).unwrap();
    let second = dino_at(g.as_mut(), 3, 7);
    walk(g.as_mut(), second, &[(4, 6), (5, 6), (6, 6)]);
    grab(g.as_mut(), second, 7, 7).unwrap();
    walk(g.as_mut(), second, &[(7, 6)]);
    merge(g.as_mut(), second, first).unwrap();
    assert_eq!(me(g.as_ref(), second)["pos"], json!({"x": 8, "y": 6}));
    assert_eq!(held(g.as_ref(), second), far);
    assert_eq!(item(g.as_ref(), second, 7, 6), near);
}

#[test]
fn an_absorbed_dino_does_not_step_again() {
    let mut g = game();
    let dino = dino_at(g.as_mut(), 3, 7);
    let other = dino_at(g.as_mut(), 3, 8);
    merge(g.as_mut(), dino, other).unwrap();
    assert!(g.team_of(other).is_none());
    assert!(!g.schedule().contains(&other));
}

#[test]
fn damage_is_the_level_gap_squared_and_half_that_upward() {
    assert_eq!(old_damage(1, 1), EQUAL_LEVEL_DAMAGE);
    assert_eq!(old_damage(3, 3), EQUAL_LEVEL_DAMAGE);
    assert_eq!(old_damage(3, 1), 4);
    assert_eq!(old_damage(4, 1), 9);
    assert_eq!(old_damage(1, 3), 2);
    assert_eq!(old_damage(1, 4), 4);
    // Never nothing.
    assert_eq!(old_damage(2, 1), 1);
    assert_eq!(old_damage(1, 2), 1);
}

#[test]
fn an_attack_costs_bones_and_happens_a_limited_number_of_times_per_turn() {
    let mut g = game();
    let (ours, theirs) = face_off(g.as_mut());
    let before = bones(g.as_ref(), LAB0);
    for i in 1..=ATTACKS_PER_TURN {
        assert_eq!(attack(g.as_mut(), ours, theirs).unwrap(), Value::Null);
        let health = DINO_HEALTH - i * damage(1, 1);
        assert_eq!(me(g.as_ref(), theirs)["health"], json!(health));
    }
    let spent = u64::from(ATTACKS_PER_TURN * ATTACK_COST);
    assert_eq!(bones(g.as_ref(), LAB0), before - spent);
    refused(attack(g.as_mut(), ours, theirs), "already attacked");
    // The move is still unused.
    go(g.as_mut(), ours, 9, 5).unwrap();
    g.end_step(ours);
    attack(g.as_mut(), ours, theirs).unwrap();
}

#[test]
fn an_attack_refuses_what_the_rules_forbid() {
    let mut g = game();
    let (ours, theirs) = face_off(g.as_mut());
    let friend = dino_at(g.as_mut(), 3, 7);
    walk(
        g.as_mut(),
        friend,
        &[(4, 6), (5, 6), (6, 6), (7, 6), (8, 6)],
    );
    refused(attack(g.as_mut(), LAB0, theirs), "only a dino");
    refused(attack(g.as_mut(), ours, ours), "own team");
    refused(attack(g.as_mut(), ours, friend), "own team");
    refused(attack(g.as_mut(), ours, BotId(99)), "no such bot");
    refused(attack(g.as_mut(), ours, LAB1), "out of range");
    refused(attack(g.as_mut(), friend, theirs), "out of range");
    assert_eq!(me(g.as_ref(), theirs)["health"], json!(DINO_HEALTH));
    // Spend the rest of team 0's bones on spawns.
    let ring = [(0, 6), (0, 7), (0, 8), (0, 9), (1, 6), (2, 6)];
    for &(x, y) in &ring[..(bones(g.as_ref(), LAB0) / u64::from(SPAWN_COST)) as usize] {
        dino_at(g.as_mut(), x, y);
    }
    assert!(bones(g.as_ref(), LAB0) < u64::from(ATTACK_COST));
    refused(attack(g.as_mut(), ours, theirs), "not enough bones");
    assert_eq!(me(g.as_ref(), theirs)["health"], json!(DINO_HEALTH));
    // None of that used the attack.
    for _ in 0..ATTACK_COST / BASE_INCOME {
        g.end_tick();
    }
    attack(g.as_mut(), ours, theirs).unwrap();
}

#[test]
fn a_dino_with_no_health_dies_and_drops_its_load() {
    let mut g = game();
    let (ours, theirs) = face_off(g.as_mut());
    let the_fossil = held(g.as_ref(), theirs);
    assert_eq!(the_fossil["type"], json!("fossil"));
    let hits = DINO_HEALTH.div_ceil(damage(1, 1));
    // Slower damage can require more attacks; fund the test without changing costs.
    while bones(g.as_ref(), LAB0) < u64::from(hits * ATTACK_COST) {
        g.end_tick();
    }
    for _ in 1..hits {
        attack(g.as_mut(), ours, theirs).unwrap();
        g.end_step(ours);
    }
    attack(g.as_mut(), ours, theirs).unwrap();
    assert!(g.team_of(theirs).is_none());
    assert!(!g.schedule().contains(&theirs));
    assert_eq!(item(g.as_ref(), ours, 10, 6), the_fossil);
    g.end_step(ours);
    refused(attack(g.as_mut(), ours, theirs), "no such bot");
}

#[test]
fn a_bigger_dino_hits_harder() {
    let mut g = game();
    let (ours, theirs) = face_off(g.as_mut());
    let friend = dino_at(g.as_mut(), 3, 7);
    walk(
        g.as_mut(),
        friend,
        &[(4, 6), (5, 6), (6, 6), (7, 6), (8, 6)],
    );
    merge(g.as_mut(), friend, ours).unwrap();
    attack(g.as_mut(), friend, theirs).unwrap();
    let health = DINO_HEALTH - damage(2, 1);
    assert_eq!(me(g.as_ref(), theirs)["health"], json!(health));
}

#[test]
fn live_attacks_apply_revised_multiplicative_damage_instead_of_the_old_quadratic() {
    let mut g = game();
    let attacker = stacked(g.as_mut(), 3);
    let spawned = spawn(g.as_mut(), LAB1, 12, 6).unwrap();
    g.end_step(LAB1);
    let target = BotId(spawned["bot_id"].as_u64().unwrap());
    walk(g.as_mut(), target, &[(11, 6), (10, 6)]);
    walk(
        g.as_mut(),
        attacker,
        &[(3, 7), (4, 6), (5, 6), (6, 6), (7, 6), (8, 6), (9, 6)],
    );
    assert_eq!(damage(3, 1), 2);
    assert_eq!(old_damage(3, 1), 4);
    let before = bones(g.as_ref(), LAB0);
    attack(g.as_mut(), attacker, target).unwrap();
    assert_eq!(me(g.as_ref(), target)["health"], json!(DINO_HEALTH - 2));
    assert_eq!(bones(g.as_ref(), LAB0), before - u64::from(ATTACK_COST));
}

#[track_caller]
fn unseen(game: &dyn DynGame, bot: BotId, x: u64, y: u64) {
    for kind in ["item", "environment"] {
        match game.handle_query(bot, &json!({"type": kind, "x": x, "y": y})) {
            Err(QueryError::Rejected(message)) => assert!(message.contains("out of vision")),
            other => panic!("expected ({x}, {y}) out of vision, got {other:?}"),
        }
    }
}

#[test]
fn a_lab_sees_two_tiles_from_its_footprint() {
    let g = game();
    assert_eq!(me(g.as_ref(), LAB0)["vision"], json!(2));
    // Its tiles are (1, 7) to (2, 8).
    item(g.as_ref(), LAB0, 4, 10);
    item(g.as_ref(), LAB0, 0, 5);
    unseen(g.as_ref(), LAB0, 5, 7);
    unseen(g.as_ref(), LAB0, 1, 4);
}

#[test]
fn a_dino_sees_three_tiles_and_more_as_it_levels() {
    let mut g = game();
    let dino = dino_at(g.as_mut(), 3, 7);
    assert_eq!(me(g.as_ref(), dino)["vision"], json!(3));
    item(g.as_ref(), dino, 6, 4);
    unseen(g.as_ref(), dino, 7, 7);
    let other = dino_at(g.as_mut(), 3, 8);
    merge(g.as_mut(), dino, other).unwrap();
    g.end_step(dino);
    // Level 2, at (3, 8): still three.
    assert_eq!(me(g.as_ref(), dino)["vision"], json!(3));
    unseen(g.as_ref(), dino, 7, 8);
    let third = dino_at(g.as_mut(), 3, 9);
    merge(g.as_mut(), dino, third).unwrap();
    // Level 3, at (3, 9): four.
    assert_eq!(me(g.as_ref(), dino)["vision"], json!(4));
    item(g.as_ref(), dino, 7, 9);
    unseen(g.as_ref(), dino, 8, 9);
}

#[test]
fn off_the_board_is_not_out_of_vision() {
    let g = game();
    let query = json!({"type": "item", "x": 99, "y": 7});
    match g.handle_query(LAB0, &query) {
        Err(QueryError::Rejected(message)) => assert!(message.contains("off the board")),
        other => panic!("expected off the board, got {other:?}"),
    }
}
