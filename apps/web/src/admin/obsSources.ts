import { computed, shallowRef } from 'vue'
import { type Schemas, api, client } from './api'
import { showUnbuilt } from './tabs'

/*
 * The built-in overlays for the OBS sources page (docs/architecture.md OBS 連線): what each shows, its group (as the
 * tabs), its address and the browser source size it suits. One without `path` is not built yet and lists grey
 * (dev mode gives it its address, to draw its row ahead of the Host).
 * The Host tells which browser sources show an overlay; this side groups them per overlay.
 */

type SourceSize = { width: number; height: number } | 'audio'

export interface OverlayEntry {
  id: string
  group: string
  /** Its address on the Host; absent while it is not built. */
  path?: string
  /** The Host has no such overlay yet: never offered to OBS, which would keep a source showing a 404. */
  unbuilt?: true
  /** The module that has to be on for it; absent when it is always there. */
  module?: string
  /** Width and height for its browser source; `audio` for one that only plays sound. */
  size: SourceSize
}

const unbuilt = (path: string) => ({ path: showUnbuilt() ? path : undefined, unbuilt: true as const })

export const OVERLAYS: OverlayEntry[] = [
  { id: 'songs', group: 'song', path: '/overlay/songs/', module: 'songs', size: { width: 500, height: 300 } },
  { id: 'chat', group: 'chat', path: '/overlay/chat/', module: 'chat', size: { width: 400, height: 600 } },
  { id: 'alerts', group: 'interact', path: '/overlay/alerts/', module: 'alerts', size: { width: 1920, height: 1080 } },
  { id: 'checkin', group: 'interact', path: '/overlay/checkin/', module: 'checkin', size: { width: 800, height: 400 } },
  { id: 'sound', group: 'interact', path: '/overlay/sound/', module: 'sound', size: 'audio' },
  { id: 'counter', group: 'interact', path: '/overlay/counter/', module: 'counter', size: { width: 600, height: 200 } },
  { id: 'marathon', group: 'interact', path: '/overlay/marathon/', module: 'marathon', size: { width: 600, height: 160 } },
  { id: 'polls', group: 'interact', path: '/overlay/polls/', module: 'polls', size: { width: 600, height: 400 } },
  { id: 'bgm', group: 'media', path: '/overlay/bgm/', module: 'bgm', size: { width: 600, height: 120 } },
  { id: 'requests', group: 'media', ...unbuilt('/overlay/requests/'), size: { width: 1280, height: 720 } },
  { id: 'break', group: 'media', path: '/overlay/break/', module: 'screen-tools', size: { width: 1920, height: 1080 } },
  { id: 'warnings', group: 'media', path: '/overlay/warnings/', module: 'warnings', size: { width: 1920, height: 1080 } },
  { id: 'goals', group: 'media', ...unbuilt('/overlay/goals/'), size: { width: 800, height: 100 } },
  { id: 'captions', group: 'media', ...unbuilt('/overlay/captions/'), size: { width: 1600, height: 200 } },
  { id: 'avatar', group: 'media', path: '/overlay/mic-avatar/', module: 'mic-avatar', size: { width: 400, height: 400 } },
  { id: 'leaderboard', group: 'viewers', path: '/overlay/leaderboard/', size: { width: 400, height: 500 } },
  { id: 'shoutouts', group: 'viewers', path: '/overlay/clip/', module: 'clips', size: { width: 1280, height: 720 } },
  { id: 'credits', group: 'viewers', path: '/overlay/credits/', size: { width: 1920, height: 1080 } },
]

export interface OverlayRow {
  /** Unique per row: the overlay's ID, or the leaderboard's address for one board and period. */
  key: string
  entry: OverlayEntry
  /** The address to copy; absent for a grey row and for 「排行榜：其他」 until `pickedBoard`. */
  url?: string
  /** Board and period of a leaderboard row. */
  board?: { board: string; period: string }
  /** The browser sources showing it. */
  sources: Schemas['OverlaySource'][]
  /** Every scene any of those sources is in. */
  scenes: string[]
}

const pathOf = (overlay: string) => overlay.split('?')[0]

