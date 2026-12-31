//! Full matches through the engine, with minimal bots defined here.

use serde_json::{Value, json};
use ucbc_2027::Ucbc2027;
use ucbc_2027::rules::ATTACK_COST;
use ucbc_engine::{
    ActionError, Bot, BotFailure, BotResourceLimit, GameRegistry, GameStatus, MatchConfig,
    MatchRunner, MatchSpec, Reason, Replay, SpawnCtx, StepCtx, StepResult, TeamId, TeamSpec,
};

const LIMITS: BotResourceLimit = BotResourceLimit::new(500, 1 << 30);
const TICKS: u32 = 5;

fn me(ctx: &mut StepCtx<'_>) -> Value {
    ctx.query(&json!({"type": "me"})).unwrap()
}

/// The tile left of a lab's top-left corner: on the ring around it.
fn beside(lab: &Value) -> (u64, u64) {
    let origin = &lab["origin"];
    (
        origin["x"].as_u64().unwrap() - 1,
        origin["y"].as_u64().unwrap(),
    )
}

/// Checks that its lab stands on lab tiles of its own team, then does nothing.
#[derive(Default)]
struct Noop;

impl Bot for Noop {
    fn step(&mut self, ctx: &mut StepCtx<'_>) -> StepResult {
        let lab = me(ctx);
        assert_eq!(lab["type"], "lab");
        assert_eq!(
            ctx.query(&json!({"type": "spawn_cost"})).unwrap(),
            json!(10)
        );
        let at = json!({"type": "environment", "x": lab["origin"]["x"], "y": lab["origin"]["y"]});
        assert_eq!(
            ctx.query(&at).unwrap(),
            json!({"type": "lab", "team": ctx.team.id.0})
        );
        assert!(
            ctx.query(&json!({"type": "item", "x": 99, "y": 0}))
                .is_err()
        );
        assert_eq!(ctx.act(&json!({"type": "noop"})).unwrap(), json!(null));
        StepResult::ok()
    }
}

/// On its first step a lab spawns a dino beside it, and tries the same tile again on
/// tick 2; a dino tries to spawn and is refused. With `FAIL`, dinos fail on their
/// first step, which frees the tile.
#[derive(Default)]
struct Spawner<const FAIL: bool>;

impl<const FAIL: bool> Bot for Spawner<FAIL> {
    fn step(&mut self, ctx: &mut StepCtx<'_>) -> StepResult {
        let unit = me(ctx);
        let spawn = |(x, y): (u64, u64)| json!({"type": "spawn", "x": x, "y": y});
        if unit["type"] == "dino" {
            if FAIL {
                return StepResult::failed(BotFailure::exception("RuntimeError", "dino down"));
            }
            assert!(ctx.act(&spawn((0, 0))).is_err());
        } else if ctx.tick == 0 {
            let (x, y) = beside(&unit);
            // Far away, then on the lab itself.
            assert!(ctx.act(&spawn((x + 6, y))).is_err());
            assert!(ctx.act(&spawn((x + 1, y))).is_err());
            let spawned = ctx.act(&spawn((x, y))).unwrap();
            assert_eq!(spawned["at"], json!({"x": x, "y": y}));
            assert!(ctx.act(&spawn((x, y))).is_err());
        } else if ctx.tick == 2 {
            assert_eq!(ctx.act(&spawn(beside(&unit))).is_ok(), FAIL);
        }
        StepResult::ok()
    }
}

#[derive(Default)]
struct Failing;

#[derive(Default)]
struct Healer;

