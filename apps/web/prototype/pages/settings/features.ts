import { computed, shallowRef } from 'vue'
import { type Schemas, api, client } from '../../../src/admin/api'
import { useServices } from '../../../src/admin/services'
import { SCOPES } from '../../../src/admin/twitch'

/*
 * Every feature of the design, for the feature page in settings (docs/scope.md 階段 0). A feature owns one or more
 * pages (tabs.ts paths); a built feature is a Host module (`module`) and can be turned on and off; the rest show
 * 「還沒有這個功能」. Dependencies live here, per feature; there is no rules engine.
 */

export interface Feature {
  id: string
  group: string
  icon: string
  pages: string[]
  /** The Host module behind a built feature; absent while it is not built. */
  module?: string
  /** Always on (home). */
  fixed?: boolean
  needs?: 'obs' | 'program'
  /** Twitch scopes it adds, asked for the first time it is turned on. */
  scopes?: string[]
  /** Features it cannot work without. */
  requires?: string[]
  /** Features that keep working but lose something when this one is off (i18n key `features.<id>.affects`). */
  affects?: string[]
  /** Its rules page, linked from its row in settings. */
  rules?: string
  /** Pages that work with other features' modules (兌換時播放: sounds and media): open while any of them is on, and no
   * switch or row of their own in settings. */
  openWith?: string[]
}

export const FEATURES: Feature[] = [
  { id: 'home', group: 'home', icon: 'pi pi-home', pages: ['/'], fixed: true },
  { id: 'streamInfo', group: 'home', icon: 'pi pi-pencil', pages: ['/stream-info'], module: 'stream-info', scopes: ['channel:manage:broadcast'] },
  { id: 'rehearsal', group: 'home', icon: 'pi pi-play-circle', pages: ['/rehearsal'], fixed: true },
  { id: 'songs', group: 'song', icon: 'pi pi-microphone', pages: ['/songs', '/song-list', '/song-rules'], module: 'songs' },
  { id: 'singingBooth', group: 'song', icon: 'pi pi-headphones', pages: ['/singing-booth'], module: 'singing-booth', needs: 'program', requires: ['songs'] },
  { id: 'chat', group: 'chat', icon: 'pi pi-comments', pages: ['/chat-log', '/chat', '/chat-window'], module: 'chat' },
  { id: 'chatFilter', group: 'chat', icon: 'pi pi-filter', pages: ['/chat-filter', '/chat-filter-log'], module: 'chat-filter', scopes: [SCOPES.chatMessages, SCOPES.bannedUsers] },
  { id: 'bot', group: 'chat', icon: 'pi pi-reply', pages: ['/commands', '/commands-other', '/timers', '/greetings'], module: 'bot', scopes: [SCOPES.chatWrite] },
  { id: 'alerts', group: 'interact', icon: 'pi pi-bell', pages: ['/alerts', '/alert-events', '/alert-log'], module: 'alerts' },
  { id: 'checkin', group: 'interact', icon: 'pi pi-check-square', pages: ['/checkin', '/card-style', '/checkin-rules'], module: 'checkin', rules: '/checkin-rules' },
  { id: 'rewards', group: 'interact', icon: 'pi pi-star', pages: ['/rewards'], module: 'rewards', scopes: [SCOPES.redemptions], affects: ['songs'] },
  { id: 'polls', group: 'interact', icon: 'pi pi-chart-bar', pages: ['/polls'], module: 'polls', scopes: ['channel:manage:polls', 'channel:manage:predictions'] },
  { id: 'rewardPlayback', group: 'interact', icon: 'pi pi-play', pages: ['/reward-playback'], openWith: ['sound', 'media'] },
  { id: 'redemption', group: 'interact', icon: 'pi pi-gift', pages: ['/redemptions'], module: 'redemption', affects: ['checkin'] },
  { id: 'counters', group: 'interact', icon: 'pi pi-hashtag', pages: ['/counters'], module: 'counter' },
  { id: 'marathon', group: 'interact', icon: 'pi pi-stopwatch', pages: ['/marathon'], module: 'marathon' },
  { id: 'scenes', group: 'media', icon: 'pi pi-images', pages: ['/scenes', '/modes'], module: 'scene', needs: 'obs', affects: ['music'] },
  { id: 'mixer', group: 'media', icon: 'pi pi-sliders-v', pages: ['/mixer'], module: 'mixer', needs: 'obs' },
  { id: 'obsSources', group: 'media', icon: 'pi pi-clone', pages: ['/obs-sources'], needs: 'obs', fixed: true },
  { id: 'music', group: 'media', icon: 'pi pi-headphones', pages: ['/music', '/music-playlists', '/music-library'], module: 'bgm' },
  { id: 'musicRequests', group: 'media', icon: 'pi pi-youtube', pages: ['/music-requests'] },
  { id: 'sound', group: 'media', icon: 'pi pi-volume-up', pages: ['/sounds'], module: 'sound' },
  { id: 'screenTools', group: 'media', icon: 'pi pi-desktop', pages: ['/screen-tools'], module: 'screen-tools' },
  { id: 'warnings', group: 'media', icon: 'pi pi-exclamation-triangle', pages: ['/warnings'], module: 'warnings' },
  { id: 'media', group: 'media', icon: 'pi pi-video', pages: ['/media'], module: 'media' },
  { id: 'goals', group: 'media', icon: 'pi pi-flag', pages: ['/goals'] },
  { id: 'captions', group: 'media', icon: 'pi pi-align-left', pages: ['/captions'] },
  { id: 'avatar', group: 'media', icon: 'pi pi-face-smile', pages: ['/avatar'], module: 'avatar', needs: 'program' },
  { id: 'micAvatar', group: 'media', icon: 'pi pi-microphone', pages: ['/mic-avatar'], module: 'mic-avatar', needs: 'obs' },
  { id: 'outfits', group: 'media', icon: 'pi pi-user', pages: ['/outfits'], needs: 'program' },
  { id: 'overlayLook', group: 'media', icon: 'pi pi-palette', pages: ['/overlay-look'], fixed: true },
  { id: 'imageSizes', group: 'media', icon: 'pi pi-image', pages: ['/image-sizes'], fixed: true },
  { id: 'viewers', group: 'viewers', icon: 'pi pi-users', pages: ['/viewers'], module: 'viewers', scopes: ['moderation:read', 'channel:read:vips'] },
  { id: 'roles', group: 'viewers', icon: 'pi pi-tags', pages: ['/roles'], requires: ['viewers'], module: 'roles' },
  { id: 'leaderboard', group: 'viewers', icon: 'pi pi-trophy', pages: ['/leaderboard'], fixed: true },
  { id: 'credits', group: 'viewers', icon: 'pi pi-list', pages: ['/credits'], fixed: true },
  { id: 'shoutouts', group: 'viewers', icon: 'pi pi-video', pages: ['/shoutouts'], module: 'clips', scopes: [SCOPES.shoutouts] },
  { id: 'raids', group: 'viewers', icon: 'pi pi-send', pages: ['/raids'], module: 'raids', scopes: [SCOPES.raids, SCOPES.follows] },
]

