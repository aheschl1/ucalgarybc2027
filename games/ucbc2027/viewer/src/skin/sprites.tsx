// How each thing on the board looks. A sprite draws one thing in SVG, in a box at the
// origin: one tile of `CELL` units, or 2x2 tiles for a lab. The board places it, takes
// clicks, and draws the selection, so a sprite only draws.

import "./skin.css";

import type { ComponentType } from "react";

import type { ArtifactView, Environment, ItemView, UnitEntry } from "../api.gen.ts";
import { dinoTier } from "./assets.ts";
import { useSkin, type Skin } from "./skin.ts";

/** A tile's side in SVG units. */
export const CELL = 16;

/** A sprite for each `type` of a generated union, given the thing as prop `P`. A new type
 * in the Rust fails the type check here until it has a sprite. */
type Sprites<U extends { type: string }, P extends string> = {
  [T in U["type"]]: ComponentType<{ [K in P]: Extract<U, { type: T }> }>;
};

type Of<U, T> = Extract<U, { type: T }>;

function forTeam<T>(pictures: T[], team: number): T {
  return pictures[team % pictures.length]!;
}

function Picture({ href, side = 1, className }: { href: string; side?: number; className?: string }) {
  return <image className={className} href={href} width={side * CELL} height={side * CELL} />;
}

/** A dino's frames for its team and level. */
function dinoFrames(skin: Skin, team: number, level: number): string[] {
  return forTeam(skin.dino, team)[dinoTier(level)]!;
}

function EmptyTile() {
  return <Picture href={useSkin().empty} />;
}

function WallTile() {
  return <Picture href={useSkin().wall} />;
}

function LabTile({ tile }: { tile: Of<Environment, "lab"> }) {
  return <Picture href={forTeam(useSkin().labTile, tile.team)} />;
}

/** Also drawn on its own for the fossils lying on the board, which have no item view. */
export function FossilSprite() {
  return <Picture href={useSkin().fossil} />;
}

/** A neutral or team-colored beacon; owner changes are a dynamic board layer. */
export function ArtifactSprite({ owner, kind = "attack" }: { owner: number | null; kind?: ArtifactView["kind"] }) {
  const color = owner == null ? "#d4a72c" : `var(--ucbc-team-${owner})`;
  const letter = { attack: "A", defense: "D", sight: "S", movement: "M" }[kind];
  return (
    <g className="u27-artifact" data-owner={owner ?? "neutral"} data-kind={kind}>
      <title>{`${kind} artifact (+1 ${kind === "attack" ? "attack strength" : kind}): ${owner == null ? "unclaimed" : `team ${owner}`}`}</title>
      <rect x={3} y={6} width={10} height={9} rx={2} fill="#292524" stroke={color} />
      <path d="M8 7 L11 10 L8 13 L5 10 Z" fill={color} />
      <text className="u27-artifact-label" x={8} y={4} textAnchor="middle" fontSize={6} fontWeight="bold"
        fill="#fafaf9" stroke="#292524" strokeWidth={1} paintOrder="stroke" aria-label={kind}>
        {letter}
      </text>
    </g>
  );
}

function HeldDino({ item }: { item: Of<ItemView, "dino"> }) {
  return <Picture href={dinoFrames(useSkin(), item.team, item.level)[0]!} />;
}

function Lab({ unit }: { unit: Of<UnitEntry, "lab"> }) {
  return <Picture href={forTeam(useSkin().lab, unit.team)} side={2} />;
}

/** The dino in its idle loop (skin.css swaps the frames), its level in the top-left
 * corner, and what it holds in the bottom-right quarter. */
function Dino({ unit }: { unit: Of<UnitEntry, "dino"> }) {
  return (
    <>
      {dinoFrames(useSkin(), unit.team, unit.level).map((href, i) => (
        <Picture key={i} href={href} className={`u27-frame u27-frame-${i}`} />
      ))}
      <text className="u27-level" x={1} y={1}>
        {unit.level}
      </text>
      {unit.held ? (
        <g className="u27-held" transform={`translate(${CELL / 2} ${CELL / 2}) scale(0.5)`}>
          <ItemSprite item={unit.held} />
        </g>
      ) : null}
    </>
  );
}

const tiles: Sprites<Environment, "tile"> = {
  empty: EmptyTile, wall: WallTile, lab: LabTile, artifact: EmptyTile,
};
const items: Sprites<ItemView, "item"> = { fossil: FossilSprite, dino: HeldDino };
const units: Sprites<UnitEntry, "unit"> = { lab: Lab, dino: Dino };

// Each draws a thing with the sprite for its type. The tables pair each type with its
// own sprite, which the type checker cannot see through an index, hence the casts.

export function TileSprite({ tile }: { tile: Environment }) {
  const Sprite = tiles[tile.type] as ComponentType<{ tile: Environment }>;
  return <Sprite tile={tile} />;
}

export function ItemSprite({ item }: { item: ItemView }) {
  const Sprite = items[item.type] as ComponentType<{ item: ItemView }>;
  return <Sprite item={item} />;
}

export function UnitSprite({ unit }: { unit: UnitEntry }) {
  const Sprite = units[unit.type] as ComponentType<{ unit: UnitEntry }>;
  return <Sprite unit={unit} />;
}
