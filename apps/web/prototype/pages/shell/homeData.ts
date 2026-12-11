import { onBeforeUnmount, shallowRef, watch } from 'vue'
import { type Schemas, api, client } from '../../../src/admin/api'
import type { HomeExtras } from './homeLines'
import type { useDrawer } from '../../../src/admin/drawer'
import type { FeedItem } from '../../../src/admin/feed'
import { managedKey } from '../../../src/admin/pendingCounts'
import { RECENT, type RedemptionRecord, noFilters, redemptionQuery } from '../../../src/admin/redemptions'

/**
 * What the home page reads for its tiles and drawers: the latest and the waiting redemptions, today's check-ins, the sound
 * library, the music playlists, this stream's feed and who it has to thank. The page reloads them from its live messages; a drawer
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
  // What the song, bot, reward and shoutout tiles count. A read that fails leaves that tile on its plain line.
  const extras = shallowRef<HomeExtras>({})
  const read = <K extends keyof HomeExtras>(key: K, from: Promise<NonNullable<HomeExtras[K]>>) =>
    from.then((value) => (extras.value = { ...extras.value, [key]: value }), () => {})
  const loadExtras = () => {
    void read('songs', api(client.GET('/api/admin/song-requests')))
    void read('commands', api(client.GET('/api/admin/bot/commands')))
    void read('timers', api(client.GET('/api/admin/bot/timers')))
    void read('rewards', api(client.GET('/api/admin/rewards')))
    void read('shoutouts', api(client.GET('/api/admin/shoutouts')))
    void read('songRules', api(client.GET('/api/admin/song-rules')))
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
  // The playlists for the music drawer; reloaded when it opens.
  const playlists = shallowRef<Schemas['MusicPlaylist'][]>([])
  let playlistsRequest = 0
  async function loadPlaylists() {
    const mine = ++playlistsRequest
    try {
      const page = await api(client.GET('/api/admin/music'))
      if (mine === playlistsRequest) playlists.value = page.playlists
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
  })
  return {
    extras,
    loadExtras, recent, loadRecent, unfulfilled, loadUnfulfilled, checkinToday, loadCheckinToday, sounds, loadSounds, playlists, feed, reloadFeedSoon, credits, loadCredits, reloadCreditsSoon }
}