/** On: always-on, or a built feature whose module is enabled. A feature not built yet is never on. */
/** A row of the permission list: a feature's permissions, or ones picked on their own (`optional`, no switch). */
export interface ScopeRow {
  id: string
  scopes: string[]
  module?: string
  fixed?: boolean
  optional?: true
}

/** 置頂 and deleting a message ask for it when first used; chat works without it. */
const CHAT_PIN: ScopeRow = { id: 'chatPin', scopes: [SCOPES.chatMessages], optional: true }

export const SCOPE_ROWS: ScopeRow[] = [
  CHAT_PIN,
  // The same for timing out and banning from the chat log.
  { id: 'chatBan', scopes: [SCOPES.bannedUsers], optional: true },
  ...FEATURES.flatMap((f) => (f.scopes?.length ? [{ ...f, scopes: f.scopes }] : [])),
]

/** A feature not built yet whose permissions are already picked on their own. The app has none left; the prototype's
 *  copies of the permission pages still ask. */
export const pickedElsewhere = (r: ScopeRow) => !r.module && !r.optional && r.scopes.every((s) => CHAT_PIN.scopes.includes(s))

/** A feature that asks for 置頂's permission too: holding that one says nothing about wanting the feature, so only its
 *  being on, or its own switch, ticks its row. */
export const sharesPinScope = (r: ScopeRow) => !r.optional && r.scopes.some((s) => CHAT_PIN.scopes.includes(s))

export function isOn(f: Pick<Feature, 'fixed' | 'module'>, modules: Schemas['ModuleState'][]): boolean {
  return !!f.fixed || (!!f.module && !!modules.find((m) => m.id === f.module)?.enabled)
}

/** What turning `f` on needs first: features it requires that are off, and scopes not granted yet. */
export function turnOnPlan(f: Feature, on: (f: Feature) => boolean, granted: Set<string>, all = FEATURES) {
  return {
    requires: (f.requires ?? []).map((id) => all.find((x) => x.id === id)!).filter((d) => !on(d)),
    scopes: (f.scopes ?? []).filter((s) => !granted.has(s)),
  }
}