export const BOARDS: Schemas['BoardKind'][] = ['bits', 'gifts', 'chat', 'checkins']
export const PERIODS: Schemas['Period'][] = ['stream', 'month', 'all']
export const leaderboardUrl = (board: string, period: string) => `/overlay/leaderboard/?board=${board}&period=${period}`

type T = (key: string, values?: Record<string, unknown>) => string

/** A row's name: the overlay's, or 「排行榜：小奇點・本場」 for one board and period. */
export function overlayName(r: OverlayRow, t: T): string {
  if (r.board) {
    const board = t(`overlay.leaderboard.${r.board.board}`)
    return t('obsSources.leaderboardRow', { board, period: t(`leaderboard.periods.${r.board.period}`) })
  }
  return t(r.key === 'leaderboard-other' ? 'obsSources.names.leaderboardOther' : `obsSources.names.${r.entry.id}`)
}

/** A browser source's width and height for an overlay's suggested size; a sound-only one gets a small box. */
export function sourceSize(size: SourceSize): [number, number] {
  return size === 'audio' ? [100, 100] : [size.width, size.height]
}

/** The suggested size as a list shows it. */
export const sizeText = (size: SourceSize, t: T) => (size === 'audio' ? t('obsSources.audioOnly') : `${size.width} × ${size.height}`)

/**
 * How `scene` holds the row's overlay when no source of it is an item of the scene itself: through a group or a nested
 * scene, which the app never edits.
 */
export function indirectIn(r: OverlayRow, scene: string) {
  const via = r.sources.filter((s) => s.scenes.includes(scene)).map((s) => s.indirect.find((i) => i.scene === scene)?.via)
  if (!via.every(Boolean)) return undefined
  return via.includes('group') ? 'group' : via[0]
}

/** Puts a row's overlay in `scene` (POST /api/admin/obs/sources), naming a new source after it. */
export function addOverlay(scene: string, r: OverlayRow, t: T) {
  const [width, height] = sourceSize(r.entry.size)
  const name = t('obsSources.sourceName', { name: overlayName(r, t), app: t('app.name') })
  return api(client.POST('/api/admin/obs/sources', { body: { scene, overlay: r.url!, name, width, height } }))
}

/** The rows of the overlays at `paths` that `scene` does not hold yet, itself or through a group or a nested scene. */
export function missingFrom(scene: string, paths: string[], data: Schemas['ObsSources']): OverlayRow[] {
  return overlayRows(data.sources).filter((r) => r.url && paths.includes(r.url) && !r.scenes.includes(scene))
}

/** The switch of a row in `scene`: on puts its overlay there, off takes it out. */
export function setOverlayInScene(scene: string, r: OverlayRow, on: boolean, t: T) {
  if (on) return addOverlay(scene, r, t)
  return api(client.DELETE('/api/admin/obs/sources', { params: { query: { scene, overlay: r.url! } } }))
}

export interface ObsProblem {
  id: string
  text: string
  /** The page that fixes it. */
  to: string
}

/**
 * OBS problems for home's to-do list: an overlay with two or more sources, and background music missing from the
 * scene on air while a playlist rule names that scene. Each goes away once its cause does.
 */
export function obsProblems(
  data: Schemas['ObsSources'] | undefined,
  rules: Schemas['SceneRuleBody'][],
  off: Set<string>,
  t: T,
): ObsProblem[] {
  if (!data?.connected) return []
  const rows = overlayRows(data.sources, off)
  const problems: ObsProblem[] = rows
    .filter((r) => r.sources.length > 1)
    .map((r) => ({
      id: `duplicate:${r.key}`,
      text: t('obsSources.problems.duplicate', { name: overlayName(r, t), n: r.sources.length }),
      to: '/obs-sources',
    }))
  const live = data.live_scene?.toLowerCase()
  const bgm = rows.find((r) => r.key === 'bgm')
  const ruled = rules.some((r) => r.enabled && r.playlist && r.scenes.some((s) => s.toLowerCase() === live))
  if (live && bgm && ruled && !bgm.scenes.some((s) => s.toLowerCase() === live)) {
    problems.push({ id: 'bgm:scene', text: t('obsSources.problems.bgmNotInScene', { scene: data.live_scene }), to: '/obs-sources' })
  }
  return problems
}

function row(key: string, entry: OverlayEntry, sources: Schemas['OverlaySource'][], url?: string): OverlayRow {
  return { key, entry, url, sources, scenes: [...new Set(sources.flatMap((s) => s.scenes))] }
}

