// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h, nextTick, ref } from 'vue'
import { i18n } from '../i18n'
import { client } from './api'
import { shareModules } from './features'
import type { LiveState } from './liveState'
import StageCard from './StageCard.vue'
import { useStage } from './stage'
import { testRouter } from './testRouter'

const { exportRecord } = vi.hoisted(() => ({ exportRecord: vi.fn() }))
vi.mock('./streamRecord', () => ({ exportRecord }))
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const t = i18n.global.t

// Home shares one stage between its blocks; this stands in for it with both blocks.
const Blocks = defineComponent({
  props: { live: { type: Object, required: true }, modules: { type: Array, default: undefined } },
  setup(props) {
    const stage = useStage({ live: () => props.live as LiveState, modules: () => props.modules as never })
    return () => h('div', [h(StageCard, { part: 'checklist', stage }), h(StageCard, { part: 'session', stage })])
  },
})
const summary = (endedAt: string | null) => ({
  startedAt: '2026-11-21T10:00:00.000Z',
  endedAt,
  endedSinceLaunch: true,
  peakViewers: 42,
  follows: 1,
  subs: 4,
  bits: 150,
  raids: 1,
  redemptions: 1,
  chatMessages: 10,
  firstChats: 2,
  alerts: 5,
})

async function card(endedAt: string | null) {
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    Promise.resolve({
      data: path === '/api/admin/stream/summary' ? summary(endedAt) : undefined,
      response: new Response(null, { status: 200 }),
    })) as never)
  const live = {
    status: 'open' as const,
    lastSeq: 1,
    stream: endedAt ? { state: 'offline' as const, startedAt: null, viewers: null } : { state: 'live' as const, startedAt: '2026-11-21T10:00:00.000Z', viewers: 42 },
  }
  const wrapper = mount(Blocks, { props: { live }, global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return wrapper
}

// Each test reads OBS afresh: the shared read (obsSources.ts) is reused for a couple of seconds.
let clock = Date.now()
beforeEach(() => {
  exportRecord.mockReset()
  toastAdd.mockReset()
  clock += 10_000
  vi.spyOn(Date, 'now').mockImplementation(() => clock)
})
enableAutoUnmount(afterEach)
afterEach(() => vi.restoreAllMocks())

describe('StageCard export', () => {
  it('offers the record after the stream and says when it is saved', async () => {
    const wrapper = await card('2026-11-21T12:00:00.000Z')
    exportRecord.mockResolvedValue(true)
    const button = wrapper.findAll('button').find((b) => b.text() === t('record.export'))!
    await button.trigger('click')
    await flushPromises()
    expect(exportRecord).toHaveBeenCalledWith('2026-11-21T10:00:00.000Z')
    expect(wrapper.get('[role="status"]').text()).toBe(t('record.exported'))

    exportRecord.mockResolvedValue(false)
    await button.trigger('click')
    await flushPromises()
    // A cancelled save says nothing.
    expect(wrapper.find('[role="status"]').exists()).toBe(false)
  })

  it('masks the peak viewer count with the other numbers, and shows and masks just that one', async () => {
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data: path === '/api/admin/stream/summary' ? summary('2026-11-21T12:00:00.000Z') : undefined,
        response: new Response(null, { status: 200 }),
      })) as never)
    const live = { status: 'open' as const, lastSeq: 1, stream: { state: 'offline' as const, startedAt: null, viewers: null } }
    const toggle = vi.fn()
    const revealed = ref<string[]>([])
    const Masked = defineComponent({
      setup() {
        const stage = useStage({ live: () => live as LiveState, modules: () => undefined })
        return () => h(StageCard, { part: 'session', stage, maskable: true, masked: (id: string) => !revealed.value.includes(id), onToggleNumber: toggle })
      },
    })
    const wrapper = mount(Masked, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    expect(wrapper.get('.line').text()).toContain(t('stage.peak', { n: '––' }))
    expect(wrapper.get('.line').text()).not.toContain('42')
    await wrapper.get('.line button').trigger('click')
    expect(toggle).toHaveBeenLastCalledWith('stats.peak')
    revealed.value = ['stats.peak']
    await nextTick()
    const peak = wrapper.get('.line button')
    expect(peak.text()).toBe(t('stage.peak', { n: 42 }))
    expect(peak.attributes('aria-label')).toContain(t('home.numbers.mask'))
    await peak.trigger('click')
    expect(toggle).toHaveBeenCalledTimes(2)
    // Every ID must pass the Host's check (lowercase, digits, `.`, `-`), or the choice is refused.
    for (const b of wrapper.findAll('.stats button')) await b.trigger('click')
    expect(toggle.mock.calls.map(([id]) => id)).toContain('stats.chat-messages')
    for (const [id] of toggle.mock.calls) expect(id).toMatch(/^[a-z0-9.-]+$/)
  })

  it('offers nothing while live', async () => {
    const wrapper = await card(null)
    expect(wrapper.findAll('button').some((b) => b.text() === t('record.export'))).toBe(false)
  })
})

