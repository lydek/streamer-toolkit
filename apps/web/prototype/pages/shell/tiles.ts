import type { Schemas } from '../../../src/admin/api'
import type { Stage } from '../../../src/admin/preStream'
import { SOON_PAGES } from '../../../src/admin/tabs'

/** One tile status line: never blank, never a stale value while loading or failed. */
/** What a tile shows; `num` is its big value (a count or a short word) with `unit` after it, `text` the line under it. */
export type Line = { state: 'loading' } | { state: 'failed' } | { state: 'ready'; text: string; num?: string; unit?: string }

/** A count (12, 1,234, +3) or a time (1:23, 2.5); anything else is a word (a scene, a state) and reads smaller. */
export const COUNT = /^[\d,+:.]+$/

export interface Tile {
  id: string
  icon: string
  /** The icon's color (prototype tints); `muted` for a feature not built yet. */
  tint: 'primary' | 'green' | 'yellow' | 'red' | 'blue' | 'muted'
  /** Not a module's: shown whatever modules are on. */
  always?: boolean
  /** The module that shows it, when the ID is not that module's (a tile keeps the ID it had while unbuilt). */
  module?: string
  /** Wider than a tile in the 12-column grid: `m` a third of a row, `l` two thirds, `w` a whole row. */
  size?: 'm' | 'l' | 'w'
  /** A feature not built yet: a grey tile that does nothing; `label` is its page's name key. */
  unbuilt?: { label: string }
}

/** The small tiles that open in place into a block, and how wide the block is (prototype `NATURAL`). */
export const EXPANDS: Record<string, 'm' | 'l' | 'w'> = { stats: 'w', summary: 'w', fulfill: 'w', feed: 'l' }

/** Default home order: the stage blocks, then one tile per module (and the event feed); a disabled module shows no tile. */
const BUILT_TILES: Tile[] = [
  // The stage blocks, shown on home itself (no drawer); the Host puts them first in lists saved before they joined.
  { id: 'pending', icon: 'pi pi-exclamation-circle', tint: 'primary', always: true, size: 'w' },
  { id: 'checklist', icon: 'pi pi-verified', tint: 'green', always: true, size: 'w' },
  { id: 'stats', icon: 'pi pi-chart-bar', tint: 'blue', always: true },
  { id: 'summary', icon: 'pi pi-flag', tint: 'yellow', always: true },
  { id: 'fulfill', module: 'redemption', icon: 'pi pi-inbox', tint: 'red' },
  { id: 'queue', icon: 'pi pi-list', tint: 'red', always: true },
  { id: 'chat', icon: 'pi pi-comments', tint: 'blue' },
  { id: 'alerts', icon: 'pi pi-bell', tint: 'yellow' },
  { id: 'feed', icon: 'pi pi-bolt', tint: 'yellow', always: true },
  { id: 'redemption', icon: 'pi pi-gift', tint: 'red' },
  { id: 'checkin', icon: 'pi pi-check-square', tint: 'green' },
  { id: 'sound', icon: 'pi pi-volume-up', tint: 'primary' },
  { id: 'scene', icon: 'pi pi-images', tint: 'blue' },
  { id: 'mixer', icon: 'pi pi-sliders-v', tint: 'blue' },
  { id: 'bgm', icon: 'pi pi-headphones', tint: 'yellow' },
  { id: 'counter', icon: 'pi pi-hashtag', tint: 'red' },
  { id: 'screen-tools', icon: 'pi pi-moon', tint: 'yellow' },
  { id: 'rehearsal', icon: 'pi pi-play-circle', tint: 'blue', always: true },
  { id: 'image-sizes', icon: 'pi pi-image', tint: 'green', always: true },
  { id: 'stream-info', icon: 'pi pi-pencil', tint: 'red' },
  { id: 'rewards', icon: 'pi pi-star', tint: 'yellow' },
  { id: 'polls', icon: 'pi pi-chart-bar', tint: 'blue' },
  { id: 'commands', module: 'bot', icon: 'pi pi-reply', tint: 'green' },
  { id: 'songs', icon: 'pi pi-microphone', tint: 'primary' },
  { id: 'credits', icon: 'pi pi-list', tint: 'primary', always: true },
  { id: 'shoutouts', module: 'clips', icon: 'pi pi-video', tint: 'blue' },
  { id: 'raids', icon: 'pi pi-send', tint: 'blue' },
  { id: 'avatar', icon: 'pi pi-face-smile', tint: 'green' },
  { id: 'viewers', icon: 'pi pi-users', tint: 'blue', always: true },
]

