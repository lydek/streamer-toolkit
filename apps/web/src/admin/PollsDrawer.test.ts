// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import limits from '../api/limits.json'
import { errorMessage, i18n } from '../i18n'
import { ApiError } from './api'
import { useDrawer } from './drawer'
import { HOME_DRAWER } from './homeDrawer'
import PollsDrawer from './PollsDrawer.vue'
import { testRouter } from './testRouter'

const { client, live } = vi.hoisted(() => ({ client: { GET: vi.fn(), POST: vi.fn() }, live: { hear: undefined as undefined | ((msg: unknown) => void) } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))
vi.mock('./liveState', async (original) => ({
  ...(await original<typeof import('./liveState')>()),
  useLiveEvents: (_: number, onMessage: (msg: unknown) => void) => void (live.hear = onMessage),
}))

const t = i18n.global.t
const ok = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) })
const refused = (code: string) => ({ error: { code }, response: new Response(null, { status: 400 }) })
const poll = (id: string, status: string, endsIn = 60_000) => ({ poll: { id, title: `題目 ${id}`, status, endsAt: new Date(Date.now() + endsIn).toISOString(), choices: [] }, prediction: null })
const saved = ['a', 'b', 'c', 'd'].map((title) => ({ title, choices: ['1', '2'], seconds: 60 }))

let contest: unknown
const notify = vi.fn()
beforeEach(() => {
  contest = { poll: null, prediction: null }
  notify.mockReset()
  client.POST.mockReset()
  client.GET.mockReset().mockImplementation(async (path: string) => (path === '/api/admin/polls' ? (contest === undefined ? refused('polls.unavailable') : ok(contest)) : ok(saved)))
})
enableAutoUnmount(afterEach)
afterEach(async () => {
  await useDrawer().close()
})

async function open() {
  const busy = ref(false)
  // As home's: the action's failure is told, never thrown on.
  const run = async (action: () => Promise<unknown>) => {
    busy.value = true
    await action().catch((e) => notify(errorMessage((e as ApiError).code), true))
    busy.value = false
  }
  const w = mount(PollsDrawer, {
    props: { title: '投票' },
    attachTo: document.body,
    global: {
      plugins: [testRouter(), i18n, OpenVue],
      provide: { [HOME_DRAWER as symbol]: { notice: ref(), busy, run, notify, failed: vi.fn() } },
      stubs: { AppDrawer: { template: '<div><slot name="now" /></div>' } },
    },
  })
  await flushPromises()
  const button = (label: string) => w.findAll('button').find((b) => b.text() === label)
  const template = (title: string, start = 'polls.start') => w.get(`[aria-label="${t('app.labelled', { label: t(start), value: title })}"]`)
  return { w, button, template }
}
const posts = () => client.POST.mock.calls.map(([path, init]) => [path, init?.params?.path?.id ?? init?.body?.title])

it('starts a saved poll or a quick one of two options, and moves the focus off the button', async () => {
  const { w, button, template } = await open()
  expect(w.text()).toContain(t('polls.none.poll'))
  // The first three; the full page has them all.
  expect(w.findAll('li').map((li) => li.get('.name').text())).toEqual(['a', 'b', 'c'])
  client.POST.mockResolvedValueOnce(ok(poll('p1', 'active')))
  const start = template('b')
  ;(start.element as HTMLElement).focus()
  await start.trigger('click', { detail: 1 })
  await flushPromises()
  expect(posts()).toEqual([['/api/admin/polls', 'b']])
  expect(notify).toHaveBeenLastCalledWith(t('polls.started'), false)
  expect(w.get('[data-poll]').text()).toContain('題目 p1')
  expect(document.activeElement).toBe(w.get('[data-poll]').element)
  // The double click's second press would end what the first one started.
  await template('b', 'polls.replace').trigger('click', { detail: 2 })
  await flushPromises()
  expect(posts()).toHaveLength(1)

  live.hear!({ type: 'twitch.contest', payload: poll('p1', 'completed') })
  await flushPromises()
  const [question, first, second] = w.findAll('form input')
  expect(question.attributes('maxlength')).toBe(`${limits.polls.titleMax}`)
  expect(first.attributes('maxlength')).toBe(`${limits.polls.choiceMax}`)
  await question.setValue(' 晚餐？ ')
  await first.setValue('拉麵')
  await second.setValue('咖哩 ')
  expect(button(t('polls.replace'))).toBeUndefined()
  client.POST.mockResolvedValueOnce(ok(poll('p2', 'active')))
  await w.get('form').trigger('submit')
  await flushPromises()
  expect(client.POST).toHaveBeenLastCalledWith('/api/admin/polls', { body: { title: '晚餐？', choices: ['拉麵', '咖哩'], seconds: 120 } })
  expect(w.findAll('form input').map((i) => (i.element as HTMLInputElement).value)).toEqual(['', '', ''])
})

