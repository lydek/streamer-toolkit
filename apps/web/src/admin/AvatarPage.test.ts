// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Toast from 'openvue/toast'
import ToastService from 'openvue/toastservice'
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest'
import { shallowRef } from 'vue'
import { i18n } from '../i18n'
import AvatarPage from './AvatarPage.vue'
import type { LiveState } from './liveState'
import { testRouter } from './testRouter'
import limits from '../api/limits.json'

const t = i18n.global.t
const live = shallowRef<LiveState>({ status: 'open', lastSeq: 1 })

const client = vi.hoisted(() => {
  const ok = async () => ({ data: [], response: new Response(null, { status: 200 }) })
  return { GET: vi.fn(ok), PUT: vi.fn(ok), POST: vi.fn(ok), DELETE: vi.fn(ok) }
})
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))
vi.mock('./liveState', async (original) => ({
  ...(await original<typeof import('./liveState')>()),
  useLiveEvents: () => live,
}))

const anvil = {
  id: 'a1',
  name: '砸鐵砧',
  steps: [{ kind: 'drop', item: 3, amount: { mode: 'once', count: 1 }, damage: 30 }],
  triggers: [{ kind: 'checkin' }, { kind: 'raid' }],
}
const rain = {
  id: 'r1',
  name: '水果雨',
  steps: [
    { kind: 'food', item: -1, amount: { mode: 'for_seconds', seconds: 10, per_second: 3 }, damage: 1 },
    { kind: 'expression', face: 'sorrow' },
  ],
  triggers: [{ kind: 'reward', reward_id: 'rw1', title: '丟東西' }],
}

beforeAll(() => {
  // jsdom has no <dialog> methods and no matchMedia (OpenVue's Select reads it).
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
})
enableAutoUnmount(afterEach)

async function page() {
  const router = testRouter([{ path: '/avatar', component: AvatarPage }])
  await router.push('/avatar')
  return mount({ template: '<RouterView /><Toast />', components: { Toast } }, { attachTo: document.body, global: { plugins: [router, i18n, OpenVue, ToastService] } })
}

