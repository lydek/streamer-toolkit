// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import SimulateDialog from './SimulateDialog.vue'

const t = i18n.global.t

const calls = vi.hoisted(() => ({ get: vi.fn(), post: vi.fn(), modules: { value: undefined as unknown } }))

vi.mock('./api', async (original) => ({
  ...(await original<typeof import('./api')>()),
  client: { GET: calls.get, POST: calls.post },
  api: (p: Promise<unknown>) => p,
}))
vi.mock('./features', async (original) => ({
  ...(await original<typeof import('./features')>()),
  useModules: () => ({ modules: calls.modules }),
}))

const on = (ids: string[]) => ids.map((id) => ({ id, enabled: true, closed: false }))
let answers: Record<string, unknown>

beforeEach(() => {
  // jsdom has no modal dialogs.
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  answers = {
    '/api/admin/sounds': { sounds: [{ id: 's1', label: '叮咚' }], slots: {}, volume: 100 },
    '/api/admin/checkin/settings': { card_slots: 7 },
    '/api/admin/music': {
      tracks: [
        { id: 't1', title: '沒量長度', duration_ms: null, missing: false, used_by: [] },
        { id: 't2', title: 'Lo-fi', duration_ms: 60000, missing: false, used_by: [] },
      ],
      playlists: [{ id: 'p1', name: '聊天', tracks: ['t1', 't2'], used_by: [] }],
      scene_rules: [],
    },
  }
  calls.get.mockReset()
  calls.get.mockImplementation((path: string) => Promise.resolve(answers[path]))
  calls.post.mockReset()
  calls.post.mockResolvedValue(undefined)
  calls.modules.value = on(['chat', 'alerts', 'sound', 'checkin', 'counter', 'marathon', 'bgm'])
})

const player = (state: string, playlist: string | null = 'p1') => ({
  id: 'e1',
  type: 'bgm.player',
  version: 1,
  seq: 1,
  occurredAt: '',
  source: 'system',
  payload: { state, playlist, track: null, positionMs: 0, onAir: true, shuffle: false, volume: 50, rule: null, trackIndex: null, trackCount: null },
})

afterEach(() => vi.unstubAllGlobals())

/** Open overlay sockets, as the app bar's live connection hands them over. */
const COUNTS = { chat: 1, alerts: 0, checkin: 1, sound: 0, bgm: 0, counter: 0, marathon: 0, clip: 0, break: 0, warnings: 0, leaderboard: 0, polls: 0, credits: 0, songs: 0, health: 0, 'mic-avatar': 0, other: 0 }

async function opened(bgm: unknown = player('stopped'), overlays: unknown = COUNTS) {
  const wrapper = mount(SimulateDialog, {
    props: { bgm: bgm ?? undefined, overlays: overlays ?? undefined } as never,
    global: { plugins: [i18n, OpenVue] },
    attachTo: document.body,
  })
  await (wrapper.vm as unknown as { open: () => Promise<void> }).open()
  await flushPromises()
  return wrapper
}
const row = (id: string) => document.querySelector(`[data-row="${id}"]`)!
const press = async (id: string, label: string) => {
  ;[...row(id).querySelectorAll('button')].find((b) => b.textContent?.trim() === label)!.click()
  await flushPromises()
}

