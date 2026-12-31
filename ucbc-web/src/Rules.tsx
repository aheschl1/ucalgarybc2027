import { useRef } from "react";
import { Link } from "react-router";
import { JumpBar, Rule, Section } from "./prose";
import { dino, Sprite, sprites, Tiles } from "./Tiles";

const SECTIONS = [
  ["overview", "Overview"],
  ["board", "The board"],
  ["turns", "Turns"],
  ["bones", "Bones"],
  ["dinos", "Dinos"],
  ["fossils", "Fossils"],
  ["artifacts", "Artifacts"],
  ["merge", "Merge and split"],
  ["attack", "Attacking"],
  ["vision", "Vision"],
  ["winning", "Winning"],
] as const;

const LEGEND = [
  [sprites.dirt, "empty"],
  [sprites.wall, "wall"],
  [sprites.aLab, "lab"],
  [sprites.fossil, "fossil"],
  [dino("a", 1), "red dino"],
  [dino("b", 1), "blue dino"],
  [sprites.lava, "lava"],
  [sprites.beacon, "artifact / beacon"],
] as const;

const DAMAGE = [
  [1, 1, 1],
  [2, 1, 1],
  [3, 1, 2],
  [4, 1, 3],
  [1, 4, 1],
  [10, 10, 5],
] as const;

function Legend() {
  return (
    <div className="my-3 grid grid-cols-3 gap-2 sm:grid-cols-9">
      {LEGEND.map(([src, label]) => (
        <div key={label} className="flex flex-col items-center gap-1 text-xs text-muted">
          <Sprite src={src} className="!size-10" />
          {label}
        </div>
      ))}
    </div>
  );
}

function Level({ team, level }: { team: "a" | "b"; level: number }) {
  return (
    <span className="flex items-center gap-2">
      <Sprite src={dino(team, level)} className="!size-6" />
      level {level}
    </span>
  );
}

