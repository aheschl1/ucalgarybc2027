//! Artifact/beacon control through public actions, including same-turn transfers.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use prost::Message;
use serde_json::{Value, json};
use ucbc_2027::{Ucbc2027, proto};
use ucbc_engine::{BotFailure, BotId, DynGame, Game, SetSetup, TeamId};

const LAB0: BotId = BotId(0);
const LAB1: BotId = BotId(1);

fn game() -> Box<dyn DynGame> {
    game_with_artifacts(&[(5, 3)])
}

fn game_with_artifacts(artifacts: &[(usize, usize)]) -> Box<dyn DynGame> {
    game_with_terrain(
        &artifacts
            .iter()
            .map(|&(x, y)| (x, y, proto::Environment::Artifact))
            .collect::<Vec<_>>(),
    )
}

fn game_with_terrain(terrain: &[(usize, usize, proto::Environment)]) -> Box<dyn DynGame> {
    let rows = [
        "............",
        ".LL......LL.",
        ".LL......LL.",
        "............",
        "............",
        "............",
        "............",
    ];
    let mut map = proto::Map {
        width: 12,
        height: 7,
        tiles: rows
            .concat()
            .chars()
            .map(|ch| proto::Tile {
                environment: match ch {
                    'L' => proto::Environment::Lab,
                    _ => proto::Environment::Empty,
                } as i32,
                item: proto::Item::None as i32,
            })
            .collect(),
    };
    for &(x, y, environment) in terrain {
        map.tiles[y * 12 + x].environment = environment as i32;
    }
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

fn walk(g: &mut dyn DynGame, bot: BotId, path: &[(usize, usize)]) {
    for &(x, y) in path {
        act(g, bot, json!({"type": "move", "x": x, "y": y}));
    }
}

fn owner(g: &dyn DynGame) -> Value {
    g.snapshot()["artifacts"][0]["owner"].clone()
}

fn contest() -> (Box<dyn DynGame>, BotId, BotId) {
    let mut g = game();
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    walk(g.as_mut(), a, &[(4, 2)]);
    let b = spawn(g.as_mut(), LAB1, 8, 2);
    walk(g.as_mut(), b, &[(7, 2), (6, 2), (5, 2)]);
    assert_eq!(owner(g.as_ref()), json!(0));
    (g, a, b)
}

#[test]
fn first_diagonal_touch_claims_immediately_and_enemy_presence_cannot_displace_it() {
    let mut g = game();
    assert_eq!(owner(g.as_ref()), Value::Null);
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    assert_eq!(owner(g.as_ref()), Value::Null); // Two tiles away is not adjacent.
    walk(g.as_mut(), a, &[(4, 2)]); // Diagonal touch at (5, 3).
    assert_eq!(owner(g.as_ref()), json!(0));
    assert_eq!(
        query(
            g.as_ref(),
            a,
            json!({"type": "artifact_owner", "x": 5, "y": 3})
        ),
        json!(0)
    );
    let b = spawn(g.as_mut(), LAB1, 8, 2);
    walk(g.as_mut(), b, &[(7, 2), (6, 2)]);
    assert_eq!(owner(g.as_ref()), json!(0));
    assert_eq!(
        query(g.as_ref(), LAB0, json!({"type": "artifacts"})),
        json!(1)
    );
    assert_eq!(
        query(g.as_ref(), LAB1, json!({"type": "artifacts"})),
        json!(0)
    );
    // A query and a refused move cannot change ownership or use the move budget.
    let before = g.snapshot();
    assert_eq!(
        query(g.as_ref(), b, json!({"type": "can_move", "x": 5, "y": 3})),
        json!(false)
    );
    assert!(
        g.apply_action(b, &json!({"type": "move", "x": 5, "y": 3}))
            .is_err()
    );
    assert_eq!(g.snapshot(), before);
    walk(g.as_mut(), a, &[(3, 2)]);
    assert_eq!(owner(g.as_ref()), json!(1)); // Enemy was already touching: no extra action needed.
}

#[test]
fn empty_hills_retain_the_last_owner_and_first_arrival_is_not_team_priority() {
    let mut g = game();
    let b = spawn(g.as_mut(), LAB1, 8, 2);
    walk(g.as_mut(), b, &[(7, 2), (6, 2)]);
    assert_eq!(owner(g.as_ref()), json!(1));
    walk(g.as_mut(), b, &[(7, 2)]);
    g.end_tick();
    assert_eq!(owner(g.as_ref()), json!(1));
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    walk(g.as_mut(), a, &[(4, 2)]);
    assert_eq!(owner(g.as_ref()), json!(0));
}

#[test]
fn every_friendly_guard_must_leave_or_die_before_an_enemy_can_capture() {
    let (mut g, a, b) = contest();
    let guard = spawn(g.as_mut(), LAB0, 3, 3);
    walk(g.as_mut(), guard, &[(4, 3)]);
    g.bot_failed(a, &BotFailure::exception("RuntimeError", "guard failed"));
    assert_eq!(owner(g.as_ref()), json!(0));
    // An actual combat death of the final defender transfers control immediately.
    while g.team_of(guard).is_some() {
        if query(g.as_ref(), b, json!({"type": "bones"}))
            .as_u64()
            .unwrap()
            < 5
        {
            g.end_tick();
            continue;
        }
        act(g.as_mut(), b, json!({"type": "attack", "bot_id": guard.0}));
    }
    assert_eq!(owner(g.as_ref()), json!(1));
}

#[test]
fn failing_the_last_guard_also_transfers_control_without_an_extra_enemy_move() {
    let (mut g, a, _) = contest();
    g.bot_failed(a, &BotFailure::Crash("guard crashed".into()));
    assert_eq!(owner(g.as_ref()), json!(1));
}

#[test]
fn merging_away_from_the_hill_transfers_control() {
    let (mut g, a, _) = contest();
    let ally = spawn(g.as_mut(), LAB0, 3, 2);
    act(g.as_mut(), a, json!({"type": "merge", "bot_id": ally.0}));
    assert_eq!(owner(g.as_ref()), json!(1));
}

#[test]
fn splitting_a_guard_next_to_an_enemy_hill_contests_but_does_not_steal_it() {
    let mut g = game();
    let b = spawn(g.as_mut(), LAB1, 8, 2);
    walk(g.as_mut(), b, &[(7, 2), (6, 2)]);
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    let ally = spawn(g.as_mut(), LAB0, 3, 3);
    act(g.as_mut(), a, json!({"type": "merge", "bot_id": ally.0}));
    act(
        g.as_mut(),
        a,
        json!({"type": "split", "x": 4, "y": 3, "level": 1}),
    );
    assert_eq!(owner(g.as_ref()), json!(1));
    walk(g.as_mut(), b, &[(7, 2)]);
    assert_eq!(owner(g.as_ref()), json!(0));
}

#[test]
fn artifacts_score_only_current_control_not_time_held_and_do_not_generate_income() {
    let (mut g, a, _) = contest();
    let bones = query(g.as_ref(), LAB0, json!({"type": "bones"}))
        .as_u64()
        .unwrap();
    assert_eq!(
        query(g.as_ref(), LAB0, json!({"type": "points"})),
        json!(bones + 100)
    );
    for _ in 0..10 {
        g.end_tick();
    }
    assert_eq!(
        query(g.as_ref(), LAB0, json!({"type": "bones"})),
        json!(bones + 10)
    );
    assert_eq!(
        query(g.as_ref(), LAB0, json!({"type": "points"})),
        json!(bones + 110)
    );
    assert_eq!(g.tick_limit(1000).winner, Some(TeamId(0)));
    walk(g.as_mut(), a, &[(3, 2)]);
    assert_eq!(
        query(g.as_ref(), LAB0, json!({"type": "points"})),
        json!(bones + 10)
    );
    assert_eq!(g.tick_limit(1000).winner, Some(TeamId(1)));
    let team = &g.snapshot()["teams"][1];
    assert_eq!(team["artifacts"], json!(1));
    assert_eq!(team["points"], json!(team["bones"].as_u64().unwrap() + 100));
}

#[test]
fn ownership_queries_are_read_only_and_require_a_visible_artifact_tile() {
    let mut g = game();
    assert!(
        g.handle_query(LAB0, &json!({"type": "artifact_owner", "x": 5, "y": 3}))
            .is_err()
    );
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    let before = g.snapshot();
    assert_eq!(
        query(
            g.as_ref(),
            a,
            json!({"type": "artifact_owner", "x": 5, "y": 3})
        ),
        Value::Null
    );
    for (x, y) in [(3, 2), (12, 0), (11, 6)] {
        assert!(
            g.handle_query(a, &json!({"type": "artifact_owner", "x": x, "y": y}))
                .is_err()
        );
    }
    assert_eq!(g.snapshot(), before);
}

#[test]
fn spawning_near_a_hill_claims_it_and_multiple_hills_are_scored_individually() {
    let mut g = game_with_artifacts(&[(5, 3), (3, 4)]);
    let a = spawn(g.as_mut(), LAB0, 3, 3);
    assert_eq!(
        query(g.as_ref(), LAB0, json!({"type": "artifacts"})),
        json!(1)
    );
    walk(g.as_mut(), a, &[(4, 2)]);
    assert_eq!(
        query(g.as_ref(), LAB0, json!({"type": "artifacts"})),
        json!(2)
    );
    assert_eq!(
        query(g.as_ref(), LAB0, json!({"type": "points"})),
        json!(240)
    );
    let b = spawn(g.as_mut(), LAB1, 8, 2);
    walk(g.as_mut(), b, &[(7, 2), (6, 2)]);
    walk(g.as_mut(), a, &[(4, 1)]);
    assert_eq!(
        query(g.as_ref(), LAB0, json!({"type": "artifacts"})),
        json!(1)
    );
    assert_eq!(
        query(g.as_ref(), LAB1, json!({"type": "artifacts"})),
        json!(1)
    );
    assert_eq!(
        query(g.as_ref(), LAB0, json!({"type": "points"})),
        json!(140)
    );
    assert_eq!(
        query(g.as_ref(), LAB1, json!({"type": "points"})),
        json!(140)
    );
}

#[test]
fn hill_on_a_board_edge_can_be_claimed_without_out_of_bounds_queries() {
    let mut g = game_with_artifacts(&[(0, 0)]);
    assert_eq!(owner(g.as_ref()), Value::Null); // The nearby lab itself cannot claim it.
    spawn(g.as_mut(), LAB0, 0, 1);
    assert_eq!(owner(g.as_ref()), json!(0));
}

fn stat(g: &dyn DynGame, bot: BotId, name: &str) -> u64 {
    query(g, bot, json!({"type": "stats"}))[name]
        .as_u64()
        .unwrap()
}

fn buffs(g: &dyn DynGame, bot: BotId) -> Value {
    query(g, bot, json!({"type": "buffs"}))
}

#[test]
fn all_four_buffs_stack_team_wide_and_transfer_without_changing_level_or_health() {
    for (kind, name, stat_name, base) in [
        (proto::Environment::Artifact, "attack", "attack", 1),
        (proto::Environment::ArtifactDefense, "defense", "defense", 1),
        (proto::Environment::ArtifactSight, "sight", "vision", 3),
        (
            proto::Environment::ArtifactMovement,
            "movement",
            "move_range",
            1,
        ),
    ] {
        let mut g = game_with_terrain(&[(3, 3, kind), (5, 3, kind)]);
        let a = spawn(g.as_mut(), LAB0, 3, 2);
        assert_eq!(buffs(g.as_ref(), a)[name], json!(1));
        walk(g.as_mut(), a, &[(4, 2)]);
        assert_eq!(buffs(g.as_ref(), a)[name], json!(2));
        assert_eq!(stat(g.as_ref(), a, stat_name), base + 2);
        // A newly spawned teammate gets the same bonus without touching the hills.
        let remote = spawn(g.as_mut(), LAB0, 0, 1);
        assert_eq!(stat(g.as_ref(), remote, stat_name), base + 2);
        assert_eq!(stat(g.as_ref(), a, "attack_range"), 1);
        assert_eq!(stat(g.as_ref(), a, "action_range"), 1);
        assert_eq!(
            query(g.as_ref(), a, json!({"type": "me"}))["level"],
            json!(1)
        );
        assert_eq!(
            query(g.as_ref(), a, json!({"type": "me"}))["health"],
            json!(10)
        );
        assert_eq!(
            query(g.as_ref(), LAB0, json!({"type": "me"}))["vision"],
            json!(2)
        );
        let b = spawn(g.as_mut(), LAB1, 8, 2);
        walk(g.as_mut(), b, &[(7, 2), (6, 2), (5, 2)]);
        assert_eq!(buffs(g.as_ref(), b)[name], json!(0)); // Contested is still A's.
        walk(g.as_mut(), a, &[(3, 2)]);
        assert_eq!(buffs(g.as_ref(), a)[name], json!(1));
        assert_eq!(buffs(g.as_ref(), b)[name], json!(1));
        walk(g.as_mut(), a, &[(2, 3), (1, 3)]);
        // Empty hills keep both ownership and their buffs until someone captures them.
        assert_eq!(buffs(g.as_ref(), a)[name], json!(1));
        walk(g.as_mut(), b, &[(4, 2)]);
        assert_eq!(buffs(g.as_ref(), a)[name], json!(0));
        assert_eq!(stat(g.as_ref(), remote, stat_name), base);
        assert_eq!(buffs(g.as_ref(), b)[name], json!(2));
        assert_eq!(stat(g.as_ref(), b, stat_name), base + 2);
    }
}

fn level_dino(g: &mut dyn DynGame, lab: BotId, x: usize, level: usize) -> BotId {
    let bot = spawn(g, lab, x, 2);
    for i in 1..level {
        let y = if i % 2 == 1 { 3 } else { 2 };
        let ally = spawn(g, lab, x, y);
        act(g, bot, json!({"type": "merge", "bot_id": ally.0}));
    }
    bot
}

#[test]
fn attack_artifacts_raise_live_attack_strength_without_extending_attack_range() {
    let mut g = game_with_terrain(&[
        (5, 1, proto::Environment::Artifact),
        (5, 3, proto::Environment::Artifact),
    ]);
    let a = level_dino(g.as_mut(), LAB0, 3, 3);
    walk(g.as_mut(), a, &[(4, 2)]);
    let b = spawn(g.as_mut(), LAB1, 8, 2);
    walk(g.as_mut(), b, &[(7, 2), (6, 2)]);
    assert_eq!(
        query(g.as_ref(), a, json!({"type": "can_attack", "bot_id": b.0})),
        json!(false)
    );
    walk(g.as_mut(), b, &[(5, 2)]);
    act(g.as_mut(), a, json!({"type": "attack", "bot_id": b.0}));
    // floor((level 3 + two A artifacts) * 10 / (10 + defense 1)) = 4.
    assert_eq!(
        query(g.as_ref(), b, json!({"type": "me"}))["health"],
        json!(6)
    );
}

#[test]
fn defense_artifacts_reduce_live_damage_and_loss_removes_the_bonus() {
    let mut g = game_with_terrain(&[
        (5, 1, proto::Environment::ArtifactDefense),
        (5, 3, proto::Environment::ArtifactDefense),
    ]);
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    walk(g.as_mut(), a, &[(4, 2)]);
    let b = level_dino(g.as_mut(), LAB1, 8, 5);
    walk(g.as_mut(), b, &[(7, 2), (6, 2), (5, 2)]);
    for _ in 0..5 {
        g.end_tick();
    }
    act(g.as_mut(), b, json!({"type": "attack", "bot_id": a.0}));
    // floor(5 * 10 / (10 + level 1 + two D artifacts)) = 3, rather than 4.
    assert_eq!(
        query(g.as_ref(), a, json!({"type": "me"}))["health"],
        json!(7)
    );
    walk(g.as_mut(), a, &[(3, 2)]);
    assert_eq!(stat(g.as_ref(), a, "defense"), 1);
    assert_eq!(stat(g.as_ref(), b, "defense"), 7);
}

#[test]
fn sight_buffs_change_real_visibility_and_are_lost_immediately() {
    let mut g = game_with_terrain(&[
        (5, 1, proto::Environment::ArtifactSight),
        (5, 3, proto::Environment::ArtifactSight),
    ]);
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    walk(g.as_mut(), a, &[(4, 2)]);
    assert_eq!(
        query(g.as_ref(), a, json!({"type": "me"}))["vision"],
        json!(5)
    );
    query(
        g.as_ref(),
        a,
        json!({"type": "environment", "x": 8, "y": 2}),
    );
    assert!(
        g.handle_query(LAB0, &json!({"type": "environment", "x": 5, "y": 0}))
            .is_err()
    );
    let b = spawn(g.as_mut(), LAB1, 8, 2);
    walk(g.as_mut(), b, &[(7, 2), (6, 2), (5, 2)]);
    walk(g.as_mut(), a, &[(3, 2)]);
    assert_eq!(
        query(g.as_ref(), a, json!({"type": "me"}))["vision"],
        json!(3)
    );
    assert!(
        g.handle_query(a, &json!({"type": "environment", "x": 8, "y": 2}))
            .is_err()
    );
    assert!(
        g.handle_query(a, &json!({"type": "item", "x": 8, "y": 2}))
            .is_err()
    );
    assert_eq!(
        query(g.as_ref(), b, json!({"type": "me"}))["vision"],
        json!(5)
    );
}

#[test]
fn movement_uses_the_pre_move_bonus_but_does_not_grant_extra_moves_after_capture() {
    let mut g = game_with_terrain(&[
        (5, 1, proto::Environment::ArtifactMovement),
        (5, 3, proto::Environment::ArtifactMovement),
    ]);
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    walk(g.as_mut(), a, &[(4, 2)]);
    let b = spawn(g.as_mut(), LAB1, 8, 2);
    walk(g.as_mut(), b, &[(7, 2), (6, 2), (5, 2)]);
    assert_eq!(stat(g.as_ref(), a, "move_range"), 3);
    assert_eq!(
        query(g.as_ref(), a, json!({"type": "can_move", "x": 1, "y": 4})),
        json!(true)
    );
    g.apply_action(a, &json!({"type": "move", "x": 1, "y": 4}))
        .unwrap();
    assert_eq!(stat(g.as_ref(), a, "move_range"), 1);
    assert_eq!(stat(g.as_ref(), b, "move_range"), 3);
    assert_eq!(
        query(g.as_ref(), a, json!({"type": "can_move", "x": 1, "y": 5})),
        json!(false)
    );
    g.end_step(a);
    assert_eq!(
        query(g.as_ref(), a, json!({"type": "can_move", "x": 1, "y": 6})),
        json!(false)
    );
    assert_eq!(
        query(g.as_ref(), a, json!({"type": "can_move", "x": 1, "y": 5})),
        json!(true)
    );
}

#[test]
fn buffed_moves_still_require_a_clear_path() {
    let mut terrain = (0..7)
        .map(|y| (5, y, proto::Environment::Wall))
        .collect::<Vec<_>>();
    terrain.extend([
        (5, 1, proto::Environment::ArtifactMovement),
        (5, 3, proto::Environment::ArtifactMovement),
    ]);
    let mut g = game_with_terrain(&terrain);
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    walk(g.as_mut(), a, &[(4, 2)]);
    assert_eq!(stat(g.as_ref(), a, "move_range"), 3);
    assert_eq!(
        query(g.as_ref(), a, json!({"type": "can_move", "x": 6, "y": 2})),
        json!(false)
    );
    let before = g.snapshot();
    assert!(
        g.apply_action(a, &json!({"type": "move", "x": 6, "y": 2}))
            .is_err()
    );
    assert_eq!(g.snapshot(), before);
    assert_eq!(
        query(g.as_ref(), a, json!({"type": "can_move", "x": 4, "y": 3})),
        json!(true)
    );
}

#[test]
fn attack_buffs_do_not_change_level_based_lab_damage() {
    let mut g = game_with_terrain(&[
        (5, 1, proto::Environment::Artifact),
        (5, 3, proto::Environment::Artifact),
    ]);
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    walk(
        g.as_mut(),
        a,
        &[(4, 2), (4, 3), (5, 4), (6, 4), (7, 3), (8, 3)],
    );
    assert_eq!(stat(g.as_ref(), a, "attack"), 3);
    act(g.as_mut(), a, json!({"type": "attack", "bot_id": LAB1.0}));
    assert_eq!(
        query(g.as_ref(), LAB1, json!({"type": "me"}))["health"],
        json!(99)
    );
}

#[test]
fn artifact_kind_queries_are_visible_only_and_labs_cannot_query_dino_stats() {
    let mut g = game_with_terrain(&[(5, 3, proto::Environment::ArtifactDefense)]);
    assert!(
        g.handle_query(LAB0, &json!({"type": "artifact_kind", "x": 5, "y": 3}))
            .is_err()
    );
    assert!(g.handle_query(LAB0, &json!({"type": "stats"})).is_err());
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    assert_eq!(
        query(
            g.as_ref(),
            a,
            json!({"type": "artifact_kind", "x": 5, "y": 3})
        ),
        json!("defense")
    );
    for (x, y) in [(3, 2), (12, 0), (11, 6)] {
        assert!(
            g.handle_query(a, &json!({"type": "artifact_kind", "x": x, "y": y}))
                .is_err()
        );
    }
}

#[test]
fn mixed_artifacts_apply_only_their_own_stats_and_are_reported_in_snapshots() {
    let mut g = game_with_terrain(&[
        (3, 1, proto::Environment::Artifact),
        (5, 1, proto::Environment::ArtifactDefense),
        (3, 3, proto::Environment::ArtifactSight),
        (5, 3, proto::Environment::ArtifactMovement),
    ]);
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    walk(g.as_mut(), a, &[(4, 2)]);
    let expected = json!({"attack": 1, "defense": 1, "sight": 1, "movement": 1});
    assert_eq!(buffs(g.as_ref(), a), expected);
    assert_eq!(g.snapshot()["teams"][0]["buffs"], expected);
    assert_eq!(
        query(g.as_ref(), a, json!({"type": "stats"})),
        json!({
            "attack": 2, "defense": 2, "vision": 4, "move_range": 2,
            "action_range": 1, "attack_range": 1,
        })
    );
}

#[test]
fn gaining_movement_during_a_move_cannot_reset_the_once_per_turn_allowance() {
    let mut g = game_with_terrain(&[(5, 3, proto::Environment::ArtifactMovement)]);
    let a = spawn(g.as_mut(), LAB0, 3, 2);
    g.apply_action(a, &json!({"type": "move", "x": 4, "y": 2}))
        .unwrap();
    assert_eq!(stat(g.as_ref(), a, "move_range"), 2);
    assert_eq!(
        query(g.as_ref(), a, json!({"type": "can_move", "x": 6, "y": 2})),
        json!(false)
    );
    g.end_step(a);
    assert_eq!(
        query(g.as_ref(), a, json!({"type": "can_move", "x": 6, "y": 2})),
        json!(true)
    );
}

#[test]
fn split_and_merge_replies_already_include_sight_gained_or_lost_by_the_action() {
    let mut g = game_with_terrain(&[(5, 3, proto::Environment::ArtifactSight)]);
    let a = level_dino(g.as_mut(), LAB0, 3, 2);
    let child = act(
        g.as_mut(),
        a,
        json!({"type": "split", "x": 4, "y": 3, "level": 1}),
    );
    assert_eq!(child["vision"], json!(4));
    let b = spawn(g.as_mut(), LAB1, 8, 2);
    walk(g.as_mut(), b, &[(7, 2), (6, 2), (5, 2)]);
    // The child merges away onto its parent outside the ring; the enemy captures it.
    let reply = act(
        g.as_mut(),
        BotId(child["id"].as_u64().unwrap()),
        json!({"type": "merge", "bot_id": a.0}),
    );
    assert_eq!(reply["vision"], json!(3));
    assert_eq!(buffs(g.as_ref(), b)["sight"], json!(1));
}