describe('StageCard checks', () => {
  it('links an overlay that is not in OBS yet to the OBS sources page, with its status', async () => {
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data:
          path === '/api/admin/obs/sources'
              ? { connected: true, local: true, live_scene: 'Live', scenes: ['Live'], sources: [] }
              : null,
        response: new Response(null, { status: 200 }),
      })) as never)
    const wrapper = mount(Blocks, {
      // The open overlays come with the live state.
      props: { live: { status: 'open', lastSeq: 1, overlays: { chat: 0, alerts: 0, checkin: 0, sound: 0, bgm: 0, counter: 0, marathon: 0, clip: 0, break: 0, warnings: 0, leaderboard: 0, polls: 0, credits: 0, songs: 0, other: 0 } }, modules: [{ id: 'chat', enabled: true, closed: false }] },
      global: { plugins: [testRouter(), i18n, OpenVue] },
      attachTo: document.body,
    })
    await flushPromises()
    const row = wrapper.findAll('.checks li').find((li) => li.text().includes(t('stage.checks.overlay.chat.bad')))!
    // Twitch and OBS still lead to where they are fixed; they are problems, a missing overlay only a warning.
    expect(wrapper.findAll('.checks li.bad a').length).toBe(3)
    expect(row.classes()).toContain('warn')
    expect(wrapper.findAll('.checks li.bad').length).toBe(3)
    const link = row.get('a')
    expect(link.attributes('href')).toBe('/obs-sources')
    expect(link.text()).toBe(t('obsStatus.missing'))
  })

  describe('with OBS connected', () => {
    const NONE_OPEN = { chat: 0, alerts: 0, checkin: 0, sound: 0, bgm: 0, counter: 0, marathon: 0, clip: 0, break: 0, warnings: 0, leaderboard: 0, polls: 0, credits: 0, songs: 0, other: 0 }
    const modules = ['alerts', 'checkin', 'sound'].map((id) => ({ id, enabled: true, closed: false }))
    // 打卡 is in the scene on air inside a group, its browser source not open (hidden in OBS, say).
    const obsSources = (local: boolean) => ({
      connected: true,
      local,
      live_scene: '唱歌',
      scenes: ['唱歌'],
      sources: [{ name: 'Card', overlay: '/overlay/checkin/', scenes: ['唱歌'], indirect: [{ scene: '唱歌', via: 'group' }] }],
    })
    async function checklist(local: boolean, post: ReturnType<typeof vi.fn> = vi.fn(() => Promise.resolve({ data: undefined, response: new Response(null, { status: 204 }) }))) {
      vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
        Promise.resolve({ data: path === '/api/admin/obs/sources' ? obsSources(local) : null, response: new Response(null, { status: 200 }) })) as never)
      vi.spyOn(client, 'POST').mockImplementation(post as never)
      const live = { status: 'open', lastSeq: 1, obs: { state: 'connected' }, overlays: NONE_OPEN }
      const wrapper = mount(Blocks, { props: { live, modules }, global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
      await flushPromises()
      return { wrapper, post }
    }
    const names = ['alerts', 'checkin', 'sound'].map((id) => t(`obsSources.names.${id}`)).join('、')
    const addAll = (w: ReturnType<typeof mount>) => w.findAll('.checks button').find((b) => b.text() === t('stage.checks.addAll'))

    it('on this PC merges the overlays not in OBS into one line that adds only those not in the scene on air', async () => {
      const { wrapper, post } = await checklist(true)
      const warn = wrapper.findAll('.checks li.warn')
      expect(warn).toHaveLength(1)
      expect(warn[0].text()).toContain(t('stage.checks.missing', { n: 3, names }))
      await addAll(wrapper)!.trigger('click')
      await flushPromises()
      const sent = post.mock.calls.map((c) => (c as unknown as [string, { body: { scene: string; overlay: string; width: number; height: number } }])[1].body)
      expect(sent).toEqual([
        expect.objectContaining({ scene: '唱歌', overlay: '/overlay/alerts/', width: 1920, height: 1080 }),
        expect.objectContaining({ scene: '唱歌', overlay: '/overlay/sound/', width: 100, height: 100 }),
      ])
      expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'success', summary: t('stage.checks.added', { n: 2, scene: '唱歌' }) }))
    })

    it('says how many were added and how many failed', async () => {
      let n = 0
      const post = vi.fn(() =>
        ++n === 1
          ? Promise.resolve({ data: undefined, response: new Response(null, { status: 204 }) })
          : Promise.resolve({ error: { code: 'obs.request_failed' }, response: new Response(null, { status: 502 }) }),
      )
      const { wrapper } = await checklist(true, post)
      await addAll(wrapper)!.trigger('click')
      await flushPromises()
      expect(toastAdd).toHaveBeenCalledTimes(1)
      expect(toastAdd).toHaveBeenCalledWith(
        expect.objectContaining({ severity: 'warn', summary: t('stage.checks.addedSome', { added: 1, failed: 1, scene: '唱歌' }) }),
      )
    })

    it('on another PC keeps a line and a link to the OBS sources page per overlay, with no button', async () => {
      const { wrapper } = await checklist(false)
      expect(addAll(wrapper)).toBeUndefined()
      const warn = wrapper.findAll('.checks li.warn')
      expect(warn).toHaveLength(3)
      expect(warn.every((li) => li.get('a').attributes('href') === '/obs-sources')).toBe(true)
    })
  })

  it('opens a paused song reward in place: the line goes and the focus stays in the block', async () => {
    let paused = true
    const reward = () => ({ id: 'r1', title: '點歌', manageable: true, is_enabled: true, is_paused: paused })
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data: path === '/api/admin/song-rules' ? { rules: { reward_id: 'r1' } } : path === '/api/admin/rewards' ? [reward()] : path === '/api/admin/modules' ? [] : null,
        response: new Response(null, { status: 200 }),
      })) as never)
    vi.spyOn(client, 'PATCH').mockImplementation((() => {
      paused = false
      return Promise.resolve({ data: undefined, response: new Response(null, { status: 204 }) })
    }) as never)
    shareModules([])
    const wrapper = mount(Blocks, { props: { live: { status: 'open', lastSeq: 1 } }, global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    const line = t('stage.checks.songReward', { title: '點歌' })
    const row = () => wrapper.findAll('.checks li').find((li) => li.text().includes(line))
    expect(row()!.classes()).toContain('warn')
    const button = row()!.get('button')
    expect(button.attributes('aria-label')).toBe(t('app.labelled', { label: t('stage.checks.open'), value: line }))
    button.element.focus()
    await button.trigger('click')
    await flushPromises()
    expect(row()).toBeUndefined()
    expect(document.activeElement?.textContent).toBe(t('stage.checks.fold'))
  })

  it('starts with every check, folds to none even with checks not ready, keeps the count, and unfolds again', async () => {
    vi.spyOn(client, 'GET').mockImplementation((() =>
      Promise.resolve({
        data: null,
        response: new Response(null, { status: 200 }),
      })) as never)
    const wrapper = mount(Blocks, {
      props: { live: { status: 'open', lastSeq: 1, overlays: { chat: 1, alerts: 0, checkin: 0, sound: 0, bgm: 0, counter: 0, marathon: 0, clip: 0, break: 0, warnings: 0, leaderboard: 0, polls: 0, credits: 0, songs: 0, other: 0 } }, modules: [{ id: 'chat', enabled: true, closed: false }] },
      global: { plugins: [testRouter(), i18n, OpenVue] },
      attachTo: document.body,
    })
    await flushPromises()
    const list = () => wrapper.get('.checks')
    const rows = () => wrapper.findAll('.checks li')
    const all = rows().length
    expect(rows().filter((li) => li.classes('ok'))).toHaveLength(1)
    expect(rows().some((li) => !li.classes('ok'))).toBe(true)
    const ready = t('stage.checks.ready', { ok: 1, all })
    expect(wrapper.get('.ready').text()).toBe(ready)
    await wrapper.findAll('button').find((b) => b.attributes('aria-expanded') === 'true')!.trigger('click')
    expect(list().isVisible()).toBe(false)
    expect(wrapper.get('.ready').text()).toBe(ready)
    await wrapper.findAll('button').find((b) => b.attributes('aria-expanded') === 'false')!.trigger('click')
    expect(list().isVisible()).toBe(true)
    expect(rows()).toHaveLength(all)
  })
})