impl Bot for Healer {
    fn step(&mut self, ctx: &mut StepCtx<'_>) -> StepResult {
        let unit = me(ctx);
        if unit["type"] == "lab" {
            if ctx.tick == 0 {
                let (x, y) = beside(&unit);
                ctx.act(&json!({"type": "spawn", "x": x, "y": y})).unwrap();
            }
        } else {
            assert_eq!(
                ctx.query(&json!({"type": "health"})).unwrap(),
                unit["health"]
            );
            assert_eq!(
                ctx.query(&json!({"type": "max_health"})).unwrap(),
                json!(50)
            );
            if ctx.tick == 1 || ctx.tick == 2 {
                let amount = if ctx.tick == 1 { None } else { Some(1000) };
                assert_eq!(
                    ctx.query(&json!({"type": "can_heal", "amount": amount}))
                        .unwrap(),
                    json!(true)
                );
                let healed = ctx.act(&json!({"type": "heal", "amount": amount})).unwrap();
                assert_eq!(healed, if ctx.tick == 1 { json!(1) } else { json!(39) });
                let x = unit["pos"]["x"].as_u64().unwrap();
                let y = unit["pos"]["y"].as_u64().unwrap();
                assert_eq!(
                    ctx.query(&json!({"type": "can_move", "x": x, "y": y - 1}))
                        .unwrap(),
                    json!(false)
                );
                assert!(
                    ctx.act(&json!({"type": "move", "x": x, "y": y - 1}))
                        .is_err()
                );
            }
        }
        StepResult::ok()
    }
}

#[derive(Default)]
struct LabCrashesAfterSpawn;

impl Bot for LabCrashesAfterSpawn {
    fn step(&mut self, ctx: &mut StepCtx<'_>) -> StepResult {
        let unit = me(ctx);
        if unit["type"] == "lab" {
            if ctx.tick == 0 {
                let (x, y) = beside(&unit);
                ctx.act(&json!({"type": "spawn", "x": x, "y": y})).unwrap();
            } else if ctx.tick == 2 {
                return StepResult::failed(BotFailure::Crash("runtime stopped".into()));
            }
        }
        StepResult::ok()
    }
}

/// Spawn two adjacent dinos, merge them, then split with an uneven health allocation.
#[derive(Default)]
struct Splitter;

/// Team 0 walks a dino to the enemy lab; team 1 keeps a later-scheduled idle dino.
#[derive(Default)]
struct LabFighter<const ATTACK: bool>;

impl<const ATTACK: bool> Bot for LabFighter<ATTACK> {
    fn step(&mut self, ctx: &mut StepCtx<'_>) -> StepResult {
        let unit = me(ctx);
        if unit["type"] == "lab" {
            if ctx.tick == 0 {
                let x = unit["origin"]["x"].as_u64().unwrap() + 2;
                let y = unit["origin"]["y"].as_u64().unwrap();
                ctx.act(&json!({"type": "spawn", "x": x, "y": y})).unwrap();
            }
        } else if ATTACK {
            let x = unit["pos"]["x"].as_u64().unwrap();
            if x < 12 {
                ctx.act(&json!({"type": "move", "x": x + 1, "y": 6}))
                    .unwrap();
            }
            if me(ctx)["pos"]["x"] == json!(12) {
                let id = ctx
                    .query(&json!({"type": "lab_id", "x": 14, "y": 8}))
                    .unwrap();
                if ctx
                    .query(&json!({"type": "can_attack", "bot_id": id}))
                    .unwrap()
                    == json!(true)
                {
                    ctx.act(&json!({"type": "attack", "bot_id": id})).unwrap();
                    if matches!(ctx.status(), GameStatus::Complete(_)) {
                        assert!(matches!(
                            ctx.act(&json!({"type": "noop"})),
                            Err(ActionError::SetOver)
                        ));
                    }
                }
            }
        } else {
            ctx.act(&json!({"type": "noop"})).unwrap();
        }
        StepResult::ok()
    }
}

impl Bot for Splitter {
    fn step(&mut self, ctx: &mut StepCtx<'_>) -> StepResult {
        let unit = me(ctx);
        if unit["type"] == "lab" {
            if ctx.tick <= 1 {
                let (x, y) = beside(&unit);
                ctx.act(&json!({"type": "spawn", "x": x, "y": y + u64::from(ctx.tick)}))
                    .unwrap();
            }
        } else if ctx.tick == 1 {
            let x = unit["pos"]["x"].as_u64().unwrap();
            let y = unit["pos"]["y"].as_u64().unwrap();
            let other = ctx
                .query(&json!({"type": "item", "x": x, "y": y + 1}))
                .unwrap();
            ctx.act(&json!({"type": "merge", "bot_id": other["id"]}))
                .unwrap();
        } else if ctx.tick == 2 {
            let x = unit["pos"]["x"].as_u64().unwrap();
            let y = unit["pos"]["y"].as_u64().unwrap();
            ctx.act(&json!({"type": "split", "x": x, "y": y - 1, "level": 1, "health": 7}))
                .unwrap();
        }
        StepResult::ok()
    }
}