/**
 * Features not built yet, from the pages tabs.ts marks as home tiles. The ID is the page path without its `/`
 * (kebab-case, which the Host's `home-tiles` accepts), so a feature keeps its tile ID once it is built.
 */
export const UNBUILT_TILES: Tile[] = SOON_PAGES.filter((p) => p.soon!.tile && !BUILT_TILES.some((t) => `/${t.id}` === p.path)).map((p) => ({
  id: p.path.slice(1),
  icon: p.soon!.icon,
  tint: 'muted',
  unbuilt: { label: p.label },
}))

/** Every tile: the built ones in default order, then the unbuilt ones (so hidden grey tiles list last). */
export const TILES: Tile[] = [...BUILT_TILES, ...UNBUILT_TILES]

/** The tiles home shows, in order: those of enabled modules, and the ones shown whatever modules are on (incl. grey ones). */
export function homeTiles(modules: Schemas['ModuleState'][], tiles = TILES) {
  const enabled = new Set(modules.filter((m) => m.enabled).map((m) => m.id))
  return tiles.filter((t) => t.always || t.unbuilt || enabled.has(t.module ?? t.id))
}

/** Each stage's home before it is arranged (prototype `DEFAULTS`, only built features). A saved arrangement always
 * wins, so changing these never rewrites a home the user arranged. */
export const STAGE_DEFAULTS: Record<Stage, string[]> = {
  before: ['checklist', 'scene', 'mixer', 'songs', 'rewards', 'commands', 'screen-tools', 'bgm', 'sound', 'alerts', 'chat'],
  live: ['pending', 'chat', 'alerts', 'songs', 'scene', 'mixer', 'bgm', 'counter', 'sound', 'screen-tools', 'queue', 'redemption', 'checkin', 'shoutouts', 'avatar', 'polls'],
  after: ['fulfill', 'summary', 'credits', 'counter', 'viewers', 'redemption', 'checkin', 'songs', 'chat'],
}
export const stageDefaults = (stage: Stage, tiles = TILES) =>
  STAGE_DEFAULTS[stage].flatMap((id) => tiles.find((t) => t.id === id) ?? [])

/**
 * The home's tiles in saved order (`null`: never arranged, `defaults`). Unknown and repeated IDs are skipped.
 */
export function arrangedTiles(saved: string[] | null, tiles = TILES, defaults = tiles): Tile[] {
  if (!saved) return defaults
  const byId = new Map(tiles.map((t) => [t.id, t]))
  return [...new Set(saved)].flatMap((id) => byId.get(id) ?? [])
}

/** Tiles not on the home: removed ones and features added since the last arrange (never inserted on their own). */
export function availableTiles(arranged: Tile[], tiles = TILES): Tile[] {
  const shown = new Set(arranged.map((t) => t.id))
  return tiles.filter((t) => !shown.has(t.id))
}

/** IDs with `id` swapped with its neighbour (`step` -1: earlier, 1: later), passing over `hidden` ones. */
export function moveTile(arranged: Tile[], id: string, step: -1 | 1, hidden?: ReadonlySet<string>): string[] {
  const ids = arranged.map((t) => t.id)
  const shown = ids.filter((other) => !hidden?.has(other))
  const from = ids.indexOf(id)
  const to = ids.indexOf(shown[shown.indexOf(id) + step])
  if (from >= 0 && to >= 0) [ids[from], ids[to]] = [ids[to], ids[from]]
  return ids
}

/** IDs with `id` dragged onto `target`: it takes the target's place; `hidden` ones stay where they are. */
export function dropTile(arranged: Tile[], id: string, target: string, hidden?: ReadonlySet<string>): string[] {
  const ids = arranged.map((t) => t.id)
  const shown = ids.filter((other) => !hidden?.has(other))
  const from = shown.indexOf(id)
  const to = shown.indexOf(target)
  if (from < 0 || to < 0) return ids
  shown.splice(from, 1)
  shown.splice(to, 0, id)
  let next = 0
  return ids.map((other) => (hidden?.has(other) ? other : shown[next++]))
}

/** 1-based position of tile `id`, for announcements. */
export const tilePosition = (arranged: Tile[], id: string) => arranged.findIndex((t) => t.id === id) + 1
