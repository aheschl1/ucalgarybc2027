import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { ALGORITHMS, calculateDamage, type Algorithm, type DamageInput } from "./damage";

// This test ensures that the damage calculator in TypeScript matches the Rust implementation in games/ucbc2027/src/damage.rs
// Rust damage.rs reads this exact fixture too, so either implementation drifting fails tests.
const cases = JSON.parse(readFileSync(new URL("../../games/ucbc2027/tests/damage_cases.json", import.meta.url), "utf8")) as
  (Omit<DamageInput, "attackerHealth" | "receiverHealth"> & { name: string; expected: Record<Algorithm, number> })[];

it.each(cases)("matches the engine's damage vectors: $name", (testCase) => {
  const input = { ...testCase, attackerHealth: 50, receiverHealth: 50 };
  for (const { id } of ALGORITHMS) {
    expect(calculateDamage(id, input).damage, id).toBe(testCase.expected[id]);
  }
});
