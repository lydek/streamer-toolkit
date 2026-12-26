// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import BotGreetingsPage from './BotGreetingsPage.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const saved = () => ({
  follow: { enabled: true, message: '謝謝 {觀眾} 的追隨' },
  first_chat: { enabled: false, message: '歡迎 {觀眾}' },
  returning: { enabled: true, message: '{觀眾} 歡迎回來', post: false, days: 7 },
  sub: { enabled: true, message: '感謝訂閱' },
  bits: { enabled: true, small: '小', medium: '中', large: '大' },
  raid: { enabled: true, message: '感謝 {數量} 人' },
})

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.spyOn(client, 'GET').mockImplementation((() => ok(saved())) as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  toastAdd.mockReset()
})

async function open() {
  const w = mount(BotGreetingsPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return w
}
const toggle = (w: Awaited<ReturnType<typeof open>>, row: string) =>
  w.get(`[aria-label="${t('bot.greetings.enabled', { name: t(`bot.greetings.${row}.name`) })}"]`)

it('shows each greeting as saved, and saves every change at once', async () => {
  const put = vi.fn((_: string, init: { body: unknown }) => ok(init.body))
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const w = await open()
  expect((w.get('#greet-follow').element as HTMLInputElement).value).toBe('謝謝 {觀眾} 的追隨')
  expect((toggle(w, 'firstChat').element as HTMLInputElement).checked).toBe(false)

  await toggle(w, 'firstChat').trigger('change')
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/bot/greetings', { body: { ...saved(), first_chat: { enabled: true, message: '歡迎 {觀眾}' } } })

  await w.get('#greet-raid').setValue('謝謝揪團')
  await w.get('#greet-raid').trigger('change')
  await flushPromises()
  expect((put.mock.lastCall![1] as { body: { raid: unknown } }).body.raid).toEqual({ enabled: true, message: '謝謝揪團' })

  // 回訪: post instead of only tagging.
  await w.findAll('.p-togglebutton').find((b) => b.text() === t('bot.greetings.returning.modes.say'))!.trigger('click')
  await flushPromises()
  expect((put.mock.lastCall![1] as { body: { returning: { post: boolean } } }).body.returning.post).toBe(true)
})

it('keeps what is typed while a change is still being saved', async () => {
  let answer = () => {}
  vi.spyOn(client, 'PUT').mockImplementation(((_: string, init: { body: unknown }) => {
    const sent = JSON.parse(JSON.stringify(init.body)) as unknown
    return new Promise((resolve) => (answer = () => resolve(ok(sent))))
  }) as never)
  const w = await open()
  await w.get('#greet-sub').setValue('感謝')
  await w.get('#greet-sub').trigger('change')
  await w.get('#greet-sub').setValue('感謝，歡迎你')
  answer()
  await flushPromises()
  expect((w.get('#greet-sub').element as HTMLInputElement).value).toBe('感謝，歡迎你')
})

it('puts one message back to the default and takes that back, saving both; typing lets go of the old words', async () => {
  const put = vi.fn((_: string, init: { body: unknown }) => ok(init.body))
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const w = await open()
  const field = () => w.get<HTMLInputElement>('#greet-follow')
  const name = { name: t('bot.greetings.follow.name') }
  const press = async (key: string) => {
    await w.get(`[aria-label="${t(`bot.greetings.${key}`, name)}"]`).trigger('click')
    await flushPromises()
  }
  const sent = () => (put.mock.lastCall![1] as { body: { follow: { message: string } } }).body.follow.message
  const standard = t('bot.greetings.follow.example')

  await press('resetFor')
  expect([field().element.value, sent()]).toEqual([standard, standard])
  await press('takeBackFor')
  expect([field().element.value, sent()]).toEqual(['謝謝 {觀眾} 的追隨', '謝謝 {觀眾} 的追隨'])

  // Typed by hand to the default: nothing to reset or take back, and the button leaves the Tab order.
  await press('resetFor')
  await field().setValue('別的')
  await field().setValue(standard)
  const idle = w.get(`[aria-label="${t('bot.greetings.resetFor', name)}"]`)
  expect([idle.attributes('aria-hidden'), idle.attributes('tabindex')]).toEqual(['true', '-1'])
})

it('says why a change was refused and shows what is saved again', async () => {
  vi.spyOn(client, 'PUT').mockImplementation((() =>
    Promise.resolve({ error: { code: 'bot.invalid_greetings' }, response: new Response(null, { status: 400 }) })) as never)
  const w = await open()
  await w.get('#greet-sub').setValue('')
  await w.get('#greet-sub').trigger('change')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: errorMessage('bot.invalid_greetings') }))
  expect((w.get('#greet-sub').element as HTMLInputElement).value).toBe('感謝訂閱')
})

it('inserts a chip into the field focused last and saves it; only cheers and raids offer the amount', async () => {
  const put = vi.fn((_: string, init: { body: unknown }) => ok(init.body))
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const w = await open()
  const chip = (v: string) => w.get(`[data-var="${v}"]`)
  expect(chip('amount').attributes('disabled')).toBeDefined()

  await w.get('#greet-bits-mid').trigger('focus')
  await chip('amount').trigger('click')
  await flushPromises()
  expect((put.mock.lastCall![1] as { body: { bits: { medium: string } } }).body.bits.medium).toBe('中{數量}')

  await w.get('#greet-sub').trigger('focus')
  expect(chip('amount').attributes('disabled')).toBeDefined()
  await chip('user').trigger('click')
  await flushPromises()
  expect((put.mock.lastCall![1] as { body: { sub: { message: string } } }).body.sub.message).toBe('感謝訂閱{觀眾}')
})

