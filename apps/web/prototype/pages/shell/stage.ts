import { computed, onScopeDispose, ref, shallowRef, watch } from 'vue'
import { errorMessage, i18n } from '../../../src/i18n'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import { type LiveState } from '../../../src/admin/liveState'
import { type Check, type Stage, preStreamChecks, sessionRange, streamStage } from './preStream'
import { errorToast, successToast } from '../../../src/admin/toasts'
import { modes } from '../modes/modes'
import { botAccount } from './botAccount'
import { DEMO_ENDED, LAST_TITLE, SONGS_SUNG, SONG_LIST, STANDBY_UNTIL } from './demo'
import { useToast } from 'openvue/usetoast'
import { clockText } from '../../../src/clock'
import { twitchOverview } from '../../../src/admin/status'
import { useServices } from '../../../src/admin/services'
import { exportRecord } from '../../../src/admin/streamRecord'

export const STAGES: Stage[] = ['before', 'live', 'after']
// Follows, subs and the rest arrive between status events; read them again this often while live.
const REFRESH_MS = 30_000

/**
 * The stream stage on home, shared by its blocks (開播前檢查, 本場直播, 本場摘要): before, live or after, following
 * Twitch; picking another stage holds until the next change from Twitch. Call it in a component's setup: its timers
 * stop with that component.
 */
