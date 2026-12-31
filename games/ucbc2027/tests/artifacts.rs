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
    for &(x, y) in artifacts {
        map.tiles[y * 12 + x].environment = proto::Environment::Artifact as i32;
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
