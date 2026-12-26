import { onBeforeUnmount, shallowRef, watch } from 'vue'
import { type Schemas, api, client } from '../../../src/admin/api'
import type { useDrawer } from '../../../src/admin/drawer'
import type { FeedItem } from '../../../src/admin/feed'
import { latestOnly } from '../../../src/admin/latest'
import { managedKey } from '../../../src/admin/pendingCounts'
import { RECENT, type RedemptionRecord, noFilters, redemptionQuery } from '../../../src/admin/redemptions'

const NEW_VIEWERS_MS = 60_000

/**
 * What the home page reads for its tiles and drawers: the latest and the waiting redemptions, today's check-ins, the sound
 * library, the music playlists, this stream's feed, who it has to thank and today's new viewers. The page reloads them from its live messages; a drawer
 * opening reloads its own. `onError` reports a failed playlist read in the open drawer.
 */
export function useHomeData(drawer: ReturnType<typeof useDrawer>, onError: (e: unknown) => void) {
  // The latest records, for the redemption tile and drawer; reloaded on every change and reconnect.
  const recent = shallowRef<{ state: 'loading' | 'failed' } | { state: 'ready'; items: RedemptionRecord[] }>({
    state: 'loading',
  })
  let recentRequest = 0
  async function loadRecent() {
    const mine = ++recentRequest
    try {
      const page = await api(client.GET('/api/admin/redemptions', { params: { query: redemptionQuery(noFilters(), 0, RECENT) } }))
      if (mine === recentRequest) recent.value = { state: 'ready', items: page.items }
    } catch {
      if (mine === recentRequest) recent.value = { state: 'failed' }
    }
  }
  // Names the reward whose redemptions request a song; a read that fails names none.
  const songRules = shallowRef<Schemas['SongRulesBody']>()
  const loadExtras = () => {
    void api(client.GET('/api/admin/song-rules')).then((rules) => (songRules.value = rules), () => {})
    // The music tile names the playlist.
    void loadPlaylists()
  }
  // The waiting redemptions of the toolkit's rewards (all while those are unknown), newest first, with how many there
  // are, for 還沒處理的兌換; reloaded with `recent`.
  const unfulfilled = shallowRef<{ state: 'loading' | 'failed' } | { state: 'ready'; items: RedemptionRecord[]; total: number }>({
    state: 'loading',
  })
  let unfulfilledRequest = 0
  async function loadUnfulfilled() {
    const mine = ++unfulfilledRequest
    try {
      const query = { ...redemptionQuery({ ...noFilters(), status: 'unfulfilled' }, 0, RECENT), managed: true }
      const { items, total } = await api(client.GET('/api/admin/redemptions', { params: { query } }))
      if (mine === unfulfilledRequest) unfulfilled.value = { state: 'ready', items, total }
    } catch {
      if (mine === unfulfilledRequest) unfulfilled.value = { state: 'failed' }
    }
  }
  // Which rewards are the toolkit's changed (account, scopes, a reward deleted): the waiting ones are others now.
  watch(managedKey, () => void loadUnfulfilled())
  // Today's check-ins, for the check-in tile and drawer; reloaded on every check-in and reconnect.
  const checkinToday = shallowRef<{ state: 'loading' | 'failed' } | { state: 'ready'; today: Schemas['CheckinToday'] }>({
    state: 'loading',
  })
  let checkinRequest = 0
  async function loadCheckinToday() {
    const mine = ++checkinRequest
    try {
      const today = await api(client.GET('/api/admin/checkin/today'))
      if (mine === checkinRequest) checkinToday.value = { state: 'ready', today }
    } catch {
      if (mine === checkinRequest) checkinToday.value = { state: 'failed' }
    }
  }
  // The sound library, for the sound tile and drawer; reloaded when the drawer opens.
  const sounds = shallowRef<{ state: 'loading' | 'failed' } | { state: 'ready'; items: Schemas['Sound'][] }>({
    state: 'loading',
  })
  let soundsRequest = 0
  async function loadSounds() {
    const mine = ++soundsRequest
    try {
      const { sounds: items } = await api(client.GET('/api/admin/sounds'))
      if (mine === soundsRequest) sounds.value = { state: 'ready', items }
    } catch {
      if (mine === soundsRequest) sounds.value = { state: 'failed' }
    }
  }
  watch(drawer.current, (id) => id === 'sound' && void loadSounds())
  // The playlists and the scenes that play them, for the music drawer; reloaded when it opens.
  const playlists = shallowRef<Schemas['MusicPlaylist'][]>([])
  const musicRules = shallowRef<Schemas['SceneRuleBody'][]>([])
  let playlistsRequest = 0
  async function loadPlaylists() {
    const mine = ++playlistsRequest
    try {
      const page = await api(client.GET('/api/admin/music'))
      if (mine !== playlistsRequest) return
      playlists.value = page.playlists
      musicRules.value = page.scene_rules
    } catch (e) {
      if (mine === playlistsRequest) onError(e)
    }
  }
  watch(drawer.current, (id) => id === 'bgm' && void loadPlaylists())
  // This stream's alerts, redemptions and check-ins with what became of them; reloaded (at most once a second) when
  // a live message may have changed them.
  const feed = shallowRef<{ state: 'loading' | 'failed' } | { state: 'ready'; items: FeedItem[] }>({ state: 'loading' })
  let feedTimer: ReturnType<typeof setTimeout> | undefined
  let feedRequest = 0
  async function loadFeed() {
    feedTimer = undefined
    const mine = ++feedRequest
    try {
      const items = await api(client.GET('/api/admin/feed'))
      if (mine === feedRequest) feed.value = { state: 'ready', items }
    } catch {
      if (mine === feedRequest) feed.value = { state: 'failed' }
    }
  }
  // Who the latest stream has to thank (`null` before the first stream), for the credits tile and drawer; read when
  // home opens, again (at most once a second) when a live message may have changed it, and when the drawer opens.
  const credits = shallowRef<{ state: 'loading' | 'failed' } | { state: 'ready'; credits: Schemas['Credits'] | null }>({
    state: 'loading',
  })
  let creditsRequest = 0
  async function loadCredits() {
    const mine = ++creditsRequest
    try {
      const list = await api(client.GET('/api/admin/credits'))
      if (mine === creditsRequest) credits.value = { state: 'ready', credits: list }
    } catch {
      if (mine === creditsRequest) credits.value = { state: 'failed' }
    }
  }
  watch(drawer.current, (id) => id === 'credits' && void loadCredits())
  // Viewers first seen today (this computer's date), for the viewers tile and drawer. Nothing tells of a new viewer:
  // read when the drawer opens and every minute, which also starts a new day.
  // shortcut: the day's latest 200 (the API's largest page); page through them if a raid ever brings more.
  const newViewers = shallowRef<{ state: 'loading' | 'failed' } | { state: 'ready'; items: Schemas['ViewerListItem'][]; today: number; total: number }>({
    state: 'loading',
  })
  const loadNewViewers = latestOnly(
    () => {
      const midnight = new Date()
      midnight.setHours(0, 0, 0, 0)
      return api(client.GET('/api/admin/viewers', { params: { query: { sort: 'first_seen', new_since: midnight.toISOString(), limit: 200 } } }))
    },
    ({ items, matching, total }) => (newViewers.value = { state: 'ready', items, today: matching, total }),
    () => (newViewers.value = { state: 'failed' }),
  )
  watch(drawer.current, (id) => id === 'viewers' && void loadNewViewers())
  const viewersTimer = setInterval(() => document.hidden || void loadNewViewers(), NEW_VIEWERS_MS)
  let creditsTimer: ReturnType<typeof setTimeout> | undefined
  const reloadCreditsSoon = () =>
    (creditsTimer ??= setTimeout(() => {
      creditsTimer = undefined
      void loadCredits()
    }, 1000))
  const reloadFeedSoon = () => (feedTimer ??= setTimeout(() => void loadFeed(), 1000))
  onBeforeUnmount(() => {
    clearTimeout(feedTimer)
    clearTimeout(creditsTimer)
    clearInterval(viewersTimer)
  })
  return {
    songRules,
    loadExtras, recent, loadRecent, unfulfilled, loadUnfulfilled, checkinToday, loadCheckinToday, sounds, loadSounds, playlists, musicRules, feed, reloadFeedSoon, credits, loadCredits, reloadCreditsSoon, newViewers, loadNewViewers }
}
