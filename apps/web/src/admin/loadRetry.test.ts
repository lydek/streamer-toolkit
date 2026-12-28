// @vitest-environment jsdom
// A page whose own settings cannot be read says why and reads them again when asked, without leaving the page.
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { type Component, shallowRef } from 'vue'
import { errorMessage, i18n } from '../i18n'
import { ALERT_KINDS } from '../overlay/alerts/alerts'
import AlertEventsPage from './AlertEventsPage.vue'
import { client } from './api'
import BotGreetingsPage from './BotGreetingsPage.vue'
import CardStylePage from './CardStylePage.vue'
import ChatWindowPage from './ChatWindowPage.vue'
import CheckinDeductions from './CheckinDeductions.vue'
import CheckinRulesPage from './CheckinRulesPage.vue'
import CreditsPage from './CreditsPage.vue'
import LeaderboardPage from './LeaderboardPage.vue'
import MediaPage from './MediaPage.vue'
import ModesPage from './ModesPage.vue'
import RecentAlerts from './RecentAlerts.vue'
import RewardPlaybackPage from './RewardPlaybackPage.vue'
import ShoutoutsPage from './ShoutoutsPage.vue'
import SongRulesPage from './SongRulesPage.vue'
import StreamInfoPage from './StreamInfoPage.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
vi.mock('./liveState', async (original) => ({
  ...(await original<typeof import('./liveState')>()),
  useLiveEvents: () => shallowRef({}),
}))
vi.mock('@tauri-apps/api/core', () => ({ invoke: () => Promise.resolve(false) }))

const greeting = { enabled: true, message: '' }
const answers: Record<string, unknown> = {
  '/api/admin/alerts/seconds': Object.fromEntries(ALERT_KINDS.map((k) => [k, { seconds: null, default_seconds: 9 }])),
  '/api/admin/sounds': { sounds: [], slots: { 'reward.r1': 's1' }, built_in_volumes: {} },
  '/api/admin/bot/greetings': {
    follow: greeting,
    first_chat: greeting,
    returning: { ...greeting, days: 30, post: true },
    sub: greeting,
    bits: { enabled: true, small: '', medium: '', large: '' },
    raid: greeting,
  },
  '/api/admin/checkin/card-style': { preset: 'simple', background_color: '#ffffff', stamp_color: '#c0392b', per_row: 5, title: '', description: '', animation: 'pop', show_repeat: true },
  '/api/admin/checkin/settings': { command: '打卡', allowed: 'everyone', time_zone: 'Asia/Taipei', reset_hour: 0, card_slots: 10, reward_id: null },
  '/api/admin/chat-window': { opacity: 70, zoom: 100, style: 'obs', show: { time: true, badges: true, firstChat: true, redemptions: true, support: false }, clickThrough: false },
  '/api/admin/templates/chat': { selected: 'default' },
  '/api/admin/modes': { modes: [{ id: 'm1', name: 'Singing', icon: 'microphone', scene: null, sources: [], audio: [], music: null }], active: null },
  '/api/admin/music': { playlists: [] },
  '/api/admin/redemptions/auto-settle': true,
  '/api/admin/checkin/rewards': [{ id: 'r1', title: '喝水提醒' }],
  '/api/admin/clips': { queue: [], state: 'idle' },
  '/api/admin/clips/settings': { bufferSecs: 2, skipLabeled: true },
  '/api/admin/shoutouts/settings': { maxClipSecs: 60, clipDays: 90, autoOnRaid: false },
  '/api/admin/song-rules': {
    rules: { fuzzy: true, per_viewer: 2, same_song_days: 7, random_days: 7, favor_old: true, hints: true, blocked: [], reward_id: null, random_reward_id: null },
    replies: {},
  },
  '/api/admin/song-list': { categories: [], songs: [] },
  '/api/admin/stream-info': { title: '週二點歌夜', category: null, tags: [], language: 'zh' },
  '/api/admin/overlays': { connected: false, sources: [] },
  // Before the first stream.
  '/api/admin/credits': null,
  '/api/admin/leaderboard': { boards: [] },
  '/api/admin/hotkeys': { bindings: [], unlock: { combo: 'Ctrl+Shift+U' } },
}

