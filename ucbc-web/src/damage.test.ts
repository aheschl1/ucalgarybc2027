import { describe, expect, it } from "vitest";
import { ALGORITHMS, calculateCustomDamage, calculateDamage, mergedHealth, type DamageInput } from "./damage";

const input: DamageInput = {
  attackerLevel: 5, attackerHealth: 40, attack: 7, attackBuff: 3,
  receiverLevel: 3, receiverHealth: 20, defenseBuff: 4,
  baseDefense: 3, defenseScale: 10,
};

describe("Old (2026-11-14)", () => {
  it.each([
    [1, 1, 2], [3, 3, 2], [2, 1, 1], [1, 2, 1],
    [3, 1, 4], [4, 1, 9], [1, 3, 2], [1, 4, 4],
  ])("matches rules.rs for level %i attacking %i", (attackerLevel, receiverLevel, expected) => {
    expect(calculateDamage("old", { ...input, attackerLevel, receiverLevel }).damage).toBe(expected);
  });

  it("ignores experimental attack stats and artifacts", () => {
    expect(calculateDamage("old", input).damage).toBe(4);
    expect(calculateDamage("old", { ...input, attack: 0, attackBuff: 999, defenseBuff: 999 }).damage).toBe(4);
  });
});

describe("custom formulas", () => {
  it("exposes independent armor and scaling in custom formulas", () => {
    expect(calculateCustomDamage("max(1, floor((A + B) * K / (K + R + F)))", input).damage).toBe(5);
  });
  it("exposes all combat stats including both health values", () => {
    expect(calculateCustomDamage("A + B + L + X + F + D + AH + RH", input).damage).toBe(84);
  });

  it("floors the final value, not intermediate arithmetic", () => {
    expect(calculateCustomDamage("A * X / (X + D) + B - F", input).damage).toBe(3);
    expect(calculateCustomDamage("0.6 + 0.6", input).damage).toBe(1);
  });

  it("clamps negative damage and lethal hits", () => {
    expect(calculateCustomDamage("-1.5", input).damage).toBe(0);
    expect(calculateCustomDamage("1000", input).remainingHealth).toBe(0);
    expect(calculateCustomDamage("1000", input).healthLost).toBe(20);
  });
});

describe("proposed formulas", () => {
  it("uses independent base defense and floors revised multiplicative damage", () => {
    expect(calculateDamage("revisedMultiplicative", input).damage).toBe(5);
    expect(calculateDamage("revisedMultiplicative", { ...input, baseDefense: 0, defenseBuff: 0 }).damage).toBe(10);
    expect(calculateDamage("revisedMultiplicative", { ...input, attack: 0, attackBuff: 0 }).damage).toBe(1);
  });

  it("never increases revised damage when defense or defense bonuses increase", () => {
    const baseline = calculateDamage("revisedMultiplicative", input).damage;
    for (let extra = 0; extra <= 100; extra++) {
      expect(calculateDamage("revisedMultiplicative", { ...input, baseDefense: input.baseDefense + extra }).damage).toBeLessThanOrEqual(baseline);
      expect(calculateDamage("revisedMultiplicative", { ...input, defenseBuff: input.defenseBuff + extra }).damage).toBeLessThanOrEqual(baseline);
      expect(calculateDamage("revisedMultiplicative", { ...input, attackBuff: input.attackBuff + extra }).damage).toBeGreaterThanOrEqual(baseline);
    }
  });

  it("makes armor less effective with a larger K and ignores the absolute level gap", () => {
    expect(calculateDamage("revisedMultiplicative", { ...input, defenseScale: 100 }).damage).toBe(9);
    expect(calculateDamage("revisedMultiplicative", { ...input, attackerLevel: 100, receiverLevel: 1 }).damage).toBe(5);
  });
  it("takes the absolute value of the entire defense expression", () => {
    expect(calculateDamage("rpg", input).defense).toBe(2);
    expect(calculateDamage("rpg", { ...input, attackerLevel: 1 }).defense).toBe(6);
  });

  it("floors Standard RPG after the multiplier, buff, and defense", () => {
    expect(calculateDamage("rpg", input).damage).toBe(11);
  });

  it("applies subtractive defense and its minimum of 1", () => {
    expect(calculateDamage("subtractive", input).damage).toBe(8);
    expect(calculateDamage("subtractive", { ...input, attack: 7.9 }).damage).toBe(8);
    expect(calculateDamage("subtractive", { ...input, attack: 0, attackBuff: 0 }).damage).toBe(1);
  });

  it("multiplies the attack buff in Multiplicative defense", () => {
    expect(calculateDamage("multiplicative", input).damage).toBe(6);
    expect(calculateDamage("multiplicative", { ...input, attack: 1, attackBuff: 0 }).damage).toBe(0);
  });

  it("applies buffs outside the fraction in Multiplicative defense 2", () => {
    expect(calculateDamage("multiplicative2", input).damage).toBe(3);
  });

  it.each(["rpg", "multiplicative2"] as const)("clamps negative %s damage instead of healing", (algorithm) => {
    const result = calculateDamage(algorithm, { ...input, attack: 0, attackBuff: 0 });
    expect(result.rawDamage).toBeLessThan(0);
    expect(result.damage).toBe(0);
    expect(result.remainingHealth).toBe(20);
  });

  it.each(ALGORITHMS)("saturates health at zero for $name", ({ id }) => {
    const result = calculateDamage(id, { ...input, receiverHealth: 1 });
    expect(result.remainingHealth).toBe(0);
    expect(result.healthLost).toBe(1);
  });

  it("does not round fractional health before calculating", () => {
    const result = calculateDamage("multiplicative", { ...input, receiverHealth: 19.4 });
    expect(result.remainingHealth).toBeCloseTo(13.4);
    expect(result.healthLost).toBe(6);
  });

  it("uses full attack when defense is zero", () => {
    expect(calculateDamage("multiplicative", { ...input, attackerLevel: 3, defenseBuff: 0 }).damage).toBe(10);
  });

  it("presets merged health with the engine's 50 HP cap", () => {
    expect([1, 2, 5, 6, 100].map(mergedHealth)).toEqual([10, 20, 50, 50, 50]);
  });
});
