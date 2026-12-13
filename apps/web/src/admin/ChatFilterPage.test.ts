// @vitest-environment jsdom
// 聊天過濾: rules and lists read from and saved to the Host; what is not built yet stays grey.
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import ToastService from 'openvue/toastservice'
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import ChatFilterPage from './ChatFilterPage.vue'
import { testRouter } from './testRouter'

const { client } = vi.hoisted(() => ({ client: { GET: vi.fn(), PUT: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))

const t = i18n.global.t
const ok = (data: unknown) => Promise.resolve({ data, response: new Response(null, { status: 200 }) })
const off = { enabled: false }
const saved = () => ({
  terms: { ...off },
  links: { ...off },
  repeats: { ...off, seconds: 30, times: 3 },
  emotes: { ...off, count: 15 },
  caps: { ...off, count: 10 },
  chars: { ...off, count: 12 },
  blocked_terms: ['買粉'],
  allowed_urls: [] as string[],
})

beforeAll(() => vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} })))
beforeEach(() => {
  client.GET.mockReset().mockImplementation((path: string) => ok(path === '/api/admin/chat-filter' ? saved() : []))
  client.PUT.mockReset().mockImplementation((_: string, { body }: { body: unknown }) => ok(JSON.parse(JSON.stringify(body))))
})

async function page() {
  const router = testRouter([{ path: '/chat-filter', component: ChatFilterPage }])
  await router.push('/chat-filter')
  const w = mount({ template: '<RouterView />' }, { global: { plugins: [router, i18n, OpenVue, ToastService] }, attachTo: document.body })
  await flushPromises()
  return w
}
const sent = () => client.PUT.mock.calls.at(-1)![1].body

describe('聊天過濾', () => {
  it('shows every rule off, deleting only, with the rest greyed', async () => {
    const w = await page()
    const switches = w.findAll('[role="switch"]')
    expect(switches).toHaveLength(6)
    expect(switches.map((s) => (s.element as HTMLInputElement).checked)).toEqual(Array(6).fill(false))
    expect(w.findAll('.p-select.p-disabled')).toHaveLength(6)
    expect(w.text()).toContain(t('chatFilter.termsCount', { n: 1 }))
    for (const label of [t('chatFilter.change'), t('chatFilter.open')]) expect(w.findAll('button').find((b) => b.text() === label)!.attributes('disabled')).toBeDefined()
    expect(w.get('.unbuilt').attributes('aria-disabled')).toBe('true')
    w.unmount()
  })

  it('saves a switch at once, and adds and removes list entries', async () => {
    const w = await page()
    await w.get('[data-rule="links"] [role="switch"]').trigger('change')
    await flushPromises()
    expect(sent().links).toEqual({ enabled: true })

    const [terms, urls] = w.findAll('.cf-add')
    await urls!.get('input').setValue('instagram.com')
    await urls!.trigger('submit')
    await flushPromises()
    expect(sent().allowed_urls).toEqual(['instagram.com'])
    expect((urls!.get('input').element as HTMLInputElement).value).toBe('')

    await w.get(`[aria-label="${t('chatFilter.removeItem', { item: '買粉' })}"]`).trigger('click')
    await flushPromises()
    expect(sent().blocked_terms).toEqual([])
    // Focus goes to the card's box once the last tag is gone.
    expect(document.activeElement).toBe(terms!.get('input').element)
    w.unmount()
  })

  it('writes one at a time, so an older answer never undoes a newer change', async () => {
    const w = await page()
    const answers: (() => void)[] = []
    client.PUT.mockImplementation((_: string, { body }: { body: unknown }) => new Promise((done) => answers.push(() => done(ok(JSON.parse(JSON.stringify(body)))))))
    const urls = w.findAll('.cf-add')[1]!
    await urls.get('input').setValue('instagram.com')
    await urls.trigger('submit')
    await flushPromises()
    await w.get('[data-rule="links"] [role="switch"]').trigger('change')
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledTimes(1)

    answers[0]!()
    await flushPromises()
    expect(sent()).toMatchObject({ links: { enabled: true }, allowed_urls: ['instagram.com'] })
    answers[1]!()
    await flushPromises()
    expect((w.get('[data-rule="links"] [role="switch"]').element as HTMLInputElement).checked).toBe(true)
    expect(w.findAll('.chip').map((c) => c.text())).toContain('instagram.com ×')
    w.unmount()
  })

  it('a refused entry stays in the box, and the list shows what is saved', async () => {
    const w = await page()
    client.PUT.mockResolvedValue({ error: { code: 'chat_filter.invalid_term' }, response: new Response(null, { status: 400 }) })
    const terms = w.findAll('.cf-add')[0]!
    await terms.get('input').setValue('**')
    await terms.trigger('submit')
    await flushPromises()
    expect((terms.get('input').element as HTMLInputElement).value).toBe('**')
    expect(w.findAll('.chip').map((c) => c.text())).toEqual(['買粉 ×'])
    w.unmount()
  })
})