/** `down`: what the Host cannot read at first; `shows`: only there once it could, '' for a list whose failure notice says enough. */
const PAGES: { name: string; page: Component; down: string; shows: string; says?: string }[] = [
  { name: '每種事件（秒數）', page: AlertEventsPage, down: '/api/admin/alerts/seconds', shows: `[aria-label="${t('alerts.seconds.of', { kind: t(`alerts.kinds.${ALERT_KINDS[0]}`) })}"]` },
  { name: '每種事件（音效）', page: AlertEventsPage, down: '/api/admin/sounds', shows: '.slot-row', says: t('sound.loadFailed') },
  { name: '自動感謝與歡迎', page: BotGreetingsPage, down: '/api/admin/bot/greetings', shows: '#greet-follow' },
  { name: '卡片樣式', page: CardStylePage, down: '/api/admin/checkin/card-style', shows: '#cs-title' },
  { name: '桌面置頂聊天室', page: ChatWindowPage, down: '/api/admin/chat-window', shows: '#cw-opacity:not([disabled])' },
  { name: '打卡規則', page: CheckinRulesPage, down: '/api/admin/checkin/settings', shows: '#checkin-command' },
  { name: '影片與 GIF', page: MediaPage, down: '/api/admin/screen-tools/media-rules', shows: 'input[type="file"]' },
  { name: '模式', page: ModesPage, down: '/api/admin/modes', shows: 'button.edit' },
  { name: '兌換時播放（音效）', page: RewardPlaybackPage, down: '/api/admin/sounds', shows: '[data-reward="r1"]' },
  { name: '兌換時播放（影片）', page: RewardPlaybackPage, down: '/api/admin/screen-tools/media-rules', shows: '[data-reward="r1"]' },
  { name: '推薦與片段', page: ShoutoutsPage, down: '/api/admin/shoutouts/settings', shows: '#so-buffer' },
  { name: '點歌規則', page: SongRulesPage, down: '/api/admin/song-rules', shows: '#sr-per-viewer' },
  { name: '感謝名單', page: CreditsPage, down: '/api/admin/credits', shows: '' },
  { name: '排行榜', page: LeaderboardPage, down: '/api/admin/leaderboard', shows: '' },
  { name: '扣章紀錄', page: CheckinDeductions, down: '/api/admin/checkin/deductions', shows: '' },
  { name: '最近事件', page: RecentAlerts, down: '/api/admin/alerts/recent', shows: '' },
  { name: '直播資訊', page: StreamInfoPage, down: '/api/admin/stream-info', shows: '#si-title:not([disabled])' },
]

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  // The tabs measure themselves; jsdom has no ResizeObserver.
  vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} })
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  toastAdd.mockReset()
})

it.each(PAGES)('$name says why it could not be read, and reads it again', async ({ page, down, shows, says }) => {
  let broken = true
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    Promise.resolve(
      broken && path === down
        ? { error: { code: 'songs.storage_failed' }, response: new Response(null, { status: 503 }) }
        : { data: structuredClone(path in answers ? answers[path] : []), response: new Response(null, { status: 200 }) },
    )) as never)
  const router = testRouter([{ path: '/settings/:section', component: { render: () => null } }])
  await router.push('/')
  const w = mount(page, { global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  if (page === ShoutoutsPage) {
    await w.findAll('[role="tab"]').at(-1)!.trigger('click')
    await flushPromises()
  }
  const failure = () => w.find('.load-failed')
  expect(failure().get('span').text()).toBe(says ?? errorMessage('songs.storage_failed'))
  if (shows) expect(w.find(shows).exists()).toBe(false)

  broken = false
  await failure().get('button').trigger('click')
  await flushPromises()
  expect(failure().exists()).toBe(false)
  if (shows) expect(w.find(shows).exists()).toBe(true)
  // Said in its place, so not in a message that goes away as well.
  expect(toastAdd).not.toHaveBeenCalled()
})