export function useStage(source: { live: () => LiveState; modules: () => Schemas['ModuleState'][] | undefined }) {
  const { t } = i18n.global
  const summary = shallowRef<Schemas['StreamSummary'] | null>()
  const failed = ref('')
  // Only the latest read lands, so an older answer arriving late never replaces a newer one.
  let request = 0
  async function load() {
    const mine = ++request
    try {
      const s = await api(client.GET('/api/admin/stream/summary'))
      if (mine !== request) return
      summary.value = s
      failed.value = ''
    } catch (e) {
      if (mine === request) failed.value = e instanceof ApiError ? errorMessage(e.code) : String(e)
    }
  }

  const auto = computed(() => streamStage(source.live().stream, summary.value))
  const picked = ref<Stage>()
  const shown = computed({ get: () => picked.value ?? auto.value, set: (s: Stage) => (picked.value = s) })
  watch(auto, () => (picked.value = undefined))
  /** Picked by hand, away from the one the stream status gives; until the next change of status. */
  const manual = computed(() => picked.value !== undefined && picked.value !== auto.value)
  const backToAuto = () => (picked.value = undefined)

  // A start, an end or a sign-in changes which session is the latest: read it again.
  watch([() => source.live().stream?.state, () => source.live().stream?.startedAt], () => void load(), { immediate: true })
  const now = ref(Date.now())
  const clock = window.setInterval(() => (now.value = Date.now()), 1000)
  const refresh = window.setInterval(() => {
    if (source.live().stream?.state === 'live') void load()
  }, REFRESH_MS)

  // The app bar keeps the Twitch status current; OBS and the open overlays come with the live events.
  const services = useServices()
  // What the extra checklist lines and counts are read from; a failed read leaves its line out.
  const toast = useToast()
  const info = shallowRef<Schemas['StreamInfo']>()
  const rewards = shallowRef<Schemas['ChannelReward'][]>()
  const today = shallowRef<Schemas['CheckinToday']>()
  const songRewardId = shallowRef<string | null>()
  const keep = <V>(into: { value: V | undefined }, from: Promise<V>) => void from.then((v) => (into.value = v), () => {})
  const loadRewards = () => keep(rewards, api(client.GET('/api/admin/rewards')))
  keep(info, api(client.GET('/api/admin/stream-info')))
  keep(today, api(client.GET('/api/admin/checkin/today')))
  void api(client.GET('/api/admin/song-rules')).then((r) => (songRewardId.value = r.rules.reward_id), () => {})
  loadRewards()
  async function openReward(r: Schemas['ChannelReward']) {
    try {
      await api(client.PATCH('/api/admin/rewards/{id}', { params: { path: { id: r.id } }, body: { is_paused: false } }))
      toast.add(successToast(t('stage.checks.opened', { title: r.title })))
    } catch (e) {
      toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
    }
    loadRewards()
  }
  function extraChecks(): Check[] {
    const mode = modes.list.find((m) => m.name === modes.active)
    // The reward 點歌 asks for is the one the song rules name.
    const paused = rewards.value?.find((r) => r.id === songRewardId.value && r.manageable && r.is_enabled && r.is_paused)
    const lines: (Check | false)[] = [
      !!mode && { id: 'mode', ok: true, fix: '/modes', text: t('stage.checks.mode', { name: mode.name, scene: mode.scene }) },
      botAccount.value === 'expired' && { id: 'bot', ok: false, warn: true, fix: '/settings/connections', fixLabel: t('settings.bot.relogin'), text: t('appBar.pending.botExpired') },
      // The old file's last stream had another title than the one now set (it keeps its own `info` for the form).
      !!info.value?.title && { id: 'title', ok: false, warn: true, fix: '/stream-info', fixLabel: t('stage.checks.titleFix'), text: t('stage.checks.title', { title: LAST_TITLE }) },
      { id: 'songList', ok: true, fix: '/songs', text: t('stage.checks.songList', SONG_LIST) },
      !!paused && { id: 'songReward', ok: false, warn: true, fix: '/rewards', text: t('stage.checks.songReward', { title: paused.title }), action: { label: t('stage.checks.open'), run: () => void openReward(paused) } },
      { id: 'standby', ok: true, fix: '/screen-tools', text: t('stage.checks.standby', { until: STANDBY_UNTIL }) },
    ]
    return lines.filter((c): c is Check => !!c)
  }
  const checks = computed(() =>
    preStreamChecks(twitchOverview.value, source.live(), source.modules(), source.live().overlays, services.unused, extraChecks()),
  )

  onScopeDispose(() => {
    window.clearInterval(clock)
    window.clearInterval(refresh)
  })

  // 直播中 shows the live session; 下播後 the last ended one (a live session has no summary yet).
  const session = computed(() => {
    const s = summary.value
    if (!s) return undefined
    if ((shown.value === 'live') === !s.endedAt) return s
    // The old summary counts the peak among its numbers, not in the time line.
    return shown.value === 'after' ? { ...DEMO_ENDED, peakViewers: undefined } : undefined
  })
  // How long a live session has run, or when an ended one ran.
  const when = computed(() => {
    const s = session.value
    if (!s) return ''
    return s.endedAt ? sessionRange(s.startedAt, s.endedAt) : clockText(now.value - Date.parse(s.startedAt))
  })
  const line = computed(() => {
    const s = session.value
    if (!s) return ''
    const peak = s.peakViewers == null ? '' : ` · ${t('stage.peak', { n: s.peakViewers })}`
    return when.value + peak
  })
  const stats = computed(() => {
    const s = session.value
    if (!s) return []
    // The old file's summary after a stream: six numbers, no raids, redemptions or first chats.
    if (s.endedAt) {
      return [
        { key: 'peak', value: DEMO_ENDED.peakViewers ?? 0 },
        { key: 'follows', value: s.follows },
        { key: 'subs', value: s.subs },
        { key: 'bits', value: s.bits },
        { key: 'chatMessages', value: s.chatMessages },
        { key: 'songsSung', value: SONGS_SUNG },
      ]
    }
    return [
      { key: 'follows', value: s.follows },
      { key: 'subs', value: s.subs },
      { key: 'bits', value: s.bits },
      { key: 'raids', value: s.raids },
      { key: 'redemptions', value: s.redemptions },
      ...(s.endedAt ? [{ key: 'songsSung', value: SONGS_SUNG }] : today.value ? [{ key: 'checkins', value: today.value.count }] : []),
      { key: 'chatMessages', value: s.chatMessages },
      { key: 'firstChats', value: s.firstChats },
    ]
  })


  const exporting = ref(false)
  const exportNotice = ref<{ text: string; error: boolean }>()
  async function exportIt() {
    exporting.value = true
    exportNotice.value = undefined
    try {
      if (await exportRecord(session.value!.startedAt)) exportNotice.value = { text: t('record.exported'), error: false }
    } catch (e) {
      exportNotice.value = { text: e instanceof ApiError ? errorMessage(e.code) : String(e), error: true }
    } finally {
      exporting.value = false
    }
  }

  // 直播中 picked while Twitch says the stream is not live.
  const notLive = computed(() => shown.value === 'live' && source.live().stream?.state !== 'live')

  return { shown, manual, backToAuto, failed, notLive, checks, session, when, line, stats, exporting, exportNotice, exportIt }
}

export type StageState = ReturnType<typeof useStage>