export default function Rules() {
  const sectionList = useRef<HTMLElement>(null);

  return (
    <main className="docs mx-auto grid w-full max-w-6xl grid-cols-[minmax(0,1fr)] gap-12 px-4 py-8 sm:px-6 sm:py-10 md:grid-cols-[11rem_minmax(0,42rem)]">
      <nav ref={sectionList} aria-label="Game rules sections" className="text-sm md:sticky md:top-24 md:self-start">
        <p className="mb-2 text-xs font-medium tracking-wide text-muted uppercase">Game rules</p>
        <ul className="mb-6 flex flex-col gap-0.5">
          {SECTIONS.map(([id, title]) => (
            <li key={id}>
              <a href={`#${id}`} className="block rounded-md px-2 py-1 text-muted hover:bg-hover hover:text-fg">
                {title}
              </a>
            </li>
          ))}
        </ul>
        <Link to="/docs" className="block rounded-md px-2 py-1 text-muted hover:bg-hover hover:text-fg">
          Docs →
        </Link>
      </nav>

      <JumpBar id="rules-sections" watch={sectionList} sections={SECTIONS} />

      <article>
        <Section id="overview" title="Overview">
          <p>
            Two teams each have a lab that spends bones to spawn dinos. Dinos bring fossils home
            to earn more bones, claim artifacts for new powers, merge to grow stronger, and fight.
            A game lasts 1000 ticks, and each bot/dino runs once per tick.
          </p>
          <Tiles
            rows={[
              "A  _  .  .  #  .  .  #  .  .  B  _",
              "_  _  a1 .  #  f  f  #  .  b1 _  _",
              ".  .  .  .  .  .  .  .  .  .  .  .",
              ".  f  .  #  .  a2 b2 .  #  .  f  .",
              "~  .  .  #  .  .  .  .  #  .  .  ~",
              "~  .  f  .  .  *  *  .  .  f  .  ~",
            ]}
          />
          <p className="dim">
            To write and run a bot, see the <Link to="/docs">docs</Link>.
          </p>
        </Section>

        <Section id="board" title="The board">
          <p>
            A grid up to 64×64, with a mirrored standard map so both teams start alike. Each tile holds at most one
            thing.
          </p>
          <Legend />
          <Rule title="Diagonals count as one away.">
            Every range is a square: 1 away is the 8 tiles around you.
          </Rule>
          <Tiles
            rows={[".  .  .  .  .", ".  .+ .+ .+ .", ".  .+ a1 .+ .", ".  .+ .+ .+ .", ".  .  .  .  ."]}
            caption="The tiles 1 away from a dino."
          />
          <p>
            Dinos cannot enter walls, lab tiles, artifacts/beacons, other dinos, or fossils lying on
            the ground. Diagonal corner-passing is allowed, even between two walls. Lava is not
            implemented in the current engine yet.
          </p>
          <p>
            A dino currently moves up to 1 tile, once per turn. If movement range is increased later,
            the destination must be reachable through free cells in at most that many adjacent steps:
            you cannot jump over blockers, and detours must fit within the step budget. Movement is free.
            Use <code>can_move(x, y)</code> to check without moving; a successful query does not reserve
            the tile or spend the movement action. Staying on the same tile is not a move—use no action
            or <code>noop()</code> instead.
          </p>
        </Section>

        <Section id="turns" title="Turns">
          <p>
            Every tick, each bot takes a turn in the order it was spawned, so a random team's
            lab goes first. Per turn, a bot can:
          </p>
          <ul>
            <li>move once,</li>
            <li>attack once,</li>
            <li>merge or split once,</li>
            <li>and, if it's a lab, spawn once.</li>
          </ul>
          <p>
            Alternatively, a dino can spend its entire turn healing itself. It cannot move, attack,
            merge, split, grab, or drop in the same turn, either before or after healing. Queries
            and <code>noop()</code> do not spend or reset this allowance.
          </p>
          <p className="dim">Extra actions are refused, but your code keeps running.</p>
        </Section>

        <Section id="bones" title="Bones">
          <p>Bones are shared by the whole team. You start with 50.</p>
          <div className="stats">
            <div>
              <b>+1</b>
              <span>per tick</span>
            </div>
            <div>
              <b>+1</b>
              <span>per tick per fossil home</span>
            </div>
            <div>
              <b>10</b>
              <span>base spawn cost</span>
            </div>
            <div>
              <b>5</b>
              <span>per attack</span>
            </div>
          </div>
        </Section>

        <Section id="dinos" title="Dinos">
          <p>
            The lab can spawn a level 1 dino with 10 health on any free tile around it.
          </p>
          <p>
            Spawn price depends on the combined level of your living dinos, excluding the lab.
            At 0–9 total levels, a spawn costs 10 bones; at 10–11 it costs 15; at 12–13 it costs 20,
            and so on, adding 5 bones per 2 levels. Deaths lower the total and can make replacements
            cheaper. Merging and splitting preserve the total, so they do not change the price.
            Your bot can query <code>spawn_cost()</code> before spending bones.
          </p>
          <Tiles
            rows={[".+ .+ .+ .+", ".+ A  _  .+", ".+ _  _  .+", ".+ .+ .+ .+"]}
            caption="Where a lab can spawn."
          />
        </Section>

        <Section id="fossils" title="Fossils">
          <p>
            Grab a fossil to carry it; a dino holds one thing at a time. Drop it on your lab and
            your income goes up by 1 per tick. If a dino dies, what it held falls where it stood,
            for anyone to take.
          </p>
          <p>
            Deposited fossils stay in the lab’s inventory. An empty-handed dino within action distance
            can use <code>grab(x, y)</code> on any of the lab’s four tiles to take one fossil—even from
            an enemy lab. The most recently deposited fossil is taken first, keeping its original ID.
            This immediately reduces the stored count and the lab owner’s future income. A carried
            fossil earns nothing until deposited at your own lab.
          </p>
          <p>
            <code>fossils()</code> reports only what is currently stored in your own lab, not lifetime
            collections or carried fossils. This current inventory count also decides the fossil tie-break.
          </p>
          <Tiles rows={["A  _  .  .  f", "_  _  a1f .  ."]} caption="Bring fossils home." />
        </Section>

        <Section id="artifacts" title="Artifacts">
          <p>
            Artifacts and beacons are the same single-tile structure. Control them king-of-the-hill
            style: the first dino touching one, including diagonally, claims it for its team. Claiming
            is automatic and free; you cannot stand on the artifact itself.
          </p>
          <Tiles rows={[".  .  .", "*o a1 .", ".  .  ."]} caption="A claimed artifact." />
          <p>
            While any of the controlling team’s dinos remain adjacent, enemy dinos cannot take it.
            Once all friendly guards leave or die, an adjacent enemy claims it immediately—even if
            that enemy was already there. Empty hills keep their last owner until an enemy arrives.
            Actions resolve in order, so the first arrival wins a race to an unclaimed hill.
          </p>
          <p>
            Each artifact controlled at the end is worth 100 points. Ownership is not accumulated
            over time and gives no bone income. There is no separate beacon to build, upgrade, or
            destroy.
          </p>
          <table>
            <thead><tr><th>Character</th><th>Buff per owned artifact</th></tr></thead>
            <tbody>
              <tr><td>A</td><td>+1 attack strength, not attack range</td></tr>
              <tr><td>D</td><td>+1 defense</td></tr>
              <tr><td>S</td><td>+1 sight radius</td></tr>
              <tr><td>M</td><td>+1 movement range, still one move per turn</td></tr>
            </tbody>
          </table>
          <p>
            Bonuses apply to all friendly dinos and identical types stack. They are gained and lost
            immediately with control; empty owned hills keep their buffs. They do not change dino
            levels, health, action range, attack range, or lab stats. Longer moves still require a
            free path and capture hills only at their destination.
          </p>
          <p>
            Use <code>artifact_owner(x, y)</code> on a visible artifact tile to query its team, or
            <code>None</code> if unclaimed. <code>artifacts()</code> counts your controlled hills;
            <code>points()</code> returns your current bones plus their end-game value.
            Use <code>artifact_kind(x, y)</code> for a visible hill’s type, <code>buffs()</code> for
            your team’s totals, and <code>stats()</code> for your dino’s effective stats and ranges.
          </p>
        </Section>

        <Section id="merge" title="Merge and split">
          <p>
            <strong>Merge</strong> with a teammate 1 away: you move onto its tile and absorb it.
            Levels add, and both dinos’ current health adds, capped at 50.
          </p>
          <div className="flex items-start gap-4">
            <Tiles rows={["a1 a1"]} caption="level 1 + level 1" />
            <span className="my-4 leading-9 text-muted">→</span>
            <Tiles rows={[".  a2"]} caption="level 2" />
          </div>
          <p>
            <strong>Split</strong> a dino above level 1 into two whose levels add up to the
            original. Your bot chooses the new dino’s level and can optionally specify its health.
            With explicit health, the original keeps the remaining health and both must have at least 1.
            If health is omitted, health is split evenly; the original keeps any odd point.
            The new one acts from next tick.
          </p>
          <div className="flex items-start gap-4">
            <Tiles rows={["a3 ."]} caption="level 3" />
            <span className="my-4 leading-9 text-muted">→</span>
            <Tiles rows={["a2 a1"]} caption="level 2 + level 1" />
          </div>
        </Section>

        <Section id="attack" title="Attacking">
          <p>
            Attack an enemy dino 1 away for 5 bones. Damage uses Revised multiplicative defense:
            base attack and defense equal the dinos’ levels, with armor scaling K = 10.
            With no artifact bonuses, damage is max(1, floor(attacker level × 10 / (10 + target level))).
            Equal-level attacks are no longer fixed at 2 damage. Health never drops below 0.
          </p>
          <p>
            With artifact buffs, use attacker level + owned A count for attack, and target level +
            the target team’s owned D count for defense. Damage remains floored with a minimum of 1.
          </p>
          <table className="flags">
            <tbody>
              <tr className="dim">
                <td>attacker</td>
                <td>target</td>
                <td>damage</td>
              </tr>
              {DAMAGE.map(([a, t, d]) => (
                <tr key={`${a}-${t}`}>
                  <td>
                    <Level team="a" level={a} />
                  </td>
                  <td>
                    <Level team="b" level={t} />
                  </td>
                  <td>{d}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <p>
            A dino at 0 health dies at once. A living dino can heal only itself, using its entire
            turn, at 1 bone per 1 HP. <code>heal()</code> requests 1 HP by default; use
            <code>heal(amount)</code> to request more. Healing is limited by missing HP and the team’s
            available bones, and returns the actual HP restored. The current dino HP cap is 50,
            independent of level; new dinos still start with 10 HP. Labs cannot heal.
          </p>
          <p>
            <code>can_heal(amount)</code> checks without spending anything. Cost and HP per charge
            are configurable in the engine rules; <code>heal_cost()</code> and
            <code>heal_per_cost()</code> report the current settings.
          </p>
          <Rule title="Labs have 100 health. Lose yours and you lose the game." />
          <p>
            A lab’s four tiles share one health pool. A dino within attack range of any of those tiles
            can damage the lab for exactly its own level, ignoring armor, artifacts, and damage buffs.
            This still costs 5 bones and uses its attack for the turn. At 0 lab health, the attacker’s
            team wins immediately, regardless of points or remaining ticks.
          </p>
          <p>
            Use <code>lab_id(x, y)</code> on a visible lab tile to find its bot ID, then use
            <code>can_attack(id)</code> and <code>attack(id)</code>. All four tiles return the same ID;
            do not assume that a lab’s bot ID equals its team number.
          </p>
        </Section>

        <Section id="vision" title="Vision">
          <p>
            A bot sees a square around it: 2 from a lab's edge, 3 for a dino, plus 1 for every 2
            levels after the first, plus 1 for each owned S artifact. Labs get no artifact vision
            bonus. Looking further raises an error.
          </p>
          <p>
            Your own level and health, and your team's bones, fossils and artifacts, are always
            known. The enemy's totals and bot counts never are.
          </p>
          <p>
            Use <code>health()</code> or <code>me().health</code> for your current HP and
            <code>max_health()</code> for your HP cap. <code>health_of(bot_id)</code> works only for
            visible friendly dinos; enemy HP is not exposed to bots.
          </p>
        </Section>

        <Section id="winning" title="Winning">
          <p>
            Destroy the enemy lab to win at once. If a lab controller fails, its team immediately
            forfeits the set; the result shows the error. A failed dino is removed without forfeiting
            the set. Otherwise, after 1000 ticks, the team with:
          </p>
          <ol className="numbered">
            <li>the most points: 1 per unspent bone, 100 per artifact controlled at the end,</li>
            <li>then the most fossils currently stored in the lab,</li>
            <li>then the highest-level dino,</li>
            <li>then a coin toss.</li>
          </ol>
          <p>
            Or save up a huge pile of bones and buy an <strong>extinction event</strong>.
          </p>
        </Section>
      </article>
    </main>
  );
}
