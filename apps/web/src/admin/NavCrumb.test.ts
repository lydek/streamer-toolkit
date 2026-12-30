// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import NavCrumb from './NavCrumb.vue'
import { navOpened } from './page'
import { GROUPS, categoryTarget, firstPage } from './tabs'
import { testRouter } from './testRouter'

const t = i18n.global.t
enableAutoUnmount(afterEach)

async function at(path: string, { hidden = new Set<string>(), counts = {} as Record<string, number>, navPath = undefined as string | undefined } = {}) {
  const router = testRouter(navPath ? [{ path, component: { render: () => null }, meta: { navPath } }] : [])
  await router.push(path)
  const wrapper = mount(NavCrumb, {
    props: {
      groups: GROUPS,
      hidden,
      groupTo: (g) => firstPage(g, hidden),
      categoryTo: (c) => categoryTarget(c, hidden),
      countOf: (paths) => paths.reduce((sum, p) => sum + (counts[p] ?? 0), 0),
    },
    global: { plugins: [router, i18n] },
    attachTo: document.body,
  })
  return { wrapper, router }
}
type Wrapper = Awaited<ReturnType<typeof at>>['wrapper']
const parts = (w: Wrapper) => w.findAll('button.seg').map((b) => b.get('.label').text())
async function open(w: Wrapper, i: number) {
  await w.findAll('button.seg')[i]!.trigger('click')
  await flushPromises()
  return w.get('.drop')
}

describe('NavCrumb', () => {
  it('shows the group, the category and the page, and leaves out a part with a single choice', async () => {
    expect(parts((await at('/checkin-rules')).wrapper)).toEqual([t('nav.groups.interact'), t('nav.categories.checkin'), t('pages.checkinRules.name')])
    // 排行榜 is its category's only page.
    expect(parts((await at('/leaderboard')).wrapper)).toEqual([t('nav.groups.viewers'), t('nav.categories.leaderboard')])
    // 點歌 has no categories: its pages come right after it.
    expect(parts((await at('/songs')).wrapper)).toEqual([t('nav.groups.song'), t('pages.songs.name')])
    expect(parts((await at('/settings/general')).wrapper)).toEqual([t('settings.title')])
    expect(parts((await at('/no-such-page')).wrapper)).toEqual([t('nav.groups.home')])
  })

  it('marks the page a route stands for (meta.navPath): an editor counts as the page it opens from', async () => {
    const { wrapper } = await at('/an-editor', { navPath: '/checkin-rules' })
    expect(parts(wrapper)).toEqual([t('nav.groups.interact'), t('nav.categories.checkin'), t('pages.checkinRules.name')])
    expect((await open(wrapper, 2)).get('[aria-current="page"]').text()).toBe(t('pages.checkinRules.name'))
  })

  it('opens a part to its neighbours: the open one is marked, one not built is grey, a turned-off one is not listed', async () => {
    const { wrapper } = await at('/overlay-look', { hidden: new Set(['/warnings']) })
    const list = await open(wrapper, 2)
    expect(list.get('[aria-current="page"]').text()).toBe(t('pages.overlayLook.name'))
    const grey = list.findAll('.off')
    expect(grey.map((g) => g.text())).toContainEqual(expect.stringContaining(t('pages.goals.name')))
    expect(grey[0]!.find('a').exists()).toBe(false)
    expect(list.findAll('a').map((a) => a.attributes('href'))).not.toContain('/warnings')
  })

  it('names the page in view when its feature is off, which no list has', async () => {
    const chat = [t('nav.groups.chat'), t('nav.categories.chatroom')]
    const one = (await at('/chat-filter', { hidden: new Set(['/chat-filter', '/chat-filter-log']) })).wrapper
    expect(parts(one)).toEqual([...chat, t('pages.chatFilter.name')])
    expect((await open(one, 2)).findAll('a').map((a) => a.attributes('href'))).not.toContain('/chat-filter')
    // Its whole category is off: the page has no neighbour to go to, so the path ends there. A group without categories
    // names the page.
    const bot = new Set(['/commands', '/commands-other', '/timers', '/greetings'])
    expect(parts((await at('/timers', { hidden: bot })).wrapper)).toEqual([t('nav.groups.chat'), t('nav.categories.bot')])
    expect(parts((await at('/song-list', { hidden: new Set(['/song-list']) })).wrapper)).toEqual([t('nav.groups.song'), t('pages.songList.name')])
  })

  it('goes to the page picked, closes, and keeps the focus on the part', async () => {
    const { wrapper, router } = await at('/checkin')
    const push = vi.spyOn(router, 'push')
    const list = await open(wrapper, 0)
    expect(list.element.contains(document.activeElement)).toBe(true)
    await list.findAll('a').find((a) => a.text() === t('nav.groups.viewers'))!.trigger('click')
    await flushPromises()
    expect(push).toHaveBeenCalledWith('/viewers')
    expect(navOpened.path).toBe('/viewers')
    expect(wrapper.find('.drop').exists()).toBe(false)
    expect(document.activeElement).toBe(wrapper.get('button.seg').element)
  })

  it('closes on Esc, on a press elsewhere and when the focus leaves', async () => {
    const { wrapper } = await at('/checkin')
    const list = await open(wrapper, 1)
    const esc = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
    list.get('a').element.dispatchEvent(esc)
    await flushPromises()
    expect(wrapper.find('.drop').exists()).toBe(false)
    // An open drawer leaves an Esc that was handled alone.
    expect(esc.defaultPrevented).toBe(true)
    expect(document.activeElement).toBe(wrapper.findAll('button.seg')[1]!.element)

    await open(wrapper, 1)
    document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }))
    await flushPromises()
    expect(wrapper.find('.drop').exists()).toBe(false)

    const other = document.body.appendChild(document.createElement('button'))
    await open(wrapper, 1)
    other.focus()
    await flushPromises()
    expect(wrapper.find('.drop').exists()).toBe(false)
    other.remove()
  })

  it('counts what waits: in the other groups beside the first part, said so, and by each choice in a list', async () => {
    const counts = { '/songs': 3, '/redemptions': 2 }
    const { wrapper } = await at('/songs', { counts })
    const first = wrapper.get('button.seg')
    const elsewhere = t('nav.pendingElsewhere', { n: 2 })
    expect(first.get('.pending-count').text()).toBe('2')
    expect(first.get('.pending-count').attributes('title')).toBe(elsewhere)
    expect(first.get('.sr-only').text()).toBe(elsewhere)
    const song = (await open(wrapper, 0)).findAll('a').find((a) => a.text().startsWith(t('nav.groups.song')))!
    expect(song.get('.pending-count').text()).toBe('3')
  })
})
