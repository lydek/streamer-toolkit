// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import ToastService from 'openvue/toastservice'
import { beforeAll, describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import { i18n } from '../i18n'
import FeatureList from './FeatureList.vue'
import { client } from './api'
import { FEATURES, turnOffPlan } from './features'
import { setTwitchOverview, twitchOverview } from './status'
import { setServices } from './services'
import { testRouter } from './testRouter'

const t = i18n.global.t

const list = () =>
  mount(FeatureList, {
    props: { modules: [{ id: 'chat', enabled: true, closed: false }], busy: false, loadText: '' },
    global: { plugins: [testRouter(), i18n, OpenVue, ToastService] },
  })

const name = (id: string) => t(`features.${id}.name`)
const category = (id: string) => t(`nav.categories.${id}`)

/** Each heading of a group's card with the feature names under it; '' for features with no heading. */
function sections(group: string, wrapper = list()) {
  const card = wrapper
    .findAll('section')
    .find((s) => s.get('h3').text().startsWith(t(`nav.groups.${group}`)))!
  return card.findAll('h4, li.feat').reduce<[string, string[]][]>((out, el) => {
    if (el.element.tagName === 'H4') out.push([el.text(), []])
    else (out.at(-1) ?? out[out.push(['', []]) - 1])[1].push(el.get('.name').text())
    return out
  }, [])
}

describe('FeatureList', () => {
  it("lists a group's features under their categories, in the categories' order", () => {
    expect(sections('chat')).toEqual([
      [category('chatroom'), [name('chat'), name('chatFilter')]],
      [category('bot'), [name('bot')]],
    ])
    expect(sections('viewers').slice(1)).toEqual([
      [category('raids'), [name('shoutouts'), name('credits'), name('raids')]],
      [category('leaderboard'), [name('leaderboard')]],
    ])
  })

  it('counts the rows each group and the whole list show, always-on features as on', () => {
    const wrapper = mount(FeatureList, {
      props: { modules: [{ id: 'stream-info', enabled: true, closed: false }], busy: false, loadText: '' },
      global: { plugins: [testRouter(), i18n, OpenVue, ToastService] },
    })
    // 首頁: home and rehearsal always on, stream info on.
    const home = wrapper.findAll('section').find((s) => s.get('h3').text().startsWith(t('nav.groups.home')))!
    expect(home.findAll('li.feat')).toHaveLength(3)
    expect(home.get('.group-count').text()).toBe(t('features.groupCount', { on: 3, all: 3 }))
    // The total: every listed row (what opens with another feature has none), the always-on ones on.
    const listed = FEATURES.filter((f) => !f.openWith)
    const fixed = listed.filter((f) => f.fixed).length
    expect(wrapper.findAll('li.feat')).toHaveLength(listed.length)
    expect(wrapper.get('[role="status"]').text()).toBe(t('features.count', { on: fixed + 1, all: listed.length }))
    wrapper.unmount()
  })

  it('says on the check-in row how it is set, and links an always-on feature to its page (not 首頁, where the list is reached from)', async () => {
    const get = vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({ data: path === '/api/admin/checkin/settings' ? { command: '打卡', card_slots: 10 } : undefined, response: new Response(null, { status: 200 }) })) as never)
    const wrapper = list()
    await flushPromises()
    const row = (id: string) => wrapper.findAll('li.feat').find((li) => li.get('.name').text() === name(id))!
    expect(row('checkin').get('.desc').text()).toBe(t('features.checkin.now', { command: '打卡', slots: 10 }))
    expect(row('leaderboard').get('a.open').attributes('href')).toBe('/leaderboard')
    expect(row('home').find('a.open').exists()).toBe(false)
    get.mockRestore()
  })

  it('says what a switch did once it is saved, and nothing when it was refused', async () => {
    const wrapper = list()
    const toast = vi.spyOn((wrapper.vm as unknown as { $toast: { add: (m: object) => void } }).$toast, 'add')
    const flip = async (saved: boolean) => {
      await wrapper.get('li#feat-chat .p-toggleswitch input').trigger('change')
      await wrapper.setProps({ busy: true })
      if (saved) await wrapper.setProps({ modules: [{ id: 'chat', enabled: false, closed: false }] })
      await wrapper.setProps({ busy: false })
    }
    expect(turnOffPlan(FEATURES.find((f) => f.id === 'chat')!, (f) => f.id === 'chat').dependents).toEqual([])
    await flip(false)
    expect(toast).not.toHaveBeenCalled()
    await flip(true)
    expect(toast).toHaveBeenCalledTimes(1)
    expect(toast).toHaveBeenCalledWith(expect.objectContaining({ summary: t('features.said.offHidden', { name: name('chat') }) }))
  })

  it("links a feature not built yet to its page in dev mode only", () => {
    const link = () => list().findAll('li.feat').find((li) => li.get('.name').text() === name('goals'))!.find('a.open')
    expect(link().exists()).toBe(false)
    vi.stubEnv('MODE', 'development')
    try {
      expect(link().attributes('href')).toBe('/goals')
      // Twitch not used: its pages are closed, so there is nothing to open.
      setServices({ unused: ['twitch'], parked: [] })
      expect(link().exists()).toBe(false)
    } finally {
      setServices({ unused: [], parked: [] })
      vi.unstubAllEnvs()
    }
  })

  it('lands on the feature a turned-off page sends here: clears the search, focuses its switch, else its row', async () => {
    const bot = FEATURES.find((f) => f.id === 'bot')!
    const scroll = vi.fn()
    Element.prototype.scrollIntoView = scroll
    const router = testRouter()
    await router.push('/settings/features')
    const wrapper = mount(FeatureList, {
      props: { modules: [{ id: bot.module!, enabled: false, closed: false }], busy: false, loadText: '' },
      global: { plugins: [router, i18n, OpenVue, ToastService] },
      attachTo: document.body,
    })
    try {
      await wrapper.get('input[type="search"]').setValue('zzz')
      await router.push('/settings/features#feat-bot')
      await flushPromises()
      expect((wrapper.get('input[type="search"]').element as HTMLInputElement).value).toBe('')
      expect(document.activeElement?.id).toBe(`module-${bot.module}`)
      expect(scroll).toHaveBeenCalled()
      // Twitch not used locks the switch: the row takes the focus.
      setServices({ unused: ['twitch'], parked: [] })
      await router.push('/settings/features')
      await router.push('/settings/features#feat-bot')
      await flushPromises()
      expect(document.activeElement?.id).toBe('feat-bot')
    } finally {
      setServices({ unused: [], parked: [] })
      wrapper.unmount()
    }
  })

  it('lists the features of a group without categories with no heading', () => {
    expect(sections('home')).toEqual([['', [name('home'), name('streamInfo'), name('rehearsal')]]])
  })

  it('keeps only the matching features, under their categories, and drops groups left empty', async () => {
    const wrapper = list()
    // Part of the name, not all of it or its start: the search matches anywhere in it.
    await wrapper.get('input[type="search"]').setValue(name('chatFilter').slice(1))
    expect(wrapper.findAll('section')).toHaveLength(1)
    expect(sections('chat', wrapper)).toEqual([[category('chatroom'), [name('chatFilter')]]])
    await wrapper.get('input[type="search"]').setValue('')
    expect(sections('chat', wrapper)).toHaveLength(2)
  })

  it('gives the switch its focus back once the change it started has saved', async () => {
    const wrapper = mount(FeatureList, {
      props: { modules: [{ id: 'sound', enabled: true, closed: false }], busy: false, loadText: '' },
      global: { plugins: [testRouter(), i18n, OpenVue, ToastService] },
      attachTo: document.body,
    })
    await wrapper.get('#module-sound').trigger('change')
    expect(wrapper.emitted('toggle')).toHaveLength(1)
    await wrapper.setProps({ busy: true })
    ;(document.activeElement as HTMLElement | null)?.blur()
    await wrapper.setProps({ busy: false })
    await nextTick()
    expect(document.activeElement?.id).toBe('module-sound')
    // Moved on meanwhile: the focus stays where it went.
    await wrapper.get('#module-sound').trigger('change')
    await wrapper.setProps({ busy: true })
    const search = wrapper.get<HTMLInputElement>('input[type="search"]').element
    search.focus()
    await wrapper.setProps({ busy: false })
    await nextTick()
    expect(document.activeElement).toBe(search)
    wrapper.unmount()
  })
})

