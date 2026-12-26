import { useToast } from 'openvue/usetoast'
import { type ComputedRef, computed, onScopeDispose, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { WS_RETRY_MS } from '../overlay/socket'
import { ApiError, type Schemas, api, client } from './api'
import { useModules } from './features'
import { latestOnly } from './latest'
import { useLiveEvents } from './liveState'
import type { Check } from './preStream'
import { useSingingBooth } from './singingBooth'
import { errorToast, successToast } from './toasts'
import { useModes } from './useModes'

/**
 * The pre-stream checks for what only some streams use: the mode in use, the reward that requests songs, the song list
 * and the break card's countdown; and a title left as the last stream had it (`lastTitle`). Each reads its own data, and one that cannot be read leaves out its line alone. Call
 * it in a component's setup, only where the checks show: it reads the singing booth every few seconds. `onOpened` runs
 * once a check has opened the paused reward.
 */
export function useExtraChecks(onOpened?: () => void, lastTitle?: () => string | null | undefined): ComputedRef<Check[]> {
  const { t } = useI18n()
  const toast = useToast()
  const { modules, hidden } = useModules()
  const uses = (page: string) => !!modules.value && !hidden.value.has(page)

  // After a failed read the modes are the old ones, and so may be the one in use.
  const { modes, active, failed, live } = useModes()
  const mode = computed(() => (uses('/modes') && !failed.value ? modes.value.find((m) => m.id === active.value) : undefined))

  const songs = shallowRef<number>()
  const loadSongs = latestOnly(
    async () => (uses('/songs') ? (await api(client.GET('/api/admin/song-list'))).songs.length : undefined),
    (n) => (songs.value = n),
    () => (songs.value = undefined),
  )
  // The reward viewers request a song with (點歌規則), once one is set and Twitch lets the app change it.
  const reward = shallowRef<Schemas['ChannelReward']>()
  const loadReward = latestOnly(
    async () => {
      if (!uses('/songs') || !uses('/rewards')) return undefined
      const id = (await api(client.GET('/api/admin/song-rules'))).rules.reward_id
      return id ? (await api(client.GET('/api/admin/rewards'))).find((r) => r.id === id && r.manageable) : undefined
    },
    (r) => (reward.value = r),
    () => (reward.value = undefined),
  )
  // The title set on Twitch now, read only when there is a last one to compare it with.
  const title = shallowRef<string>()
  const loadTitle = latestOnly(
    async () => (uses('/stream-info') && lastTitle?.() ? (await api(client.GET('/api/admin/stream-info'))).title : undefined),
    (now) => (title.value = now),
    () => (title.value = undefined),
  )
  watch([() => uses('/stream-info'), () => lastTitle?.()], () => void loadTitle(), { immediate: true })
  const load = () => {
    void loadSongs()
    void loadReward()
  }
  watch([() => uses('/songs'), () => uses('/rewards')], load, { immediate: true })
  // Nothing says that a reward was paused or the title changed elsewhere (Twitch's dashboard, say): read them again on
  // coming back here.
  const reload = () => {
    load()
    void loadTitle()
  }
  window.addEventListener('focus', reload)
  onScopeDispose(() => window.removeEventListener('focus', reload))

  const booth = useSingingBooth()
  const singing = ref(false)
  useLiveEvents(WS_RETRY_MS, (msg) => {
    if (msg.type === 'snapshot') singing.value = !!msg.payload['songs.queue'].at(-1)?.payload.singing
    if (msg.type === 'songs.queue') singing.value = !!msg.payload.singing
    if (msg.type === 'songs.changed') void booth.refresh()
    // A mode can pause and open rewards, and set the title.
    if (msg.type === 'modes.changed') {
      void loadReward()
      void loadTitle()
    }
  })
  // The accompaniments of the songs still to sing: the one being sung comes first.
  const waiting = computed(() => (booth.connected.value ? booth.overview.value!.requests.slice(singing.value ? 1 : 0) : []))

  let opening = false
  async function open(r: Schemas['ChannelReward']) {
    if (opening) return
    opening = true
    try {
      await api(client.PATCH('/api/admin/rewards/{id}', { params: { path: { id: r.id } }, body: { is_paused: false } }))
      toast.add(successToast(t('stage.checks.opened', { title: r.title })))
      await loadReward()
      onOpened?.()
    } catch (e) {
      toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
    } finally {
      opening = false
    }
  }

  return computed(() => {
    const checks: Check[] = []
    const m = mode.value
    if (m) checks.push({ id: 'mode', ok: true, fix: '/modes', text: t('stage.checks.mode', { name: m.name, scene: m.scene }) })
    const r = reward.value
    if (r?.is_enabled && r.is_paused)
      checks.push({
        id: 'songReward',
        ok: false,
        warn: true,
        fix: '/rewards',
        text: t('stage.checks.songReward', { title: r.title }),
        action: { label: t('stage.checks.open'), run: () => open(r) },
      })
    const queued = waiting.value.length
    if (title.value && title.value === lastTitle?.())
      checks.push({ id: 'title', ok: false, warn: true, fix: '/stream-info', fixLabel: t('stage.checks.titleFix'), text: t('stage.checks.title', { title: title.value }) })
    const ready = waiting.value.filter((q) => q.state === 'ready').length
    if (songs.value !== undefined)
      checks.push({
        id: 'songList',
        ok: ready === queued,
        warn: true,
        fix: '/singing-booth',
        fixLabel: t('stage.checks.toBooth'),
        text: t(queued ? 'stage.checks.songBooth' : 'stage.checks.songList', { n: songs.value, ready, queued }),
      })
    const card = live.value.breakCard
    if (uses('/screen-tools') && card?.mode === 'until' && card.untilTime)
      checks.push({ id: 'break', ok: true, fix: '/screen-tools', text: t('stage.checks.break', { until: card.untilTime }) })
    return checks
  })
}