describe('AvatarPage', () => {
  it('follows the live VTuber Plus status and its current face', async () => {
    const w = await page()
    const joy = () => w.findAll('button').find((b) => b.text() === t('avatar.face.joy'))!
    expect(w.get('.sub').text()).toBe(t('avatar.notConnected'))
    expect(w.find('.dot.on').exists()).toBe(false)
    expect(joy().attributes('disabled')).toBeDefined()
    live.value = { ...live.value, avatar: { address: 'localhost:4430', connected: true, expression: 'joy' } }
    await w.vm.$nextTick()
    expect(w.get('.sub').text()).toBe(t('avatar.connected', { url: 'ws://localhost:4430/vtplus' }))
    expect(w.find('.dot.on').exists()).toBe(true)
    // The address can be highlighted to copy it (style.css: `.copyable`).
    expect(w.get('.sub').classes()).toContain('copyable')
    expect(w.get('h1').element.parentElement!.textContent).toContain(t('avatar.current', { face: t('avatar.face.joy') }))
    expect(joy().attributes('aria-pressed')).toBe('true')
    expect(joy().attributes('disabled')).toBeUndefined()
    live.value = { ...live.value, avatar: { address: 'localhost:4430', connected: false, expression: 'neutral' } }
    await w.vm.$nextTick()
    expect(w.get('.sub').text()).toBe(t('avatar.notConnected'))
    expect(joy().attributes('disabled')).toBeDefined()
  })

  it('sends a face when its button is pressed', async () => {
    live.value = { ...live.value, avatar: { address: 'localhost:4430', connected: true, expression: 'neutral' } }
    const w = await page()
    await w.findAll('button').find((b) => b.text() === t('avatar.face.angry'))!.trigger('click')
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/vtuber-plus/expression', { body: { expression: 'angry' } })
  })

  it('lists the interactions as the prototype words them, tests one and stops the one running', async () => {
    live.value = { ...live.value, avatar: { address: 'localhost:4430', connected: true, expression: 'neutral' } }
    client.GET.mockImplementation(async () => ({ data: [anvil, rain], response: new Response(null, { status: 200 }) }) as never)
    const w = await page()
    await flushPromises()
    const rows = w.findAll('tbody tr')
    expect(rows.map((r) => r.get('td').text())).toEqual(['掉落 鐵砧 · 傷害 30', '食物 每個隨機 · 持續 10 秒（每秒 3 個） · 傷害 1 → 表情 難過'])
    expect(rows.map((r) => r.findAll('td')[1].text())).toEqual(['打卡、揪團', '兌換「丟東西」'])
    expect(w.get('.tbl-foot').text()).toContain(t('avatar.twice'))
    await rows[1].findAll('button').find((b) => b.text() === t('avatar.test'))!.trigger('click')
    expect(client.POST).toHaveBeenCalledWith('/api/admin/avatar/interactions/test', { body: { steps: rain.steps, id: 'r1' } })
    await flushPromises()
    expect(document.body.textContent).toContain(t('avatar.sentFor', { name: '水果雨', n: 10 }))
    live.value = { ...live.value, avatar: { address: 'localhost:4430', connected: true, expression: 'sorrow', running: 'r1' } }
    await w.vm.$nextTick()
    const stopButton = w.get(`[aria-label="${t('avatar.stopLabel', { name: '水果雨' })}"]`)
    // A plain square icon reads as a checkbox.
    expect(stopButton.find('.pi-stop-circle').exists()).toBe(true)
    await stopButton.trigger('click')
    expect(client.POST).toHaveBeenCalledWith('/api/admin/avatar/interactions/stop', { body: { key: 'r1' } })
  })

  it('draws a long list ten interactions a page', async () => {
    const many = Array.from({ length: 25 }, (_, i) => ({ ...anvil, id: `a${i + 1}` }))
    client.GET.mockImplementation(async () => ({ data: many, response: new Response(null, { status: 200 }) }) as never)
    const w = await page()
    await flushPromises()
    expect(w.findAll('tbody tr')).toHaveLength(10)
    const drawn = new Set(w.findAll('tbody tr').map((r) => r.html()))
    for (const rows of [10, 5]) {
      await w.get('[data-page="1"]').trigger('click')
      expect(w.findAll('tbody tr')).toHaveLength(rows)
      for (const r of w.findAll('tbody tr')) drawn.add(r.html())
    }
    expect(drawn.size).toBe(25)
  })

  it('adds an interaction from the dialog, and tests it before it is saved', async () => {
    client.GET.mockImplementation(async () => ({ data: [], response: new Response(null, { status: 200 }) }) as never)
    const w = await page()
    await w.findAll('button').find((b) => b.text() === t('avatar.add'))!.trigger('click')
    await w.get('#vtp-name').setValue('丟球')
    expect(w.get('#vtp-steps').text()).toContain(`最多 ${limits.avatar.stepsMax} 個`)
    expect(w.get('#vtp-reward').text()).toBe(t('avatar.noReward'))
    await w.findAll('button').find((b) => b.text() === t('avatar.test'))!.trigger('click')
    const three = { kind: 'throw', item: -1, amount: { mode: 'once', count: 3 }, damage: 0 }
    expect(client.POST).toHaveBeenCalledWith('/api/admin/avatar/interactions/test', { body: { steps: [three], id: undefined } })
    await w.findAll('button').find((b) => b.text() === t('avatar.addStep'))!.trigger('click')
    expect(w.findAll('.vtp-step')).toHaveLength(2)
    await w.get('#vtp-form').trigger('submit')
    expect(client.POST).toHaveBeenCalledWith('/api/admin/avatar/interactions', {
      body: { name: '丟球', steps: [three, { kind: 'throw', item: 0, amount: { mode: 'once', count: 1 }, damage: 0 }], triggers: [] },
    })
  })

  it('shows an interaction added after its dialog was closed', async () => {
    let list: unknown[] = []
    client.GET.mockImplementation(async (path?: string) => ({ data: path === '/api/admin/avatar/interactions' ? list : [], response: new Response(null, { status: 200 }) }) as never)
    let done!: (v: unknown) => void
    client.POST.mockImplementationOnce((() => new Promise((r) => (done = r))) as never)
    const w = await page()
    await flushPromises()
    await w.findAll('button').find((b) => b.text() === t('avatar.add'))!.trigger('click')
    await w.get('#vtp-name').setValue('砸鐵砧')
    await w.get('#vtp-form').trigger('submit')
    ;(w.get('.vtp-dialog').element as HTMLDialogElement).close()
    list = [anvil]
    done({ data: anvil, response: new Response(null, { status: 200 }) })
    await flushPromises()
    expect(w.text()).toContain('砸鐵砧')
  })

  it('keeps a typed or pasted count whole', async () => {
    client.GET.mockImplementation(async () => ({ data: [], response: new Response(null, { status: 200 }) }) as never)
    const w = await page()
    await w.findAll('button').find((b) => b.text() === t('avatar.add'))!.trigger('click')
    await w.get('#vtp-name').setValue('丟球')
    const count = w.get('.vtp-step input[id$="-n"]')
    await count.setValue('1.5')
    await count.trigger('blur')
    await w.get('#vtp-form').trigger('submit')
    const [, sent] = client.POST.mock.calls.at(-1) as unknown as [string, { body: { steps: { amount: { count: number } }[] } }]
    // Rounded, not read as 15.
    expect(sent.body.steps[0].amount.count).toBe(2)
  })

  it('sets the items a second of a rain, capped at 5 for food', async () => {
    client.GET.mockImplementation(async () => ({ data: [rain], response: new Response(null, { status: 200 }) }) as never)
    const w = await page()
    await flushPromises()
    await w.get(`[aria-label="${t('avatar.editLabel', { name: '水果雨' })}"]`).trigger('click')
    await flushPromises()
    const rate = w.get('.vtp-step input[id$="-rate"]')
    expect(rate.attributes('aria-valuemax')).toBe('5')
    expect((rate.element as HTMLInputElement).value).toBe('3')
    await rate.setValue('9')
    await rate.trigger('blur')
    await w.get('#vtp-form').trigger('submit')
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/avatar/interactions/{id}', {
      params: { path: { id: 'r1' } },
      body: expect.objectContaining({ steps: [{ ...rain.steps[0], amount: { mode: 'for_seconds', seconds: 10, per_second: 5 } }, rain.steps[1]] }),
    })
  })

  it('binds events and a reward, keeps a saved reward Twitch no longer lists, and refuses damage on health at 0', async () => {
    const hit = { kind: 'throw', item: 0, amount: { mode: 'once', count: 1 }, damage: 5 }
    const fall = { id: 'f1', name: '倒地', steps: [hit], triggers: [{ kind: 'reward', reward_id: 'gone', title: '丟東西' }] }
    const ok = new Response(null, { status: 200 })
    client.GET.mockImplementation((async (path: string) =>
      path === '/api/admin/rewards'
        ? { data: [{ id: 'rw2', title: '喝水提醒', cost: 200 }], response: ok }
        : { data: [fall], response: ok }) as never)
    const w = await page()
    await flushPromises()
    await w.get(`[aria-label="${t('avatar.editLabel', { name: '倒地' })}"]`).trigger('click')
    await flushPromises()
    const dialog = w.get('.vtp-dialog')
    expect(dialog.get('#vtp-reward').element.closest('.p-select')!.textContent).toContain('丟東西')
    await dialog.get('#vtp-on-follow').setValue(true)
    await dialog.get('#vtp-on-health_zero').setValue(true)
    await dialog.get('#vtp-form').trigger('submit')
    expect(dialog.get('.failed').text()).toBe(t('avatar.healthHurts'))
    expect(client.PUT).not.toHaveBeenCalledWith('/api/admin/avatar/interactions/{id}', expect.anything())
    await dialog.get('#vtp-on-health_zero').setValue(false)
    await dialog.get('#vtp-form').trigger('submit')
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/avatar/interactions/{id}', {
      params: { path: { id: 'f1' } },
      body: { name: '倒地', steps: [hit], triggers: [{ kind: 'follow' }, { kind: 'reward', reward_id: 'gone', title: '丟東西' }] },
    })
  })

  it('keeps the saved reward while Twitch cannot list rewards, and starts each opening afresh', async () => {
    const spin = [{ kind: 'action', action: 'spin' }]
    const fall = { id: 'f1', name: '倒地', steps: spin, triggers: [{ kind: 'follow' }, { kind: 'reward', reward_id: 'gone', title: '丟東西' }] }
    const plain = { id: 'p1', name: '轉圈', steps: spin, triggers: [] }
    const ok = new Response(null, { status: 200 })
    client.GET.mockImplementation((async (path: string) => {
      if (path === '/api/admin/rewards') throw new Error('not signed in')
      return { data: [fall, plain], response: ok }
    }) as never)
    const w = await page()
    await flushPromises()
    const dialog = () => w.get('.vtp-dialog')
    const follow = () => dialog().get<HTMLInputElement>('#vtp-on-follow').element.checked
    const rewardShown = () => dialog().get('#vtp-reward').element.closest('.p-select')!.textContent
    await w.get(`[aria-label="${t('avatar.editLabel', { name: '倒地' })}"]`).trigger('click')
    await flushPromises()
    expect(follow()).toBe(true)
    expect(rewardShown()).toContain('丟東西')
    await dialog().get('#vtp-form').trigger('submit')
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/avatar/interactions/{id}', {
      params: { path: { id: 'f1' } },
      body: { name: '倒地', steps: spin, triggers: [{ kind: 'follow' }, { kind: 'reward', reward_id: 'gone', title: '丟東西' }] },
    })
    await flushPromises()
    await w.get(`[aria-label="${t('avatar.editLabel', { name: '轉圈' })}"]`).trigger('click')
    await flushPromises()
    expect(follow()).toBe(false)
    expect(rewardShown()).toContain(t('avatar.noReward'))
    expect(dialog().find('.failed').exists()).toBe(false)
  })

  it('hands the focus of a deleted interaction to 新增 once none is left', async () => {
    const wrapper = await page()
    await flushPromises()
    const edit = wrapper.get<HTMLButtonElement>('[data-interaction] td:last-child button')
    edit.element.focus()
    await edit.trigger('click')
    await flushPromises()
    client.DELETE.mockResolvedValue({ response: new Response(null, { status: 204 }) } as never)
    const read = client.GET.getMockImplementation() as unknown as (path: string) => never
    client.GET.mockImplementation(((path: string) => (path === '/api/admin/avatar/interactions' ? { data: [], response: new Response(null, { status: 200 }) } : read(path))) as never)
    const del = () => wrapper.findAll('.vtp-dialog button').find((b) => b.text() === t('avatar.delete'))!
    await del().trigger('click')
    await del().trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-interaction]').exists()).toBe(false)
    expect(document.activeElement?.textContent).toBe(t('avatar.add'))
  })

  it('shows the health as a number and a bar, and a dash without a number', async () => {
    client.GET.mockImplementation(async () => ({ data: [], response: new Response(null, { status: 200 }) }) as never)
    live.value = { ...live.value, hp: null }
    const w = await page()
    expect(w.get('.hp-line').text()).toBe('—')
    live.value = { ...live.value, hp: 72 }
    await w.vm.$nextTick()
    expect(w.get('.hp-line').text()).toBe(t('avatar.hpOf', { hp: 72 }))
    expect(w.get('[role="meter"]').attributes('aria-valuenow')).toBe('72')
  })
})
