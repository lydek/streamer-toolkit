import { computed, shallowRef } from 'vue'
import limits from '../api/limits.json'
import { type Schemas, api, client } from './api'
import type { LoggedChat } from './chatLog'

export type ChatDisplay = Schemas['ChatDisplay']

export const DEFAULT_DISPLAY: ChatDisplay = { style: 'standard', avatars: true, badges: true, time: true, events: true, textSize: 100 }
/** The text size slider, in percent. */
export const TEXT_SIZE_RANGE = { min: limits.chatDisplay.textSizeMin, max: limits.chatDisplay.textSizeMax, step: limits.chatDisplay.textSizeStep }
const { min, max, step } = TEXT_SIZE_RANGE
// A size saved under the earlier 80-150 range shows as the nearest one now allowed, and is saved that way.
const fit = (d: ChatDisplay): ChatDisplay => ({ ...d, textSize: Math.min(max, Math.max(min, Math.round(d.textSize / step) * step)) })

/** How the admin UI shows chat; shared by the chat log page and the docked panel, loaded once. */
const display = shallowRef<ChatDisplay>(DEFAULT_DISPLAY)
export const chatDisplay = computed(() => display.value)
let displayLoaded: Promise<void> | undefined
export function loadChatDisplay(): Promise<void> {
  displayLoaded ??= api(client.GET('/api/admin/chat-display'))
    .then((initial) => {
      if (initial && !revision) {
        saved = fit(initial)
        display.value = saved
      }
    })
    .catch((error) => {
      displayLoaded = undefined
      throw error
    })
  return displayLoaded
}

let saved = display.value
let write = Promise.resolve()
let revision = 0

export async function saveChatDisplay(change: Partial<ChatDisplay>): Promise<void> {
  await loadChatDisplay()
  const next = { ...display.value, ...change }
  const version = ++revision
  display.value = next
  const request = write.then(async () => {
    await api(client.PUT('/api/admin/chat-display', { body: next }))
    saved = next
  })
  write = request.catch(() => {})
  try {
    await request
  } catch (error) {
    if (revision === version) display.value = saved
    throw error
  }
}

const badges = shallowRef(new Map<string, Schemas['BadgeImage']>())
export const badgeImages = computed<ReadonlyMap<string, Schemas['BadgeImage']>>(() => badges.value)
let owner: string | undefined
let badgeRequest = 0
/** Reads of the badge list for one account before it gives up until the account changes. */
const BADGE_TRIES = 5
const BADGE_RETRY_MS = 30_000
export function loadBadges(id?: string) {
  if (id === owner) return
  owner = id
  const version = ++badgeRequest
  badges.value = new Map()
  if (!id) return
  let tries = 0
  async function fetchBadges() {
    if (version !== badgeRequest) return
    tries++
    const list = await api(client.GET('/api/admin/chat/badges')).catch(() => [])
    if (version !== badgeRequest) return
    if (list.length) {
      badges.value = new Map(list.map((b) => [`${b.setId}/${b.id}`, b]))
    } else if (tries < BADGE_TRIES) {
      setTimeout(fetchBadges, BADGE_RETRY_MS)
    }
  }
  void fetchBadges()
}

/**
 * Avatars by Twitch user ID, asked for in batches as messages show up. The Host looks a new viewer's avatar up in
 * the background, so one not found yet is asked again a little later, up to three times.
 */
const avatarMap = shallowRef(new Map<string, string>())
export const avatars = computed<ReadonlyMap<string, string>>(() => avatarMap.value)
const asked = new Set<string>()
const tries = new Map<string, number>()
// Waits before the 1st, 2nd and 3rd retry of an avatar not found yet: the Host looks a new viewer's up in the background
// right after recording them, so the first ask usually misses by a second or two.
const RETRY_MS = [2_000, 8_000, 30_000]
let wanted = new Set<string>()
let timer: ReturnType<typeof setTimeout> | undefined
const BATCH = 200
// More viewers than one view shows (a past period holds up to 5000 messages), so the cap never drops avatars still on
// screen in a loop. The oldest asked go first; a dropped viewer is asked again when their chat shows up.
export const AVATAR_LIMIT = 10_000

/** Drops the oldest entries (insertion order) until at most `limit` are left; returns the keys dropped. */
export function trimOldest<K>(items: Map<K, unknown> | Set<K>, limit: number): K[] {
  const dropped: K[] = []
  for (const key of items.keys()) {
    if (items.size <= limit) break
    items.delete(key)
    dropped.push(key)
  }
  return dropped
}

export function wantAvatars(messages: LoggedChat[]) {
  for (const m of messages) {
    const id = m.payload.userId
    if (/^\d+$/.test(id) && !asked.has(id)) wanted.add(id)
  }
  scheduleAvatars()
}

function scheduleAvatars() {
  if (!wanted.size || timer) return
  timer = setTimeout(() => {
    timer = undefined
    const ids = [...wanted].slice(0, BATCH)
    wanted = new Set([...wanted].slice(BATCH))
    for (const id of ids) asked.add(id)
    // A failed request counts as one try for every ID in it, so a page left open still retries.
    void api(client.GET('/api/admin/viewers/avatars', { params: { query: { ids: ids.join(',') } } }))
      .catch(() => ({}) as Record<string, string>)
      .then((found) => {
        // IDs another reply dropped while this one was on its way stay dropped, so the cap holds.
        const kept = ids.filter((id) => asked.has(id))
        const got = kept.filter((id) => id in found)
        let next = got.length ? new Map([...avatarMap.value, ...got.map((id) => [id, found[id]] as const)]) : undefined
        for (const id of kept.filter((id) => !(id in found))) {
          const n = (tries.get(id) ?? 0) + 1
          tries.set(id, n)
          if (n <= RETRY_MS.length) setTimeout(() => { wanted.add(id); scheduleAvatars() }, RETRY_MS[n - 1])
        }
        for (const id of trimOldest(asked, AVATAR_LIMIT)) {
          tries.delete(id)
          next ??= new Map(avatarMap.value)
          next.delete(id)
        }
        if (next) avatarMap.value = next
      })
    scheduleAvatars()
  }, 300)
}

/** The other channels in a shared chat, from the messages that came from them; latest first. */
export function sharedChannels(messages: LoggedChat[]): string[] {
  const names: string[] = []
  for (let i = messages.length - 1; i >= 0; i--) {
    const from = messages[i].payload.sharedFrom
    if (from && !names.includes(from.userName)) names.push(from.userName)
  }
  return names
}

/** Test-only: sets what readers show, without a request; whatever is left out goes back to its default. */
export function seedChatState(state: { display?: ChatDisplay; badges?: Map<string, Schemas['BadgeImage']>; avatars?: Map<string, string> } = {}) {
  display.value = state.display ?? DEFAULT_DISPLAY
  badges.value = state.badges ?? new Map()
  avatarMap.value = state.avatars ?? new Map()
}