impl Bot for Failing {
    fn step(&mut self, _ctx: &mut StepCtx<'_>) -> StepResult {
        StepResult::failed(BotFailure::exception("RuntimeError", "I give up"))
    }
}

fn team<B: Bot + Default + 'static>(name: &str) -> TeamSpec {
    TeamSpec::rust(name, |_: &SpawnCtx| B::default())
}

fn run(teams: Vec<TeamSpec>, sets: u32) -> Result<Replay, ucbc_engine::EngineError> {
    let mut reg = GameRegistry::new();
    reg.register::<Ucbc2027>();
    let config = MatchConfig::new("ucbc2027", sets, 0, teams.len() as u32, LIMITS).max_ticks(TICKS);
    let spec = MatchSpec::new("t", config, teams);
    Ok(MatchRunner::new(&reg, spec)?.run()?.replay)
}

fn steppers(replay: &Replay, set: usize) -> Vec<u32> {
    replay.sets[set]
        .ticks
        .iter()
        .flat_map(|t| t.steps.iter().map(|s| s.team.0))
        .collect()
}

fn dinos(state: &Value) -> Vec<&Value> {
    state["units"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|u| u["type"] == "dino")
        .collect()
}

#[test]
fn sets_run_to_the_tick_limit_and_end_on_a_coin_toss_when_even() {
    let replay = run(vec![team::<Noop>("a"), team::<Noop>("b")], 2).unwrap();
    for set in &replay.sets {
        assert_eq!(set.result.reason, Reason::Win);
        assert_eq!(set.result.detail, "coin toss");
        assert_eq!(set.result.ticks, TICKS);
        let ticks: Vec<u64> = set
            .ticks
            .iter()
            .map(|t| t.state_after["tick"].as_u64().unwrap())
            .collect();
        assert_eq!(ticks, vec![1, 2, 3, 4, 5]);
    }
    assert_eq!(steppers(&replay, 0)[..2], [0, 1]);
    assert_eq!(steppers(&replay, 1)[..2], [1, 0]);
}

#[test]
fn the_initial_state_has_both_labs_and_the_fossils() {
    let replay = run(vec![team::<Noop>("a"), team::<Noop>("b")], 1).unwrap();
    let state = &replay.sets[0].initial_state;
    let labs: Vec<(&Value, &Value)> = state["units"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| (&u["team"], &u["type"]))
        .collect();
    assert_eq!(
        labs,
        [(&json!(0), &json!("lab")), (&json!(1), &json!("lab"))]
    );
    assert_eq!(state["fossils"].as_array().unwrap().len(), 6);
    assert_eq!(state["teams"][0], state["teams"][1]);
}

#[test]
fn a_failed_lab_forfeits_each_set_with_a_user_visible_error() {
    let replay = run(vec![team::<Failing>("a"), team::<Noop>("b")], 2).unwrap();
    for set in &replay.sets {
        assert_eq!(set.result.winner_team, Some(TeamId(1)));
        assert_eq!(set.result.reason, Reason::Forfeit);
        assert_eq!(
            set.result.detail,
            "team 0 lab failed: RuntimeError: I give up"
        );
        assert_eq!(set.result.ticks, 1);
        assert_eq!(set.ticks.len(), 1);
        let tick = &set.ticks[0];
        let failed = tick.steps.last().unwrap();
        assert_eq!(failed.team, TeamId(0));
        let failure = failed.failure.as_ref().unwrap();
        assert_eq!(failure.kind, "RuntimeError");
        assert_eq!(failure.message, "I give up");
        assert_eq!(tick.state_after["tick"], json!(0));
        assert_eq!(tick.state_after["teams"], set.initial_state["teams"]);
    }
    assert_eq!(steppers(&replay, 0), [0]);
    assert_eq!(steppers(&replay, 1), [1, 0]);
}