describe('SimulateDialog', () => {
  it('sends one test event per row through the shared routes and says so', async () => {
    const wrapper = await opened()
    await press('chat', t('simulate.dialog.sendMessage'))
    expect(calls.post).toHaveBeenLastCalledWith('/api/admin/simulate/chat', { body: { text: t('simulate.dialog.chatText') } })
    expect(wrapper.get('[role="status"]').text()).toBe(
      t('simulate.dialog.sent', { row: t('simulate.dialog.rows.chat'), button: t('simulate.dialog.sendMessage') }),
    )
    await press('alerts', t('alerts.kinds.gift'))
    expect(calls.post).toHaveBeenLastCalledWith('/api/admin/simulate/alert', { body: { kind: 'gift', amount: 5 } })
    await press('alerts', t('alerts.kinds.follow'))
    expect(calls.post).toHaveBeenLastCalledWith('/api/admin/simulate/alert', { body: { kind: 'follow', amount: null } })
    await press('sound', t('simulate.dialog.play'))
    expect(calls.post).toHaveBeenLastCalledWith('/api/admin/sounds/{id}/play', { params: { path: { id: 's1' } } })
    // 集滿 uses the card's own slot count.
    await press('checkin', t('simulate.dialog.fullCard'))
    expect(calls.post).toHaveBeenLastCalledWith('/api/admin/simulate/checkin', { body: { stamps: 7 } })
    // The Host picks the test values; the dialog only names the overlay.
    await press('counter', t('simulate.dialog.showTest'))
    expect(calls.post).toHaveBeenLastCalledWith('/api/admin/simulate/overlay-test', { body: { overlay: 'counter' } })
    await press('marathon', t('simulate.dialog.showTest'))
    expect(calls.post).toHaveBeenLastCalledWith('/api/admin/simulate/overlay-test', { body: { overlay: 'marathon' } })
    await press('bgm', t('simulate.dialog.playTest'))
    expect(calls.post).toHaveBeenLastCalledWith('/api/admin/music/player/test')
    wrapper.unmount()
  })

  it('shows each overlay connection in words as it changes, and 無法確認 before the counts arrive', async () => {
    const wrapper = await opened()
    expect(row('chat').textContent).toContain(t('simulate.dialog.connected'))
    expect(row('alerts').textContent).toContain(t('simulate.dialog.notInObs'))
    // A new count from the live connection shows at once, with no request of its own.
    await wrapper.setProps({ overlays: { ...COUNTS, alerts: 1 } })
    expect(row('alerts').textContent).toContain(t('simulate.dialog.connected'))
    expect(calls.get).not.toHaveBeenCalledWith('/api/admin/overlays')
    wrapper.unmount()
    const again = await opened(player('stopped'), null)
    expect(row('chat').textContent).toContain(t('simulate.dialog.unknown'))
    again.unmount()
  })

  it('cannot send for a feature turned off or with an empty sound library, and reports a failure', async () => {
    calls.modules.value = on(['chat', 'alerts', 'checkin'])
    answers['/api/admin/sounds'] = { sounds: [], slots: {}, volume: 100 }
    calls.post.mockRejectedValue(new Error('boom'))
    const wrapper = await opened()
    expect(row('sound').textContent).toContain(t('simulate.dialog.featureOff'))
    expect([...row('sound').querySelectorAll('button')].every((b) => b.disabled)).toBe(true)
    for (const id of ['counter', 'marathon']) {
      expect(row(id).textContent).toContain(t('simulate.dialog.featureOff'))
      expect(row(id).querySelector('button')!.disabled).toBe(true)
    }
    await press('chat', t('simulate.dialog.sendMessage'))
    expect(wrapper.get('[role="status"]').text()).toContain('boom')
    wrapper.unmount()
  })

  it('follows the counter and the marathon timer switches each on its own', async () => {
    for (const [onlyOn, off] of [['counter', 'marathon'], ['marathon', 'counter']]) {
      calls.modules.value = on([onlyOn])
      const wrapper = await opened()
      expect(row(onlyOn).querySelector('button')!.disabled).toBe(false)
      expect(row(off).textContent).toContain(t('simulate.dialog.featureOff'))
      wrapper.unmount()
    }
  })

  it('puts focus on 關閉 when it opens and tells the bar when it closes', async () => {
    const wrapper = await opened()
    expect(document.activeElement?.textContent?.trim()).toBe(t('app.close'))
    ;(document.activeElement as HTMLButtonElement).click()
    expect(wrapper.emitted('closed')).toHaveLength(1)
    wrapper.unmount()
  })

  it('says why the music test cannot play: playing, no playlist, nothing playable, or no status yet', async () => {
    const reason = async (bgm: unknown) => {
      const wrapper = await opened(bgm)
      const text = row('bgm').querySelector('.state')!.textContent!.trim()
      const disabled = row('bgm').querySelector('button')!.disabled
      wrapper.unmount()
      return [text, disabled]
    }
    expect(await reason(player('playing'))).toEqual([t('simulate.dialog.bgmPlaying'), true])
    expect(await reason(player('stopped', null))).toEqual([t('simulate.dialog.noPlaylist'), true])
    expect(await reason(null)).toEqual([t('simulate.dialog.unknown'), true])
    // Paused is fine: the test plays on its own and the player stays paused.
    expect((await reason(player('paused')))[1]).toBe(false)
    answers['/api/admin/music'] = { tracks: [], playlists: [{ id: 'p1', name: '聊天', tracks: [], used_by: [] }], scene_rules: [] }
    expect(await reason(player('stopped'))).toEqual([t('simulate.dialog.nothingToPlay'), true])
  })


  it('offers only sounds still in the library, and 集滿 only once the card size is known', async () => {
    let slots: (v: unknown) => void = () => {}
    calls.get.mockImplementation((path: string) =>
      path === '/api/admin/checkin/settings' ? new Promise((r) => (slots = r)) : Promise.resolve(answers[path]),
    )
    const wrapper = await opened()
    const full = () => [...row('checkin').querySelectorAll('button')].find((b) => b.textContent?.trim() === t('simulate.dialog.fullCard'))!
    expect(full().disabled).toBe(true)
    slots({ card_slots: 7 })
    await flushPromises()
    expect(full().disabled).toBe(false)

    // Reopened after the chosen sound was deleted: the next one is picked; an unreadable card size turns 集滿 off.
    ;(document.querySelector('dialog') as HTMLDialogElement).close()
    answers['/api/admin/sounds'] = { sounds: [{ id: 's2', label: '鈴聲' }], slots: {}, volume: 100 }
    calls.get.mockImplementation((path: string) =>
      path === '/api/admin/checkin/settings' ? Promise.reject(new Error('offline')) : Promise.resolve(answers[path]),
    )
    await (wrapper.vm as unknown as { open: () => Promise<void> }).open()
    await flushPromises()
    await press('sound', t('simulate.dialog.play'))
    expect(calls.post).toHaveBeenLastCalledWith('/api/admin/sounds/{id}/play', { params: { path: { id: 's2' } } })
    expect(full().disabled).toBe(true)
    wrapper.unmount()
  })

})
