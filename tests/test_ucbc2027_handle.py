from typing import Any

import pytest
from ucbc.games.ucbc2027 import Coord, Direction, Ucbc2027Handle, UnitViewDino
from ucbc.handle import ActionError, Identity, QueryError


def dino_at(x: int, y: int, blocked: set[tuple[int, int]]) -> tuple[Ucbc2027Handle, list[Coord]]:
    """A handle on a dino at (x, y) whose moves onto `blocked` are refused, and the
    moves it made."""
    pos = {"x": x, "y": y}
    moves: list[Coord] = []

    def bridge(name: str, payload: dict[str, Any]) -> dict[str, Any]:
        if payload["type"] == "me":
            return {
                "ok": {
                    "type": "dino",
                    "id": 2,
                    "pos": pos,
                    "level": 1,
                    "health": 10,
                    "held": None,
                    "vision": 3,
                }
            }
        assert payload["type"] == "move"
        to = (payload["x"], payload["y"])
        if to in blocked:
            return {"err": {"kind": "action", "message": f"{to} is not free"}}
        moves.append(Coord(*to))
        return {"ok": {"x": to[0], "y": to[1]}}

    return Ucbc2027Handle(Identity(2, 0, "a", 0, "ucbc2027"), bridge), moves


def test_move_dir_steps_one_tile() -> None:
    handle, moves = dino_at(3, 3, set())
    assert handle.move_dir(Direction.NW) == Coord(2, 2)
    assert moves == [Coord(2, 2)]


def test_can_move_is_a_read_only_query_with_the_existing_move_signature() -> None:
    calls: list[tuple[str, dict[str, Any]]] = []
    moved = False

    def bridge(name: str, payload: dict[str, Any]) -> dict[str, Any]:
        nonlocal moved
        calls.append((name, payload))
        if payload["type"] == "can_move":
            assert name == "query"
            return {"ok": not moved}
        assert name == "act" and payload["type"] == "move"
        moved = True
        return {"ok": {"x": payload["x"], "y": payload["y"]}}

    handle = Ucbc2027Handle(Identity(2, 0, "a", 0, "ucbc2027"), bridge)
    assert handle.can_move(4, 6)
    assert handle.can_move(4, 6)
    assert handle.move(4, 6) == Coord(4, 6)
    assert not handle.can_move(5, 6)
    assert calls == [
        ("query", {"type": "can_move", "x": 4, "y": 6}),
        ("query", {"type": "can_move", "x": 4, "y": 6}),
        ("act", {"type": "move", "x": 4, "y": 6}),
        ("query", {"type": "can_move", "x": 5, "y": 6}),
    ]


def test_step_toward_goes_diagonal_then_falls_back() -> None:
    handle, moves = dino_at(3, 3, set())
    handle.step_toward(9, 0)
    assert moves == [Coord(4, 2)]
    handle, moves = dino_at(3, 3, {(4, 2)})
    handle.step_toward(9, 0)
    assert moves == [Coord(4, 3)]
    handle, moves = dino_at(3, 3, {(4, 3)})
    handle.step_toward(9, 3)
    assert moves == [Coord(4, 4)]


def test_artifact_queries_and_environment_use_the_generated_api() -> None:
    from ucbc.games.ucbc2027 import EnvironmentArtifact

    calls: list[dict[str, Any]] = []

    def bridge(name: str, payload: dict[str, Any]) -> dict[str, Any]:
        assert name == "query"
        calls.append(payload)
        replies = {
            "artifacts": 2,
            "points": 240,
            "artifact_owner": None if payload.get("x") == 3 else 1,
            "environment": {"type": "artifact"},
        }
        return {"ok": replies[payload["type"]]}

    handle = Ucbc2027Handle(Identity(2, 0, "a", 0, "ucbc2027"), bridge)
    assert handle.artifacts() == 2
    assert handle.points() == 240
    assert handle.artifact_owner(3, 4) is None
    assert handle.artifact_owner(5, 4) == 1
    assert isinstance(handle.environment(5, 4), EnvironmentArtifact)
    assert calls == [
        {"type": "artifacts"},
        {"type": "points"},
        {"type": "artifact_owner", "x": 3, "y": 4},
        {"type": "artifact_owner", "x": 5, "y": 4},
        {"type": "environment", "x": 5, "y": 4},
    ]