#[test]
fn a_lab_that_cannot_start_forfeits_with_its_load_error_and_traceback() {
    let failure =
        BotFailure::exception("SyntaxError", "invalid syntax").with_traceback("main.py, line 1");
    let replay = run(
        vec![TeamSpec::unavailable("broken", failure), team::<Noop>("b")],
        1,
    )
    .unwrap();
    let set = &replay.sets[0];
    assert_eq!(set.result.winner_team, Some(TeamId(1)));
    assert_eq!(set.result.reason, Reason::Forfeit);
    assert_eq!(
        set.result.detail,
        "team 0 lab failed: SyntaxError: invalid syntax"
    );
    let failure = set.ticks[0].steps[0].failure.as_ref().unwrap();
    assert_eq!(failure.traceback, "main.py, line 1");
}

#[test]
fn lab_failure_stops_later_bots_and_income_even_with_living_dinos() {
    let replay = run(
        vec![team::<LabCrashesAfterSpawn>("a"), team::<Noop>("b")],
        1,
    )
    .unwrap();
    let set = &replay.sets[0];
    assert_eq!(set.result.winner_team, Some(TeamId(1)));
    assert_eq!(set.result.reason, Reason::Forfeit);
    assert_eq!(
        set.result.detail,
        "team 0 lab failed: crash: runtime stopped"
    );
    assert_eq!(set.result.ticks, 3);
    let last = set.ticks.last().unwrap();
    assert_eq!(last.steps.len(), 1);
    assert_eq!(last.steps[0].team, TeamId(0));
    assert_eq!(last.steps[0].failure.as_ref().unwrap().kind, "Crash");
    let previous = &set.ticks[1].state_after;
    assert_eq!(last.state_after["tick"], previous["tick"]);
    assert_eq!(last.state_after["teams"], previous["teams"]);
    assert_eq!(dinos(&last.state_after).len(), 1);
}

#[test]
fn a_lab_spawns_a_dino_that_steps_from_the_next_tick() {
    let replay = run(
        vec![team::<Spawner<false>>("a"), team::<Spawner<false>>("b")],
        1,
    )
    .unwrap();
    let set = &replay.sets[0];
    assert_eq!(set.ticks[0].steps.len(), 2);
    let order: Vec<u64> = set.ticks[1].steps.iter().map(|s| s.bot.0).collect();
    assert_eq!(order, vec![0, 1, 2, 3]);
    let state = &set.ticks[0].state_after;
    let spawned = dinos(state);
    assert_eq!(spawned.len(), 2);
    assert_eq!(spawned[0]["team"], 0);
    assert_eq!(spawned[0]["level"], 1);
    assert_eq!(spawned[0]["held"], Value::Null);
    let (x, y) = beside(&state["units"][0]);
    assert_eq!(spawned[0]["pos"], json!({"x": x, "y": y}));
    assert!(
        set.ticks
            .iter()
            .flat_map(|t| &t.steps)
            .all(|s| s.failure.is_none())
    );
}

#[test]
fn a_failed_dino_leaves_the_board() {
    let replay = run(
        vec![team::<Spawner<true>>("a"), team::<Spawner<false>>("b")],
        1,
    )
    .unwrap();
    let set = &replay.sets[0];
    assert_eq!(dinos(&set.ticks[0].state_after).len(), 2);
    let after = dinos(&set.ticks[1].state_after);
    assert_eq!(after.len(), 1);
    assert_eq!(after[0]["team"], 1);
    // Team 0's lab spawned on the freed tile at tick 2; the bots assert the rest.
    assert_eq!(dinos(&set.ticks[2].state_after).len(), 2);
    assert!(set.ticks[2].steps.iter().all(|s| s.failure.is_none()));
}