it('shows a greeting filled in as a toast, with a sample number only for cheers and raids', async () => {
  const post = vi.fn((_: string, init: { body: { template: string; amount?: number } }) =>
    ok({ text: `填好 ${init.body.amount ?? ''}`, left: init.body.template === '小' ? ['{x}'] : [] }))
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  const w = await open()
  await w.get('[data-try="greet-raid"]').trigger('click')
  await flushPromises()
  expect(post).toHaveBeenLastCalledWith('/api/admin/bot/preview', { body: { template: '感謝 {數量} 人', viewer: t('bot.try.sampleViewer'), amount: 8 } })
  expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ severity: 'info', summary: '填好 8' }))
  await w.get('[data-try="greet-bits-small"]').trigger('click')
  await flushPromises()
  expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ severity: 'warn', summary: '填好 50' }))
  await w.get('[data-try="greet-follow"]').trigger('click')
  await flushPromises()
  expect((post.mock.lastCall![1] as { body: { amount?: number } }).body.amount).toBeUndefined()
})

it('saves a number of days typed and left with the mouse', async () => {
  // The body as it was when sent: the object itself changes afterwards.
  let sent: { returning: { days: number } } | undefined
  vi.spyOn(client, 'PUT').mockImplementation(((_: string, init: { body: unknown }) => {
    sent = JSON.parse(JSON.stringify(init.body)) as typeof sent
    return ok(sent)
  }) as never)
  const w = await open()
  const days = () => w.get<HTMLInputElement>(`input[aria-label="${t('bot.greetings.returning.daysLabel')}"]`)
  // Typed and then left: the field settles its value only after it says it was left.
  days().element.value = '30'
  await days().trigger('blur')
  await flushPromises()
  expect(sent?.returning.days).toBe(30)
  // Cleared, it goes back to the number it had.
  await days().setValue('')
  await days().trigger('blur')
  await flushPromises()
  expect(sent?.returning.days).toBe(30)
  expect(days().element.value).toBe('30')
})

it('sends one save at a time, in order', async () => {
  const sent: { sub: { message: string } }[] = []
  const answers: (() => void)[] = []
  vi.spyOn(client, 'PUT').mockImplementation(((_: string, init: { body: unknown }) => {
    const body = JSON.parse(JSON.stringify(init.body)) as (typeof sent)[number]
    sent.push(body)
    return new Promise((resolve) => answers.push(() => resolve(ok(body))))
  }) as never)
  const w = await open()
  await w.get('#greet-sub').setValue('一')
  await w.get('#greet-sub').trigger('change')
  await flushPromises()
  await w.get('#greet-sub').setValue('二')
  await w.get('#greet-sub').trigger('change')
  await flushPromises()
  expect(sent.map((s) => s.sub.message)).toEqual(['一'])
  answers[0]!()
  await flushPromises()
  expect(sent.map((s) => s.sub.message)).toEqual(['一', '二'])
})

it('keeps what is typed while the saved greetings are read again after a refusal', async () => {
  vi.spyOn(client, 'PUT').mockImplementation((() =>
    Promise.resolve({ error: { code: 'bot.invalid_greetings' }, response: new Response(null, { status: 400 }) })) as never)
  const w = await open()
  let answer = () => {}
  vi.spyOn(client, 'GET').mockImplementation((() => new Promise((resolve) => (answer = () => resolve(ok(saved()))))) as never)
  await w.get('#greet-sub').setValue('')
  await w.get('#greet-sub').trigger('change')
  await flushPromises()
  await w.get('#greet-sub').setValue('謝謝')
  answer()
  await flushPromises()
  expect((w.get('#greet-sub').element as HTMLInputElement).value).toBe('謝謝')
})

it('puts back only the refused change, not another one made meanwhile', async () => {
  const bodies: ReturnType<typeof saved>[] = []
  let answer = () => {}
  vi.spyOn(client, 'PUT').mockImplementation(((_: string, { body }: { body: ReturnType<typeof saved> }) => {
    bodies.push(JSON.parse(JSON.stringify(body)))
    if (bodies.length > 1) return ok(body)
    return new Promise((resolve) => (answer = () => resolve({ error: { code: 'bot.invalid_greetings' }, response: new Response(null, { status: 400 }) })))
  }) as never)
  const w = await open()
  await w.get('#greet-sub').setValue('')
  await w.get('#greet-sub').trigger('change')
  await flushPromises()
  await w.get('#greet-follow').setValue('哈囉')
  await w.get('#greet-follow').trigger('change')
  answer()
  await flushPromises()
  expect(bodies[1]).toMatchObject({ sub: { message: '感謝訂閱' }, follow: { message: '哈囉' } })
  expect((w.get('#greet-sub').element as HTMLInputElement).value).toBe('感謝訂閱')
  expect((w.get('#greet-follow').element as HTMLInputElement).value).toBe('哈囉')
})