def test_artifact_buffs_effective_stats_and_kinds_use_typed_queries() -> None:
    from ucbc.games.ucbc2027 import ArtifactKind, Buffs, Stats

    calls: list[dict[str, Any]] = []

    def bridge(name: str, payload: dict[str, Any]) -> dict[str, Any]:
        assert name == "query"
        calls.append(payload)
        replies = {
            "buffs": {"attack": 2, "defense": 1, "sight": 3, "movement": 2},
            "stats": {
                "attack": 5,
                "defense": 4,
                "vision": 7,
                "move_range": 3,
                "action_range": 1,
                "attack_range": 1,
            },
            "artifact_kind": ["attack", "defense", "sight", "movement"][payload.get("x", 0)],
        }
        return {"ok": replies[payload["type"]]}

    handle = Ucbc2027Handle(Identity(2, 0, "a", 0, "ucbc2027"), bridge)
    bonuses = handle.buffs()
    assert isinstance(bonuses, Buffs)
    assert (bonuses.attack, bonuses.defense, bonuses.sight, bonuses.movement) == (2, 1, 3, 2)
    stats = handle.stats()
    assert isinstance(stats, Stats)
    assert (stats.attack, stats.defense, stats.vision, stats.move_range) == (5, 4, 7, 3)
    assert stats.attack_range == stats.action_range == 1
    assert [handle.artifact_kind(x, 4) for x in range(4)] == list(ArtifactKind)
    assert calls == [
        {"type": "buffs"},
        {"type": "stats"},
        *({"type": "artifact_kind", "x": x, "y": 4} for x in range(4)),
    ]


def test_healing_defaults_amounts_and_friendly_only_health_query_shapes() -> None:
    calls: list[tuple[str, dict[str, Any]]] = []
    hp, bones = 12, 4

    def bridge(name: str, payload: dict[str, Any]) -> dict[str, Any]:
        nonlocal hp, bones
        calls.append((name, payload))
        kind = payload["type"]
        if kind == "health_of":
            assert name == "query"
            if payload["bot_id"] == 99:
                return {
                    "err": {"kind": "query", "message": "no visible friendly dino with that id"}
                }
            return {"ok": 8}
        if kind == "heal":
            assert name == "act"
            amount = min(payload["amount"] or 1, 50 - hp, bones)
            hp += amount
            bones -= amount
            return {"ok": amount}
        assert name == "query"
        return {
            "ok": {
                "health": hp,
                "max_health": 50,
                "heal_cost": 1,
                "heal_per_cost": 1,
                "can_heal": True,
            }[kind]
        }

    handle = Ucbc2027Handle(Identity(2, 0, "a", 0, "ucbc2027"), bridge)
    assert handle.health() == 12
    assert handle.max_health() == 50
    assert handle.heal_cost() == handle.heal_per_cost() == 1
    assert handle.health_of(4) == 8
    with pytest.raises(QueryError, match="visible friendly"):
        handle.health_of(99)
    assert handle.can_heal()
    assert handle.heal() == 1
    assert handle.can_heal(7)
    assert handle.heal(7) == 3
    assert handle.health() == 16
    assert calls == [
        ("query", {"type": "health"}),
        ("query", {"type": "max_health"}),
        ("query", {"type": "heal_cost"}),
        ("query", {"type": "heal_per_cost"}),
        ("query", {"type": "health_of", "bot_id": 4}),
        ("query", {"type": "health_of", "bot_id": 99}),
        ("query", {"type": "can_heal", "amount": None}),
        ("act", {"type": "heal", "amount": None}),
        ("query", {"type": "can_heal", "amount": 7}),
        ("act", {"type": "heal", "amount": 7}),
        ("query", {"type": "health"}),
    ]


def test_step_toward_raises_the_first_refusal_and_stays_on_the_board() -> None:
    handle, moves = dino_at(0, 3, {(0, 2), (1, 2)})
    with pytest.raises(ActionError, match=r"\(0, 2\)"):
        handle.step_toward(0, 0)
    assert moves == []


def test_step_toward_its_own_tile_does_not_move() -> None:
    handle, moves = dino_at(3, 3, set())
    assert handle.step_toward(3, 3) == Coord(3, 3)
    assert moves == []