#[test]
fn healing_records_replay_actions_health_and_cost_and_resets_next_turn() {
    let replay = run(vec![team::<Healer>("a"), team::<Noop>("b")], 1).unwrap();
    let set = &replay.sets[0];
    assert_eq!(dinos(&set.ticks[1].state_after)[0]["health"], json!(11));
    assert_eq!(dinos(&set.ticks[2].state_after)[0]["health"], json!(50));
    assert_eq!(set.ticks[1].state_after["teams"][0]["bones"], json!(41));
    assert_eq!(set.ticks[2].state_after["teams"][0]["bones"], json!(3));
    let heals = set
        .ticks
        .iter()
        .flat_map(|tick| &tick.steps)
        .flat_map(|step| &step.actions)
        .filter(|action| action["type"] == "heal")
        .count();
    assert_eq!(heals, 2);
    assert!(
        set.ticks
            .iter()
            .flat_map(|tick| &tick.steps)
            .all(|step| step.failure.is_none())
    );
}

#[test]
fn a_split_dino_waits_until_the_next_tick_and_keeps_its_allocated_health() {
    let replay = run(vec![team::<Splitter>("a"), team::<Noop>("b")], 1).unwrap();
    let set = &replay.sets[0];
    let merged = dinos(&set.ticks[1].state_after);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0]["health"], json!(20));
    let split = dinos(&set.ticks[2].state_after);
    assert_eq!(split.len(), 2);
    assert_eq!(split[0]["health"], json!(13));
    assert_eq!(split[1]["health"], json!(7));
    let new_id = split[1]["id"].as_u64().unwrap();
    assert!(set.ticks[2].steps.iter().all(|step| step.bot.0 != new_id));
    assert_eq!(set.ticks[3].steps.last().unwrap().bot.0, new_id);
    assert!(
        set.ticks
            .iter()
            .flat_map(|tick| &tick.steps)
            .all(|step| step.failure.is_none())
    );
}

#[test]
fn needs_exactly_two_teams() {
    let teams = vec![team::<Noop>("a"), team::<Noop>("b"), team::<Noop>("c")];
    let err = run(teams, 1).err().unwrap();
    assert!(err.to_string().contains("exactly 2 teams"));
}

#[test]
fn lab_destruction_stops_the_match_before_later_bots_or_income_run() {
    let mut registry = GameRegistry::new();
    registry.register::<Ucbc2027>();
    let config = MatchConfig::new("ucbc2027", 1, 0, 2, LIMITS).max_ticks(1000);
    let spec = MatchSpec::new(
        "lab-battle",
        config,
        vec![
            team::<LabFighter<true>>("a"),
            team::<LabFighter<false>>("b"),
        ],
    );
    let replay = MatchRunner::new(&registry, spec)
        .unwrap()
        .run()
        .unwrap()
        .replay;
    let set = &replay.sets[0];
    assert_eq!(set.result.reason, Reason::Win);
    assert_eq!(set.result.winner_team, Some(TeamId(0)));
    assert_eq!(set.result.detail, "lab destroyed");
    assert!(set.result.ticks < 1000);
    let last = set.ticks.last().unwrap();
    let previous = &set.ticks[set.ticks.len() - 2];
    let defender = dinos(&set.ticks[0].state_after)
        .into_iter()
        .find(|unit| unit["team"] == json!(1))
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    assert!(previous.steps.iter().any(|step| step.bot.0 == defender));
    assert!(last.steps.iter().all(|step| step.bot.0 != defender));
    assert_eq!(last.steps.last().unwrap().team, TeamId(0));
    let destroyed = last.state_after["units"]
        .as_array()
        .unwrap()
        .iter()
        .find(|unit| unit["type"] == "lab" && unit["team"] == json!(1))
        .unwrap();
    assert_eq!(destroyed["health"], json!(0));
    assert_eq!(last.state_after["tick"], previous.state_after["tick"]);
    assert_eq!(
        last.state_after["teams"][0]["bones"].as_u64().unwrap(),
        previous.state_after["teams"][0]["bones"].as_u64().unwrap() - u64::from(ATTACK_COST)
    );
    assert!(
        set.ticks
            .iter()
            .flat_map(|tick| &tick.steps)
            .all(|step| step.failure.is_none())
    );
}