/** What turning `f` off takes with it: features that require it (they go off too) and ones it affects. */
export function turnOffPlan(f: Feature, on: (f: Feature) => boolean, all = FEATURES) {
  return {
    dependents: all.filter((x) => x.requires?.includes(f.id) && on(x)),
    affected: (f.affects ?? []).map((id) => all.find((x) => x.id === id)!).filter(on),
  }
}

/**
 * Pages of built features whose module is listed as disabled, and of a page set that works with others' modules
 * (`openWith`) once all of them are: the tabs and sub-tabs hide them. A module not listed (not loaded yet, or the
 * load failed) hides nothing.
 */
export function hiddenPages(modules: Schemas['ModuleState'][], all = FEATURES, unused: Service[] = []): Set<string> {
  const off = new Set(modules.filter((m) => !m.enabled).map((m) => m.id))
  const closed = (f: Feature) =>
    unusedBy(f, unused).length > 0 || (f.module ? off.has(f.module) : !!f.openWith?.every((m) => off.has(m)))
  return new Set(all.filter(closed).flatMap((f) => f.pages))
}

// The module states shared by the app bar and settings; settings hands over each list it loads.
const modules = shallowRef<Schemas['ModuleState'][]>()
let loading: Promise<void> | undefined

// Reads can answer out of order: an answer applies unless a newer one (or a list handed over) already did. A newer
// read that fails never drops an older one that worked.
let reads = 0
let applied = 0

/** Settings passes the module states it just loaded, so the tabs follow a switch at once. */
export function shareModules(list: Schemas['ModuleState'][]) {
  applied = ++reads
  modules.value = list
}

export async function reloadModules() {
  const mine = ++reads
  const list = await api(client.GET('/api/admin/modules'))
  if (mine > applied) {
    applied = mine
    modules.value = list
  }
}

// A switch flipped in another window: read them again when this one comes back to the front.
let following = false
function followOtherWindows() {
  if (following || typeof window === 'undefined') return
  following = true
  window.addEventListener('focus', () => void reloadModules().catch(() => {}))
}

/** Waits for the first load of the shared module states (a failed load leaves every page shown). */
export async function modulesLoaded() {
  useModules()
  await loading
}

/** The shared module states, loaded on first use (a failed load leaves every page shown). */
export function useModules() {
  followOtherWindows()
  loading ??= reloadModules().catch(() => {
    loading = undefined
  })
  const services = useServices()
  return { modules: computed(() => modules.value), hidden: computed(() => hiddenPages(modules.value ?? [], FEATURES, services.unused)) }
}

export type Service = Schemas['ExternalService']
/** The features that cannot work without each service (built or not); the pages and the feature list warn by it. */
export const SERVICE_NEEDS: Record<Service, string[]> = {
  twitch: ['streamInfo', 'songs', 'chat', 'chatFilter', 'bot', 'alerts', 'polls', 'rewards', 'redemption', 'checkin', 'viewers', 'roles', 'leaderboard', 'credits', 'shoutouts', 'raids', 'marathon', 'goals'],
  obs: ['scenes', 'mixer', 'music', 'obsSources', 'micAvatar'],
}
export const servicesOf = (featureId: string) => (Object.keys(SERVICE_NEEDS) as Service[]).filter((s) => SERVICE_NEEDS[s].includes(featureId))
/** The feature a page belongs to. */
export const featureOfPage = (path: string) => FEATURES.find((f) => f.pages.includes(path))

/**
 * The turned-off feature whose page `path` is (the matched route's path, so letter case and a trailing slash do not
 * matter): the page shows that it is off in its place, at its own address; undefined while it can open.
 */
export function closedFeature(path: string, hidden: Set<string>): Feature | undefined {
  return hidden.has(path) ? featureOfPage(path) : undefined
}

/**
 * The unused services a feature cannot do without: needed by the feature itself or by a feature it requires (練唱台
 * needs 點歌, which needs Twitch). Such a feature is off, locked, and its pages and tiles are hidden.
 */
export function unusedBy(f: Feature, unused: Service[], all = FEATURES, seen = new Set<string>()): Service[] {
  if (!unused.length || seen.has(f.id)) return []
  seen.add(f.id)
  const own = unused.filter((s) => SERVICE_NEEDS[s].includes(f.id))
  const via = (f.requires ?? []).flatMap((id) => {
    const d = all.find((x) => x.id === id)
    return d ? unusedBy(d, unused, all, seen) : []
  })
  return [...new Set([...own, ...via])]
}
