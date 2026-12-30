// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { computed, defineComponent, ref } from 'vue'
import { i18n } from '../i18n'
import FullPage from './FullPage.vue'
import { client } from './api'
import { featureOfPage } from './features'
import { setServicesDown, setTwitchOverview } from './status'
import { picking } from './scopes'
import { navOpened, turnedOn } from './page'
import { groupOf } from './tabs'
import { testRouter } from './testRouter'

const t = i18n.global.t

const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
const hiddenPages = vi.hoisted(() => ({ set: new Set<string>() }))
vi.mock('./features', async (original) => ({
  ...(await original<typeof import('./features')>()),
  useModules: () => ({ hidden: computed(() => hiddenPages.set) }),
}))

const page = (props: Record<string, string>) =>
  mount(FullPage, { props: { title: '背景音樂', ...props }, global: { plugins: [testRouter(), i18n, OpenVue] } })

afterEach(() => {
  toastAdd.mockReset()
  hiddenPages.set = new Set()
})

describe('FullPage header', () => {
  it('mounts on a hash that decodes to a lone %', async () => {
    const router = testRouter()
    await router.push('/#%25')
    expect(() => mount(FullPage, { props: { title: '背景音樂' }, global: { plugins: [router, i18n, OpenVue] } })).not.toThrow()
  })

  it('shows the tile icon, the status and where the overlay is in OBS, linking to the OBS sources page', async () => {
    const wrapper = page({ tile: 'bgm', status: '播放中：Lo-fi', overlay: 'bgm' })
    await flushPromises()
    expect(wrapper.get('.badge i').classes()).toContain('pi-headphones')
    expect(wrapper.get('.status').text()).toBe('播放中：Lo-fi')
    // No Host answers here, so OBS counts as not connected.
    const link = wrapper.get('.page-end a')
    expect(link.attributes('href')).toBe('/obs-sources')
    expect(link.text()).toBe(t('obsStatus.offline'))
  })

  it('moves the OBS chip beside the intro line when the page has one', async () => {
    const wrapper = page({ intro: '出問題時提醒你', overlay: 'warnings' })
    await flushPromises()
    expect(wrapper.find('.page-end').exists()).toBe(false)
    expect(wrapper.get('.sec-head p').text()).toBe('出問題時提醒你')
    expect(wrapper.get('.sec-head a').attributes('href')).toBe('/obs-sources')
    // An empty intro keeps the row for the chip alone.
    const chipOnly = page({ intro: '', overlay: 'break' })
    await flushPromises()
    expect(chipOnly.find('.sec-head p').exists()).toBe(false)
    expect(chipOnly.find('.sec-head a').exists()).toBe(true)
  })

  it("titles a page tab with the tab's own name and icon, and other pages with the title given", async () => {
    const router = testRouter()
    await router.push('/alert-events')
    const tab = mount(FullPage, { props: { title: '特效', tile: 'alerts' }, global: { plugins: [router, i18n, OpenVue] } })
    expect(tab.get('h1').text()).toBe(t('pages.alertEvents.name'))
    expect(tab.get('.badge i').classes()).toContain('pi-list')
    expect(tab.find('button').exists()).toBe(false)
    // A page without a home tile takes its own icon.
    await router.push('/leaderboard')
    const board = mount(FullPage, { global: { plugins: [router, i18n, OpenVue] } })
    expect(board.get('.badge i').classes()).toContain('pi-trophy')
    // The page's own icon wins over its home tile's.
    await router.push('/marathon')
    const marathon = mount(FullPage, { props: { tile: 'counter' }, global: { plugins: [router, i18n, OpenVue] } })
    expect(marathon.get('.badge i').classes()).toContain('pi-stopwatch')
    await router.push('/settings')
    const other = mount(FullPage, { props: { title: '設定' }, global: { plugins: [router, i18n, OpenVue] } })
    expect(other.get('h1').text()).toBe('設定')
  })

  it('shows neither a status nor a copy button on a page without them', () => {
    const wrapper = page({})
    expect(wrapper.find('.page-end').exists()).toBe(false)
    expect(wrapper.find('.badge').exists()).toBe(false)
  })
})