/**
 * One row per overlay, in the tabs' group order; a leaderboard gets one row per board and period OBS shows, then
 * 「排行榜：其他」. Overlays of modules turned off are left out.
 */
export function overlayRows(sources: Schemas['OverlaySource'][], off: Set<string> = new Set()): OverlayRow[] {
  return OVERLAYS.filter((o) => !o.module || !off.has(o.module)).flatMap((o) => {
    if (!o.path) return [row(o.id, o, [])]
    const mine = sources.filter((s) => pathOf(s.overlay) === o.path)
    if (o.id !== 'leaderboard') return [row(o.id, o, mine, o.path)]
    const boards = [...new Set(mine.map((s) => s.overlay))].flatMap((overlay) => {
      const query = new URLSearchParams(overlay.split('?')[1] ?? '')
      const [board, period] = [query.get('board'), query.get('period')]
      if (!board || !period) return []
      const r = row(overlay, o, mine.filter((s) => s.overlay === overlay), overlay)
      return [{ ...r, board: { board, period } }]
    })
    return [...boards, row('leaderboard-other', o, [])]
  })
}

/** 「排行榜：其他」 with a board and period picked: that board as OBS has it, else a source still to be made. */
export function pickedBoard(rows: OverlayRow[], board: string, period: string): OverlayRow {
  const other = rows.find((r) => r.key === 'leaderboard-other')!
  const mine = rows.find((r) => r.board?.board === board && r.board.period === period)
  return { ...(mine ?? { ...other, url: leaderboardUrl(board, period), board: { board, period } }), key: other.key }
}

/** What OBS has of one overlay, for the status link on its pages. */
export type ObsPresence =
  | { kind: 'offline' }
  /** OBS is connected but the last read is from before: nothing to show until the next read. */
  | { kind: 'checking' }
  | { kind: 'missing' }
  | { kind: 'duplicate'; sources: number }
  | { kind: 'in'; scenes: number; live: boolean }

/**
 * Where `overlay` (a path, with the query a leaderboard needs) is in OBS, from `GET /api/admin/obs/sources`.
 * `connected` is OBS from the live state (`obsConnected`), which wins over the read's own; undefined (unknown)
 * leaves it to the read.
 */
export function obsPresence(overlay: string, data: Schemas['ObsSources'] | undefined, connected?: boolean): ObsPresence {
  if (connected === false) return { kind: 'offline' }
  if (!data?.connected) return connected ? { kind: 'checking' } : { kind: 'offline' }
  const exact = overlay.includes('?')
  const mine = data.sources.filter((s) => (exact ? s.overlay === overlay : pathOf(s.overlay) === overlay))
  if (mine.length > 1) return { kind: 'duplicate', sources: mine.length }
  const scenes = mine[0]?.scenes ?? []
  if (!scenes.length) return { kind: 'missing' }
  return { kind: 'in', scenes: scenes.length, live: !!data.live_scene && scenes.includes(data.live_scene) }
}

/** The status chip's colour (prototype `.chip`): green in a scene on air, yellow in OBS but off air or added twice, grey
 * otherwise. */
export function presenceTint(p: ObsPresence): 'green' | 'yellow' | 'muted' {
  if (p.kind === 'in') return p.live ? 'green' : 'yellow'
  return p.kind === 'duplicate' ? 'yellow' : 'muted'
}

// One shared copy for every status link: read when a page with one opens, at most once per couple of seconds.
const shared = shallowRef<Schemas['ObsSources']>()
const view = computed(() => shared.value)
let readAt = 0
let reading: Promise<void> | undefined
// Asked to read right now while a read was under way: that read may have started before the change, so one more.
let again = false

/** The overlays' places in OBS, read again when a page that shows them opens (`force`: right now). */
export function useObsSources(force = false) {
  if (reading) again ||= force
  else if (force || Date.now() - readAt > 2000) {
    reading = api(client.GET('/api/admin/obs/sources'))
      .then((data) => {
        shared.value = data
        readAt = Date.now()
      })
      .catch(() => {})
      .finally(() => {
        reading = undefined
        if (again) {
          again = false
          useObsSources(true)
        }
      })
  }
  return view
}