def lab() -> Ucbc2027Handle:
    """A handle on a lab whose tiles are (1, 7) to (2, 8)."""

    def bridge(name: str, payload: dict[str, Any]) -> dict[str, Any]:
        origin = {"x": 1, "y": 7}
        return {"ok": {"type": "lab", "id": 0, "origin": origin, "health": 100, "vision": 2}}

    return Ucbc2027Handle(Identity(0, 0, "a", 0, "ucbc2027"), bridge)


def test_a_lab_has_no_position() -> None:
    with pytest.raises(TypeError):
        lab().pos()


def test_a_dino_sees_its_vision_square() -> None:
    handle, _ = dino_at(3, 3, set())
    assert handle.can_see(6, 0)
    assert handle.can_see(0, 6)
    assert not handle.can_see(7, 3)
    assert not handle.can_see(3, 7)


def test_a_lab_sees_from_its_nearest_tile() -> None:
    handle = lab()
    assert handle.can_see(4, 10)
    assert handle.can_see(0, 5)
    assert not handle.can_see(5, 7)
    assert not handle.can_see(1, 4)


def test_split_and_can_split_send_the_chosen_level_and_health() -> None:
    calls: list[dict[str, Any]] = []

    def bridge(name: str, payload: dict[str, Any]) -> dict[str, Any]:
        calls.append(payload)
        if payload["type"] == "can_split":
            return {"ok": True}
        assert payload["type"] == "split"
        return {
            "ok": {
                "type": "dino",
                "id": 3,
                "pos": {"x": payload["x"], "y": payload["y"]},
                "level": payload["level"],
                "health": payload["health"],
                "held": None,
                "vision": 3,
            }
        }

    handle = Ucbc2027Handle(Identity(2, 0, "a", 0, "ucbc2027"), bridge)
    assert handle.can_split(4, 5, level=1, health=7)
    new = handle.split(4, 5, level=1, health=7)
    assert isinstance(new, UnitViewDino)
    assert new.level == 1
    assert new.health == 7
    assert calls == [
        {"type": "can_split", "x": 4, "y": 5, "level": 1, "health": 7},
        {"type": "split", "x": 4, "y": 5, "level": 1, "health": 7},
    ]


def test_spawn_cost_queries_the_price_without_spending_bones() -> None:
    calls: list[dict[str, Any]] = []

    def bridge(name: str, payload: dict[str, Any]) -> dict[str, Any]:
        assert name == "query"
        calls.append(payload)
        return {"ok": 15}

    handle = Ucbc2027Handle(Identity(2, 0, "a", 0, "ucbc2027"), bridge)
    assert handle.spawn_cost() == 15
    assert calls == [{"type": "spawn_cost"}]


def test_lab_id_can_be_used_with_existing_attack_methods() -> None:
    calls: list[tuple[str, dict[str, Any]]] = []

    def bridge(name: str, payload: dict[str, Any]) -> dict[str, Any]:
        calls.append((name, payload))
        if payload["type"] == "lab_id":
            return {"ok": 1}
        if payload["type"] == "can_attack":
            return {"ok": True}
        assert payload["type"] == "attack"
        return {"ok": None}

    handle = Ucbc2027Handle(Identity(2, 0, "a", 0, "ucbc2027"), bridge)
    target = handle.lab_id(14, 8)
    assert handle.can_attack(target)
    handle.attack(target)
    assert calls == [
        ("query", {"type": "lab_id", "x": 14, "y": 8}),
        ("query", {"type": "can_attack", "bot_id": 1}),
        ("act", {"type": "attack", "bot_id": 1}),
    ]


def test_split_and_can_split_allow_omitting_health_for_an_even_split() -> None:
    calls: list[dict[str, Any]] = []

    def bridge(name: str, payload: dict[str, Any]) -> dict[str, Any]:
        calls.append(payload)
        assert payload["health"] is None
        if payload["type"] == "can_split":
            return {"ok": True}
        return {
            "ok": {
                "type": "dino",
                "id": 3,
                "pos": {"x": 4, "y": 5},
                "level": 1,
                "health": 20,
                "held": None,
                "vision": 3,
            }
        }

    handle = Ucbc2027Handle(Identity(2, 0, "a", 0, "ucbc2027"), bridge)
    assert handle.can_split(4, 5, 1)
    assert handle.split(4, 5, 1).health == 20
    assert handle.can_split(4, 5, 1, health=None)
    assert handle.split(4, 5, 1, health=None).health == 20
    assert [call["type"] for call in calls] == ["can_split", "split", "can_split", "split"]