describe('FullPage page tabs', () => {
  const at = async (path: string) => {
    const router = testRouter()
    await router.push(path)
    return mount(FullPage, { props: { title: 'x' }, global: { plugins: [router, i18n, OpenVue] } })
  }

  it("lists the category's pages, marks the open one and names the row after the category", async () => {
    const wrapper = await at('/checkin')
    const nav = wrapper.get('nav.page-tabs')
    expect(nav.attributes('aria-label')).toBe(t('nav.categories.checkin'))
    expect(nav.findAll('a').map((a) => [a.text(), a.attributes('aria-current')])).toEqual([
      [t('nav.pageTabs.checkin'), 'page'],
      [t('pages.cardStyle.name'), undefined],
      [t('pages.checkinRules.name'), undefined],
    ])
  })

  it('shows a page not built yet greyed, with no link and out of the tab order', async () => {
    const off = (await at('/overlay-look')).get('nav.page-tabs .off')
    expect(off.element.tagName).toBe('SPAN')
    expect(off.attributes('aria-disabled')).toBe('true')
    expect(off.attributes('tabindex')).toBeUndefined()
    expect(off.text()).toContain(t('pages.goals.name'))
  })

  it('links a page not built yet in dev mode', async () => {
    vi.stubEnv('MODE', 'development')
    try {
      const nav = (await at('/overlay-look')).get('nav.page-tabs')
      expect(nav.find('.off').exists()).toBe(false)
      expect(nav.findAll('a').map((a) => a.text())).toContain(t('pages.goals.name'))
    } finally {
      vi.unstubAllEnvs()
    }
  })

  it("lists the group's pages for a group without categories, and names the row after the group", async () => {
    const nav = (await at('/songs')).get('nav.page-tabs')
    expect(nav.attributes('aria-label')).toBe(t('nav.groups.song'))
    expect(nav.findAll('a').map((a) => a.attributes('href'))).toEqual(groupOf('/songs')!.pages.map((p) => p.path))
    expect(nav.get('[aria-current="page"]').text()).toBe(t('pages.songs.name'))
  })

  it('has no row for the only page of a category, or when only one page of the category is left', async () => {
    expect((await at('/leaderboard')).find('nav.page-tabs').exists()).toBe(false)
    hiddenPages.set = new Set(['/card-style', '/checkin-rules'])
    expect((await at('/checkin')).find('nav.page-tabs').exists()).toBe(false)
  })

  it('hands on the focus of a button the window hid, but never takes it from where the user went since', async () => {
    vi.spyOn(Element.prototype, 'clientWidth', 'get').mockReturnValue(800)
    const hidden = new Set<Element>()
    vi.spyOn(Element.prototype, 'getClientRects').mockImplementation(function (this: Element) {
      return (this.isConnected && !hidden.has(this) ? [{}] : []) as unknown as DOMRectList
    })
    const router = testRouter()
    await router.push('/card-style')
    const actions = ref(['儲存', '同步'])
    const Page = defineComponent({
      setup: () => ({ actions, overlay: ref<string>() }),
      components: { FullPage },
      template: `<FullPage title="x" :overlay="overlay"><template #actions><button v-for="a in actions" :key="a" class="p-button">{{ a }}</button></template><input></FullPage>`,
    })
    const wrapper = mount(Page, { global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
    // The page's width is read again.
    const measure = async () => {
      ;(wrapper.vm as unknown as { overlay?: string }).overlay = 'a' + Math.random()
      await flushPromises()
    }
    const button = (name: string) => wrapper.findAll<HTMLButtonElement>('.actions button').find((b) => b.text() === name)!.element
    const [sync, input] = [button('同步'), wrapper.get('input').element]
    const more = wrapper.get<HTMLButtonElement>('.act-toggle').element
    /** The browser drops the focus of a button that is hidden. */
    const hide = (el: HTMLElement) => {
      hidden.add(el)
      el.blur()
    }

    sync.focus()
    hide(sync)
    await measure()
    expect(document.activeElement).toBe(more)

    // The user went on to a field before the page was measured again.
    hidden.clear()
    sync.focus()
    hide(sync)
    input.focus()
    await measure()
    expect(document.activeElement).toBe(input)

    // The page itself took the button away.
    hidden.clear()
    sync.focus()
    actions.value = ['儲存']
    await flushPromises()
    await measure()
    expect(document.activeElement).toBe(document.body)
    wrapper.unmount()
    vi.restoreAllMocks()
  })

  it('keeps the keyboard on the category or page tab that opened the page, else focuses the title', async () => {
    const router = testRouter()
    await router.push('/card-style')
    navOpened.path = '/card-style'
    const viaTab = mount(FullPage, { props: { title: 'x' }, global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
    expect(document.activeElement?.textContent).toBe(t('pages.cardStyle.name'))
    viaTab.unmount()
    await router.push('/card-style')
    const direct = mount(FullPage, { props: { title: 'x' }, global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
    expect(document.activeElement?.tagName).toBe('H1')
    expect(document.activeElement?.textContent).toBe(t('pages.cardStyle.name'))
    direct.unmount()
    // The header's first button when it has some.
    const withActions = mount(FullPage, {
      slots: { actions: '<button type="button">隱藏</button><button type="button">匯入</button>' },
      global: { plugins: [router, i18n, OpenVue] },
      attachTo: document.body,
    })
    expect(document.activeElement?.textContent).toBe('隱藏')
    expect(withActions.find('.page-end .actions').exists()).toBe(true)
    withActions.unmount()
    // Disabled buttons cannot take focus: the title does when they all are.
    const allDisabled = mount(FullPage, {
      slots: { actions: '<button type="button" disabled>播放</button>' },
      global: { plugins: [router, i18n, OpenVue] },
      attachTo: document.body,
    })
    expect(document.activeElement?.tagName).toBe('H1')
    allDisabled.unmount()
    // A category link stays on the app bar, so it keeps focus.
    const category = document.body.appendChild(document.createElement('a'))
    category.href = '#'
    await router.push('/card-style')
    category.focus()
    navOpened.path = '/card-style'
    const viaCategory = mount(FullPage, { props: { title: 'x' }, global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
    expect(document.activeElement).toBe(category)
    viaCategory.unmount()
    category.remove()
  })

  it('focuses the title of a page just turned on from its turned-off notice, once', async () => {
    const router = testRouter()
    await router.push('/card-style')
    turnedOn.path = '/card-style'
    const actions = { actions: '<button type="button">隱藏</button>' }
    const turned = mount(FullPage, { slots: actions, global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
    expect(document.activeElement?.tagName).toBe('H1')
    expect(turnedOn.path).toBe('')
    turned.unmount()
    const again = mount(FullPage, { slots: actions, global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
    expect(document.activeElement?.textContent).toBe('隱藏')
    again.unmount()
  })
})

describe('FullPage service notice', () => {
  afterEach(() => setServicesDown({ twitch: false, obs: false }))
  const at = async (path: string) => {
    const router = testRouter()
    await router.push(path)
    const wrapper = mount(FullPage, { props: { title: 'x' }, global: { plugins: [router, i18n, OpenVue] } })
    await flushPromises()
    return wrapper
  }

  it("warns on a page whose feature needs a service that is down, linking to that service's settings", async () => {
    setServicesDown({ twitch: false, obs: true })
    const wrapper = await at('/scenes')
    const notice = wrapper.get('.banner')
    expect(notice.text()).toContain(t('services.banner', { service: 'OBS' }))
    expect(notice.get('a').attributes('href')).toBe('/settings/connections#obs')
    // Twitch down does not concern the scene page; one notice per service, never repeated.
    setServicesDown({ twitch: true, obs: true })
    await flushPromises()
    expect(wrapper.findAll('.banner')).toHaveLength(1)
  })

  it('stays quiet while the service is up, and on pages that do not need it', async () => {
    expect((await at('/scenes')).find('.banner').exists()).toBe(false)
    setServicesDown({ twitch: false, obs: true })
    expect((await at('/counters')).find('.banner').exists()).toBe(false)
  })

  it('leaves out the OBS notice on a part that works without OBS', async () => {
    setServicesDown({ twitch: false, obs: true })
    const router = testRouter()
    await router.push('/music-playlists')
    const wrapper = mount(FullPage, { props: { title: 'x', withoutObs: true }, global: { plugins: [router, i18n, OpenVue] } })
    await flushPromises()
    expect(wrapper.find('.banner').exists()).toBe(false)
    await wrapper.setProps({ withoutObs: false })
    expect(wrapper.get('.banner').text()).toContain(t('services.banner', { service: 'OBS' }))
  })
})

describe('Twitch scopes a page needs', () => {
  const signedIn = (scopes: string[]) => ({
    client_id: 'cid',
    eventsub_connected: true,
    irc_connected: false,
    scopes,
    status: { state: 'signed_in' as const, user_id: '1', login: 'me' },
  })
  afterEach(() => {
    setTwitchOverview(undefined)
    vi.restoreAllMocks()
  })
  const at = async (path: string) => {
    const router = testRouter([{ path: '/settings/:section', component: { render: () => null } }])
    await router.push(path)
    return { wrapper: mount(FullPage, { props: { title: 'x' }, global: { plugins: [router, i18n, OpenVue] } }), router }
  }

  it('names the feature that needs new scopes while signed in, and picks them to sign in again', async () => {
    setTwitchOverview(signedIn(['user:read:chat']))
    const post = vi.spyOn(client, 'POST').mockResolvedValue({ data: {}, response: new Response(null, { status: 200 }) } as never)
    const { wrapper, router } = await at('/stream-info')
    const banner = wrapper.get('.banner.perm')
    expect(banner.text()).toContain(t('features.scopes.needed', { name: t(`features.${featureOfPage('/stream-info')!.id}.name`) }))
    expect(banner.get('button').text()).toBe(t('features.scopes.choose'))
    await banner.get('button').trigger('click')
    await flushPromises()
    expect(picking.value?.pre).toEqual(['channel:manage:broadcast'])
    picking.value!.done({ scopes: ['channel:manage:broadcast'], enable: [] })
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/twitch/login', { body: { scopes: ['channel:manage:broadcast'] } })
    expect(router.currentRoute.value.fullPath).toBe('/settings/connections#twitch')
  })

  it('says nothing once granted, or while signed out', async () => {
    setTwitchOverview(signedIn(['channel:manage:broadcast']))
    expect((await at('/stream-info')).wrapper.find('.banner').exists()).toBe(false)
    setTwitchOverview({ ...signedIn([]), status: { state: 'signed_out' } as never })
    expect((await at('/stream-info')).wrapper.find('.banner').exists()).toBe(false)
  })
})