it('ends the running poll before starting another, and says so when the other one then does not start', async () => {
  contest = poll('p1', 'active')
  const { w, template } = await open()
  client.POST.mockResolvedValueOnce(ok(poll('p1', 'terminated'))).mockResolvedValueOnce(ok(poll('p2', 'active')))
  await template('a', 'polls.replace').trigger('click', { detail: 1 })
  await flushPromises()
  expect(posts()).toEqual([['/api/admin/polls/{id}/end', 'p1'], ['/api/admin/polls', 'a']])
  expect(notify).toHaveBeenLastCalledWith(t('polls.started'), false)

  client.POST.mockResolvedValueOnce(ok(poll('p2', 'terminated'))).mockResolvedValueOnce(refused('polls.refused'))
  await template('a', 'polls.replace').trigger('click', { detail: 1 })
  await flushPromises()
  expect(notify).toHaveBeenLastCalledWith(t('polls.replaceFailed', { title: '題目 p2', reason: errorMessage('polls.refused') }), true)
  expect(w.get('[data-poll]').text()).toContain(t('polls.status.terminated'))
  expect(template('a').text()).toBe(t('polls.start'))
})

it('does not start another while the running one cannot be ended, unless its time is up', async () => {
  contest = poll('p1', 'active')
  const { w, template } = await open()
  client.POST.mockResolvedValueOnce(refused('polls.refused'))
  await template('a', 'polls.replace').trigger('click', { detail: 1 })
  await flushPromises()
  expect(posts()).toEqual([['/api/admin/polls/{id}/end', 'p1']])
  expect(notify).toHaveBeenLastCalledWith(errorMessage('polls.refused'), true)
  expect(w.get('[data-poll]').text()).toContain(t('polls.running'))

  live.hear!({ type: 'twitch.contest', payload: poll('p1', 'active', -1000) })
  client.POST.mockResolvedValueOnce(refused('polls.refused')).mockResolvedValueOnce(ok(poll('p2', 'active')))
  await template('a', 'polls.replace').trigger('click', { detail: 1 })
  await flushPromises()
  expect(posts().at(-1)).toEqual(['/api/admin/polls', 'a'])
  expect(w.get('[data-poll]').text()).toContain('題目 p2')
})

it('ends the running poll, and says why the polls cannot be read', async () => {
  contest = undefined
  const { w, button } = await open()
  expect(w.get('[role="alert"] span').text()).toBe(errorMessage('polls.unavailable'))
  expect(w.text()).not.toContain(t('polls.none.poll'))

  live.hear!({ type: 'twitch.contest', payload: poll('p1', 'active') })
  await flushPromises()
  expect(w.find('[role="alert"]').exists()).toBe(false)
  client.POST.mockResolvedValueOnce(ok(poll('p1', 'terminated')))
  ;(button(t('polls.end'))!.element as HTMLElement).focus()
  await button(t('polls.end'))!.trigger('click')
  await flushPromises()
  expect(button(t('polls.end'))).toBeUndefined()
  expect(document.activeElement).toBe(w.get('#polls-drawer-new').element)
})

it('still says that the running poll ended when another one came on live before the new one failed', async () => {
  contest = poll('p1', 'active')
  const { template } = await open()
  let fail!: (answer: unknown) => void
  client.POST.mockResolvedValueOnce(ok(poll('p1', 'terminated'))).mockReturnValueOnce(new Promise((done) => (fail = done)))
  await template('a', 'polls.replace').trigger('click', { detail: 1 })
  await flushPromises()
  live.hear!({ type: 'twitch.contest', payload: poll('p2', 'active') })
  fail(refused('twitch.unavailable'))
  await flushPromises()
  expect(notify).toHaveBeenLastCalledWith(t('polls.replaceFailed', { title: '題目 p1', reason: errorMessage('twitch.unavailable') }), true)
})

it('keeps a question typed while the last one is on its way', async () => {
  const { w } = await open()
  const [title, one, two] = w.findAll('input')
  await title!.setValue('第一題')
  await one!.setValue('是')
  await two!.setValue('否')
  let done!: (answer: unknown) => void
  client.POST.mockReturnValueOnce(new Promise((resolve) => (done = resolve)))
  await w.get('form').trigger('submit')
  await title!.setValue('第二題')
  done(ok(poll('p1', 'active')))
  await flushPromises()
  expect(w.findAll('input').map((i) => i.element.value)).toEqual(['第二題', '是', '否'])
})

it('says why Twitch cannot be asked even when the Host had kept a poll, until a newer one is heard', async () => {
  let answer!: (a: unknown) => void
  const read = client.GET.getMockImplementation()!
  client.GET.mockImplementation((path: string) => (path === '/api/admin/polls' ? new Promise((resolve) => (answer = resolve)) : read(path)))
  const { w } = await open()
  const snapshot = (c: unknown) => live.hear!({ type: 'snapshot', payload: { 'twitch.contest': [{ payload: c }] } })
  snapshot(poll('old', 'completed'))
  answer(refused('polls.unavailable'))
  await flushPromises()
  expect(w.text()).toContain('題目 old')
  expect(w.get('[role="alert"] span').text()).toBe(errorMessage('polls.unavailable'))
  // After a reconnect.
  snapshot(poll('new', 'active'))
  await flushPromises()
  expect(w.text()).toContain('題目 new')
  expect(w.find('[role="alert"]').exists()).toBe(false)
})

it('moves the focus off 結束 when the poll ends by itself', async () => {
  contest = poll('p1', 'active')
  const { w, button } = await open()
  ;(button(t('polls.end'))!.element as HTMLElement).focus()
  live.hear!({ type: 'twitch.contest', payload: poll('p1', 'completed') })
  await flushPromises()
  expect(document.activeElement).toBe(w.get('#polls-drawer-new').element)
})