describe('FeatureList group switches', () => {
  beforeAll(() => {
    // jsdom has no modal dialogs; the real behavior is checked by hand (docs/dev.md).
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.open = true
    }
    HTMLDialogElement.prototype.close = function (this: HTMLDialogElement, value?: string) {
      if (value !== undefined) this.returnValue = value
      this.open = false
      this.dispatchEvent(new Event('close'))
    }
  })
  const interact = ['alerts', 'checkin', 'redemption', 'counter', 'marathon', 'polls', 'rewards']
  const mounted = (on: string[]) =>
    mount(FeatureList, {
      props: { modules: interact.map((id) => ({ id, enabled: on.includes(id), closed: false })), busy: false, loadText: '' },
      global: { plugins: [testRouter(), i18n, OpenVue, ToastService] },
      attachTo: document.body,
    })
  const bulk = (wrapper: ReturnType<typeof mounted>, group: string, which: 'on' | 'off') =>
    wrapper.findAll('button').find((b) => b.attributes('aria-label') === t(`features.bulk.${which}Label`, { group: t(`nav.groups.${group}`) }))

  it('gives the focus back to a switch whose confirmation is cancelled', async () => {
    const wrapper = mounted(['alerts'])
    wrapper.get<HTMLInputElement>('#use-twitch').element.focus()
    await wrapper.get('#use-twitch').trigger('change')
    ;[...document.querySelectorAll<HTMLButtonElement>('.confirm button')].find((b) => b.textContent?.includes(t('features.cancel')))!.click()
    await flushPromises()
    expect(document.activeElement?.id).toBe('use-twitch')
    wrapper.unmount()
  })

  it('turns a whole group off after one confirmation listing it, and on again', async () => {
    const wrapper = mounted(['alerts', 'checkin', 'redemption'])
    // Only one feature with a switch in 首頁 (直播資訊): no group switches there.
    expect(bulk(wrapper, 'home', 'off')).toBeUndefined()
    await bulk(wrapper, 'interact', 'off')!.trigger('click')
    expect([...document.querySelectorAll('.confirm li')].map((li) => li.textContent)).toEqual(
      ['alerts', 'checkin', 'redemption'].map(name),
    )
    ;[...document.querySelectorAll<HTMLButtonElement>('.confirm button')].find((b) => b.textContent?.includes(t('features.bulk.off')))!.click()
    await nextTick()
    expect(wrapper.emitted('bulk')![0][0]).toEqual(['alerts', 'checkin', 'redemption'].map((id) => ({ id, enabled: false })))
    await bulk(wrapper, 'interact', 'on')!.trigger('click')
    ;[...document.querySelectorAll<HTMLButtonElement>('.confirm button')].find((b) => b.textContent?.includes(t('features.bulk.on')))!.click()
    await nextTick()
    expect(wrapper.emitted('bulk')![1][0]).toEqual(['counters', 'marathon'].map((f) => ({ id: f === 'counters' ? 'counter' : f, enabled: true })))
    wrapper.unmount()
  })

  it('turning on a feature without its Twitch scopes hands them to the permission list, and leaves it off', async () => {
    setTwitchOverview({ client_id: 'cid', eventsub_connected: true, irc_connected: false, scopes: ['user:read:chat'], status: { state: 'signed_in', user_id: '1', login: 'me' } })
    const wrapper = mount(FeatureList, {
      props: { modules: [{ id: 'stream-info', enabled: false, closed: false }], busy: false, loadText: '' },
      global: { plugins: [testRouter(), i18n, OpenVue, ToastService] },
      attachTo: document.body,
    })
    await wrapper.get('#module-stream-info').trigger('change')
    // No confirmation of its own: the page opens the permission list with the scope ticked, and the feature turns on
    // once the sign-in grants it.
    expect(document.querySelector('.confirm[open]')).toBeNull()
    expect(wrapper.emitted('toggle')).toBeUndefined()
    expect(wrapper.emitted('scopes')![0]).toEqual([['channel:manage:broadcast'], [{ id: 'stream-info', enabled: true }]])
    // Already granted: it just turns on.
    setTwitchOverview({ ...twitchOverview.value!, scopes: ['channel:manage:broadcast'] })
    await wrapper.get('#module-stream-info').trigger('change')
    expect(wrapper.emitted('toggle')).toHaveLength(1)
    expect(wrapper.emitted('scopes')).toHaveLength(1)
    setTwitchOverview(undefined)
    wrapper.unmount()
  })

  it('turning a group on leaves the features still needing Twitch scopes off, and says so', async () => {
    setTwitchOverview({ client_id: 'cid', eventsub_connected: true, irc_connected: false, scopes: [], status: { state: 'signed_in', user_id: '1', login: 'me' } })
    try {
      // 投票與預測 and 頻道點數獎勵管理 need scopes the sign-in lacks.
      const wrapper = mounted(['alerts', 'checkin', 'redemption', 'marathon'])
      await bulk(wrapper, 'interact', 'on')!.trigger('click')
      expect([...document.querySelectorAll('.confirm li')].map((li) => li.textContent)).toEqual([
        name('counters'),
        t('features.scopes.skipped', { name: name('polls') }),
        t('features.scopes.skipped', { name: name('rewards') }),
      ])
      ;[...document.querySelectorAll<HTMLButtonElement>('.confirm button')].find((b) => b.textContent?.includes(t('features.bulk.on')))!.click()
      await nextTick()
      expect(wrapper.emitted('bulk')![0][0]).toEqual([{ id: 'counter', enabled: true }])
      wrapper.unmount()
    } finally {
      setTwitchOverview(undefined)
    }
  })

  it('sends nothing when the confirmation is cancelled, and disables a switch with nothing to do', async () => {
    const wrapper = mounted(interact)
    expect(bulk(wrapper, 'interact', 'on')!.attributes('disabled')).toBeDefined()
    await bulk(wrapper, 'interact', 'off')!.trigger('click')
    ;[...document.querySelectorAll<HTMLButtonElement>('.confirm button')].find((b) => b.textContent?.includes(t('features.cancel')))!.click()
    await nextTick()
    expect(wrapper.emitted('bulk')).toBeUndefined()
    wrapper.unmount()
  })

  it('shows a service switch on again when not using it is cancelled', async () => {
    const wrapper = mounted(interact)
    const use = () => wrapper.get<HTMLInputElement>('#use-twitch')
    await use().setValue(false)
    expect(document.querySelector('.confirm')?.hasAttribute('open')).toBe(true)
    ;[...document.querySelectorAll<HTMLButtonElement>('.confirm button')].find((b) => b.textContent?.includes(t('features.cancel')))!.click()
    await nextTick()
    expect(wrapper.emitted('service')).toBeUndefined()
    expect(use().element.checked).toBe(true)
    wrapper.unmount()
  })
})
