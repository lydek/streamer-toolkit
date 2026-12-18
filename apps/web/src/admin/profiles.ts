// 設定檔: the list, switching and what the last switch changed. Shared by 設定 › 設定檔 and 快速鍵's title.
import { reactive, shallowReadonly } from 'vue'
import { ApiError, type Schemas, api, client } from './api'
import { FEATURES, type Feature, reloadModules, unusedBy } from './features'
import { setServices } from './services'
import { TILES, arrangedTiles, stageDefaults } from './tiles'
import { formatList } from '../format'

export type Profile = Schemas['ProfileView']
type Translate = (key: string, named?: Record<string, unknown>) => string

/** What a profile switches on and off: one feature per module. */
export const SWITCHED = FEATURES.filter((f, i) => f.module && FEATURES.findIndex((x) => x.module === f.module) === i)
export const isEnabled = (p: Profile, f: Feature) => !p.disabled_modules.includes(f.module!)

/** The tiles of the three homes, as each would show them. */
export const tileIds = (p: Profile) =>
  ([[p.home_tiles_before, 'before'], [p.home_tiles, 'live'], [p.home_tiles_after, 'after']] as const).map(([saved, stage]) =>
    arrangedTiles(saved ?? null, TILES, stageDefaults(stage)).map((t) => t.id),
  )

/** What a profile holds besides the switches, compared by content, not by what the table shows. */
export const PARTS = [
  {
    key: 'tiles',
    value: (p: Profile, t: Translate) => t('profiles.tilesCount', { n: tileIds(p).flat().length }),
    content: (p: Profile) => JSON.stringify(tileIds(p)),
  },
  {
    key: 'keys',
    value: (p: Profile, t: Translate) => t('profiles.keysCount', { n: p.hotkeys.length }),
    content: (p: Profile) => JSON.stringify(p.hotkeys.map((h) => [h.combo, h.action]).sort()),
  },
  {
    key: 'music',
    value: (p: Profile, t: Translate) => formatList(p.bgm_scene_rules.map((r) => r.name)) || t('profiles.musicNone'),
    // Rule order is their priority, so it counts; their IDs do not.
    content: (p: Profile) => JSON.stringify(p.bgm_scene_rules.map((r) => ({ ...r, id: '' }))),
  },
] as const

interface Done {
  name: string
  on: Feature[]
  off: Feature[]
  parts: (typeof PARTS)[number]['key'][]
  held: Feature[]
  /** Scene rules disabled because their playlist was deleted. */
  unlinked: string[]
}

const state = reactive({
  /** `undefined` until the first load. */
  list: undefined as Profile[] | undefined,
  /** What the last switch did, shown with 復原 until closed. */
  done: undefined as Done | undefined,
  previous: '',
  busy: false,
  /** Counts the switches; a page that cached something a profile holds reads it again. */
  switches: 0,
})

export const useProfiles = () => shallowReadonly(state)
export const activeName = () => state.list?.find((p) => p.active)?.name ?? ''
export const dismissDone = () => (state.done = undefined)

// Counts the changes: a list asked for before the latest one is out of date.
let version = 0

export async function loadProfiles() {
  const read = version
  const list = await api(client.GET('/api/admin/profiles'))
  if (read === version) state.list = list
}

/** Sends a change that answers with the list; an answer overtaken by another change is read again. */
async function changed<T>(send: () => Promise<T>, list: (done: T) => Profile[]) {
  const mine = ++version
  const done = await send()
  const latest = mine === version
  // Also drops the reads sent while this was on its way.
  version++
  if (latest) state.list = list(done)
  else await loadProfiles().catch(() => {})
  return done
}

// Writes of what a profile holds that are not answered yet. A switch waits for them: the Host would
// put one that arrives afterwards into the profile switched to.
let writing: Promise<unknown> = Promise.resolve()
export const beforeSwitch = (write: Promise<unknown>) => {
  writing = Promise.allSettled([writing, write])
}

/**
 * Runs a change to what a profile holds, a batch as a whole: a switch waits for it, and none starts during one, when
 * what it was made from is the profile being left.
 */
export function profileWrite<T>(write: () => Promise<T>): Promise<T> {
  if (state.busy) return Promise.reject(new ApiError('profiles.switching'))
  const sent = write()
  beforeSwitch(sent)
  return sent
}

export async function createProfile(name: string) {
  await changed(() => api(client.POST('/api/admin/profiles', { body: { name } })), (list) => list)
}

export async function renameProfile(from: string, name: string) {
  await changed(() => api(client.PUT('/api/admin/profiles/{name}', { params: { path: { name: from } }, body: { name } })), (list) => list)
  dismissDone()
}

export async function deleteProfile(name: string) {
  await changed(() => api(client.DELETE('/api/admin/profiles/{name}', { params: { path: { name } } })), (list) => list)
  dismissDone()
}

export async function switchProfile(name: string) {
  if (state.busy) return
  state.busy = true
  try {
    await writing
    // Read now: a switch sent without the saved choice would turn on what an unused service keeps off.
    const unused = (await api(client.GET('/api/admin/services')))?.unused ?? []
    const blocked = SWITCHED.flatMap((f) => unusedBy(f, unused).slice(0, 1).map((service) => ({ id: f.module!, service })))
    const done = await changed(
      () => api(client.POST('/api/admin/profile-switch', { body: { name, blocked } })),
      (switched) => switched.profiles,
    )
    const from = done.profiles.find((p) => p.name === done.previous)
    const to = done.profiles.find((p) => p.name === name)
    if (from && to && done.previous !== name) {
      const usable = SWITCHED.filter((f) => !unusedBy(f, unused).length)
      state.done = {
        name,
        on: usable.filter((f) => !isEnabled(from, f) && isEnabled(to, f)),
        off: usable.filter((f) => isEnabled(from, f) && !isEnabled(to, f)),
        parts: PARTS.filter((part) => part.content(from) !== part.content(to)).map((part) => part.key),
        held: SWITCHED.filter((f) => done.held.includes(f.module!)),
        unlinked: done.unlinked,
      }
    }
    // Naming the profile already in use changes nothing, 復原's target included.
    if (done.previous !== name) {
      state.previous = done.previous
      state.switches++
    }
    // The switch is done; these only bring the app bar and the feature list up to date.
    await Promise.all([
      reloadModules(),
      api(client.GET('/api/admin/services')).then((saved) => saved && setServices(saved)),
    ]).catch(() => {})
  } finally {
    state.busy = false
  }
}

export async function undoSwitch() {
  await switchProfile(state.previous)
  dismissDone()
}

/** 「已切換到「唱歌台」：開啟點歌；首頁磚也換了。」 */
export function summary(done: Done, t: Translate) {
  const names = (list: Feature[]) => list.map((f) => t(`features.${f.id}.name`))
  const features = formatList([
    ...names(done.on).map((name) => t('profiles.turnedOn', { name })),
    ...names(done.off).map((name) => t('profiles.turnedOff', { name })),
  ])
  const parts = formatList(done.parts.map((key) => t(`profiles.${key}`)))
  const rest = parts ? t(features ? 'profiles.alsoChanged' : 'profiles.changed', { what: parts }) : ''
  const what = [features, rest].filter(Boolean).join(t('app.clauseSeparator')) || t('profiles.sameContent')
  const held = done.held.length ? t('profiles.held', { names: formatList(names(done.held)) }) : ''
  const unlinked = done.unlinked.length ? t('profiles.unlinked', { names: formatList(done.unlinked) }) : ''
  return t('profiles.switched', { name: done.name, what }) + held + unlinked
}
