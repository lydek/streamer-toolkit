import { onScopeDispose, ref, shallowReactive, watch } from 'vue'
import { WS_RETRY_MS } from '../overlay/socket'
import { type Schemas, api, client } from './api'
import { useModules } from './features'
import { latestOnly } from './latest'
import { useLiveEvents } from './liveState'
import { managedKey } from './pendingCounts'

/**
 * What the 點歌, 指令, 獎勵 and 推薦頻道 tiles count. A list is missing until it is read, while it cannot be read (e.g. a
 * channel without channel points) and while its module is off: its tile then says what it is for.
 */
export interface HomeLists {
  songs?: Schemas['RequestBoard']
  commands?: Schemas['BotCommandView'][]
  timers?: Schemas['BotTimerView'][]
  rewards?: Schemas['ChannelReward'][]
  /** This stream's, or the last one's until the next starts. */
  shoutouts?: Schemas['ShoutoutInfo'][]
}

// The next timed message gets closer and then goes out, and nothing tells: read the timers this often while live.
const TIMERS_MS = 30_000

/** Reads those lists, again when a live message may have changed one. Call it in a component's setup. */
export function useHomeLists() {
  const { modules } = useModules()
  const uses = (module: string) => !!modules.value?.some((m) => m.id === module && m.enabled)
  const lists = shallowReactive<HomeLists>({})

  function reader<K extends keyof HomeLists>(key: K, module: string, read: () => Promise<HomeLists[K]>) {
    const load = latestOnly(
      async () => (uses(module) ? await read() : undefined),
      (list) => (lists[key] = list),
      () => (lists[key] = undefined),
    )
    watch(() => uses(module), () => void load(), { immediate: true })
    return () => void load()
  }
  const loadSongs = reader('songs', 'songs', () => api(client.GET('/api/admin/song-requests')))
  reader('commands', 'bot', () => api(client.GET('/api/admin/bot/commands')))
  const loadTimers = reader('timers', 'bot', () => api(client.GET('/api/admin/bot/timers')))
  const loadRewards = reader('rewards', 'rewards', () => api(client.GET('/api/admin/rewards')))
  const loadShoutouts = reader('shoutouts', 'clips', () => api(client.GET('/api/admin/shoutouts')))

  // Song requests waiting for review. A failed read takes the tile's count away, not the line that asks to review them.
  const songReviews = ref(0)
  watch([() => uses('songs'), () => lists.songs], ([on, board]) => {
    if (!on) songReviews.value = 0
    else if (board) songReviews.value = board.reviews.length
  })

  const live = useLiveEvents(WS_RETRY_MS, ({ type }) => {
    if (type === 'songs.changed' || type === 'snapshot') loadSongs()
    // A stream's start begins a new list of shoutouts, and starts the timers.
    if (type === 'clips.shoutouts' || type === 'stream.status' || type === 'snapshot') loadShoutouts()
    if (type === 'stream.status' || type === 'snapshot') loadTimers()
    // A mode can pause and open rewards.
    if (type === 'modes.changed') loadRewards()
  })
  const timer = window.setInterval(() => live.value.stream?.state === 'live' && loadTimers(), TIMERS_MS)
  // Another account has other rewards. Nothing says that one was paused elsewhere (Twitch's dashboard, say): read them
  // again on coming back here.
  watch(managedKey, loadRewards)
  window.addEventListener('focus', loadRewards)
  onScopeDispose(() => {
    window.clearInterval(timer)
    window.removeEventListener('focus', loadRewards)
  })

  return { lists, songReviews, loadTimers, loadRewards }
}
