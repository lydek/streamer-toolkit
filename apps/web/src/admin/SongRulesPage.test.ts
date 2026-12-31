// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import Select from 'openvue/select'
import SongRulesPage from './SongRulesPage.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const fail = (code: string) => Promise.resolve({ error: { code }, response: new Response(null, { status: 400 }) })

const replies = {
  queued: '{觀眾} 點了「{歌名}」',
  random_queued: 'rq',
  random_none: 'rn',
  review: 'r',
  not_found: 'n',
  several: 's',
  not_open: 'o',
  already_queued: 'a',
  full: 'f',
  too_many: 'm',
  cooldown: 'c',
  blocked: 'b',
}
type Rules = {
  fuzzy: boolean
  per_viewer: number
  same_song_days: number
  blocked: string[]
  reward_id: string | null
  random_reward_id: string | null
  random_days: number
  favor_old: boolean
  hints: boolean
}
let rules: Rules
const rewards = [
  { id: 'r-own', title: '點歌', manageable: true },
  { id: 'r-dash', title: '舊點歌', manageable: false },
]

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  rules = {
    fuzzy: true,
    per_viewer: 2,
    same_song_days: 3,
    blocked: ['troll'],
    reward_id: null,
    random_reward_id: 'r-gone',
    random_days: 7,
    favor_old: true,
    hints: true,
  }
  // jsdom has no layout, so the tabs have nothing to watch.
  vi.stubGlobal('ResizeObserver', class {
    observe() {}
    unobserve() {}
    disconnect() {}
  })
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(
      path === '/api/admin/song-list'
        ? { songs: [], categories: [{ id: 'c1', name: '華語', requestable: true, songs: 3 }, { id: 'c2', name: '待練', requestable: false, songs: 1 }] }
        : path === '/api/admin/rewards'
          ? rewards
          : path === '/api/admin/viewers'
            ? { items: [] }
            : { rules, replies },
    )) as never)
})
enableAutoUnmount(afterEach)
beforeAll(() => {
  // jsdom has no modal dialogs.
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
})
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  toastAdd.mockReset()
})

async function open() {
  const w = mount(SongRulesPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return w
}
/** The names are behind their count. */
const showBlocked = async (w: Awaited<ReturnType<typeof open>>, n: number) => {
  const count = w.findAll('button').find((b) => b.text() === t('songRules.blockedCount', { n }))!
  count.element.focus()
  await count.trigger('click')
  await flushPromises()
}

it('saves a switched rule and a changed reply with the whole form', async () => {
  const put = vi.spyOn(client, 'PUT').mockImplementation(((_: string, { body }: { body: unknown }) => ok(body)) as never)
  const w = await open()
  await w.get('[aria-labelledby="sr-fuzzy"]').trigger('click')
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/song-rules', { body: { rules: { ...rules, fuzzy: false }, replies } })
  const reply = w.get('#sr-reply-cooldown')
  await reply.setValue('{歌名} 剛唱過')
  await reply.trigger('blur')
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/song-rules', {
    body: { rules: { ...rules, fuzzy: false }, replies: { ...replies, cooldown: '{歌名} 剛唱過' } },
  })
})

it('adds and removes a blocked viewer, keeping the names the Host saved', async () => {
  // What was sent, as it was then (the page goes on with the same form).
  const sent: string[][] = []
  vi.spyOn(client, 'PUT').mockImplementation(((_: string, { body }: { body: { rules: typeof rules } }) => {
    sent.push([...body.rules.blocked])
    return ok({ ...body, rules: { ...body.rules, blocked: body.rules.blocked.map((n) => n.replace(/^@/, '')) } })
  }) as never)
  const w = await open()
  await showBlocked(w, 1)
  await w.get('#sr-blocked').setValue(' @小黑 ')
  await w.get('form.add-name').trigger('submit')
  await flushPromises()
  expect(sent.at(-1)).toEqual(['troll', '@小黑'])
  expect(w.findAll('.names li').map((li) => li.text())).toEqual(['小黑', 'troll'])
  await w.get(`[aria-label="${t('songRules.unblock', { name: 'troll' })}"]`).trigger('click')
  await flushPromises()
  expect(sent.at(-1)).toEqual(['小黑'])
})

it('opens or closes a category to requests', async () => {
  const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok({})) as never)
  const w = await open()
  expect(w.get('[data-category="c1"]').attributes('aria-pressed')).toBe('true')
  await w.get('[data-category="c2"]').trigger('click')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/song-list/categories/{id}', { params: { path: { id: 'c2' } }, body: { name: '待練', requestable: true } })
})

it('shows why the Host refused and reads the saved rules again', async () => {
  vi.spyOn(client, 'PUT').mockImplementation((() => fail('songs.invalid_rules')) as never)
  const w = await open()
  const get = vi.mocked(client.GET)
  get.mockClear()
  await w.get('[aria-labelledby="sr-fuzzy"]').trigger('click')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: errorMessage('songs.invalid_rules') }))
  expect(get).toHaveBeenCalledWith('/api/admin/song-rules')
})

it('says a reward that skips the queue cannot refund a rejected request', async () => {
  rules.reward_id = 'r-own'
  Object.assign(rewards[0]!, { skip_queue: true })
  const w = await open()
  expect(w.get('#sr-reward_id-hint').text()).toBe(t('songRules.skipsQueue'))
  Object.assign(rewards[0]!, { skip_queue: false })
})

it('picks the song rewards, leaving out the other one, and says when Twitch will not refund one', async () => {
  const put = vi.spyOn(client, 'PUT').mockImplementation(((_: string, { body }: { body: unknown }) => ok(body)) as never)
  const w = await open()
  const picker = (key: string) => w.findAllComponents(Select).find((s) => s.props('ariaLabelledby') === `sr-${key}`)!
  const labels = (key: string) => (picker(key).props('options') as { label: string }[]).map((o) => o.label)
  expect(labels('reward_id')).toEqual([t('songRules.noReward'), '點歌', '舊點歌'])
  // A saved reward Twitch no longer lists stays, by its ID.
  expect(labels('random_reward_id')).toEqual([t('songRules.noReward'), '點歌', '舊點歌', 'r-gone'])
  picker('reward_id').vm.$emit('update:modelValue', 'r-dash')
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/song-rules', { body: { rules: { ...rules, reward_id: 'r-dash' }, replies } })
  expect(w.get('#sr-reward_id-hint').text()).toBe(t('songRules.notOurs'))
  expect(labels('random_reward_id')).toEqual([t('songRules.noReward'), '點歌', 'r-gone'])
})

it('shows 不使用 when a song reward is not set, and picking it saves null', async () => {
  const put = vi.spyOn(client, 'PUT').mockImplementation(((_: string, { body }: { body: unknown }) => ok(body)) as never)
  const w = await open()
  const picker = () => w.findAllComponents(Select).find((s) => s.props('ariaLabelledby') === 'sr-random_reward_id')!
  expect(w.get('[aria-labelledby="sr-reward_id"]').text()).toBe(t('songRules.noReward'))
  picker().vm.$emit('update:modelValue', 'none')
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/song-rules', { body: { rules: { ...rules, random_reward_id: null }, replies } })
  expect(w.get('[aria-labelledby="sr-random_reward_id"]').text()).toBe(t('songRules.noReward'))
})

it('saves the random cooldown and favouring old songs', async () => {
  const put = vi.spyOn(client, 'PUT').mockImplementation(((_: string, { body }: { body: unknown }) => ok(body)) as never)
  const w = await open()
  await w.get('[aria-labelledby="sr-old"]').trigger('click')
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/song-rules', { body: { rules: { ...rules, favor_old: false }, replies } })
  const days = w.get('#sr-random')
  await days.setValue('14')
  await days.trigger('blur')
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/song-rules', {
    body: { rules: { ...rules, favor_old: false, random_days: 14 }, replies },
  })
})

it('closes the blocked viewers on Esc and gives the focus back to their count', async () => {
  const w = await open()
  await showBlocked(w, 1)
  const box = w.get<HTMLInputElement>('#sr-blocked')
  box.element.focus()
  await w.get('dialog.blocked-dialog').trigger('cancel')
  await flushPromises()
  expect(w.find('#sr-blocked').exists()).toBe(false)
  expect(document.activeElement!.textContent).toBe(t('songRules.blockedCount', { n: 1 }))
})

it('keeps a name added while the save before it is still on its way', async () => {
  const sent: string[][] = []
  const answers: (() => void)[] = []
  vi.spyOn(client, 'PUT').mockImplementation(((_: string, { body }: { body: { rules: Rules } }) => {
    sent.push([...body.rules.blocked])
    const saved = { ...body, rules: { ...body.rules, blocked: [...body.rules.blocked] } }
    return new Promise((resolve) => answers.push(() => resolve(ok(saved))))
  }) as never)
  const w = await open()
  await showBlocked(w, 1)
  for (const n of ['Alice', 'Bob']) {
    await w.get('#sr-blocked').setValue(n)
    await w.get('form.add-name').trigger('submit')
  }
  await flushPromises()
  answers.shift()!()
  await flushPromises()
  answers.shift()!()
  await flushPromises()
  expect(sent).toEqual([
    ['troll', 'Alice'],
    ['troll', 'Alice', 'Bob'],
  ])
  expect(w.findAll('.names li').map((li) => li.text())).toEqual(['Bob', 'Alice', 'troll'])
})

it('keeps a change made while the save before it fails, and reads the rules again only after the last save', async () => {
  const sent: boolean[] = []
  const answers: (() => void)[] = []
  vi.spyOn(client, 'PUT').mockImplementation(((_: string, { body }: { body: { rules: Rules } }) => {
    sent.push(body.rules.favor_old)
    const fails = sent.length === 1
    return new Promise((resolve) => answers.push(() => resolve(fails ? fail('settings.save_failed') : ok(body))))
  }) as never)
  const w = await open()
  const get = vi.mocked(client.GET)
  get.mockClear()
  await w.get('[aria-labelledby="sr-fuzzy"]').trigger('click')
  await w.get('[aria-labelledby="sr-old"]').trigger('click')
  await flushPromises()
  answers.shift()!()
  await flushPromises()
  expect(get).not.toHaveBeenCalledWith('/api/admin/song-rules')
  answers.shift()!()
  await flushPromises()
  // The second save still carries the change made after the first.
  expect(sent).toEqual([true, false])
})

it('adds a name already blocked only once', async () => {
  const put = vi.spyOn(client, 'PUT').mockImplementation(((_: string, { body }: { body: unknown }) => ok(body)) as never)
  const w = await open()
  await showBlocked(w, 1)
  await w.get('#sr-blocked').setValue('@TROLL')
  await w.get('form.add-name').trigger('submit')
  await flushPromises()
  expect(put).not.toHaveBeenCalled()
  expect(w.findAll('.names li')).toHaveLength(1)
})

it('turns hints off, with a preview of how the overlay says one', async () => {
  const put = vi.spyOn(client, 'PUT').mockImplementation(((_: string, { body }: { body: unknown }) => ok(body)) as never)
  const w = await open()
  expect(w.get('[data-hint-preview]').text()).toBe(t('overlay.songs.hint', { title: t('songRules.hintSample'), days: 3 }))
  await w.get('[aria-labelledby="sr-hint"]').trigger('click')
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/song-rules', { body: { rules: { ...rules, hints: false }, replies } })
})

it('previews the hint in the overlay\'s language, not the window\'s', async () => {
  const said = t('overlay.songs.hint', { title: t('songRules.hintSample'), days: 3 })
  const files = import.meta.glob<object>('../locales/en/*.json', { eager: true, import: 'default' })
  i18n.global.setLocaleMessage('en' as 'zh-TW', Object.assign({}, ...Object.values(files)))
  i18n.global.locale.value = 'en' as 'zh-TW'
  try {
    const w = await open()
    expect(w.text()).toContain('Song')
    expect(w.get('[data-hint-preview]').text()).toBe(said)
  } finally {
    i18n.global.locale.value = 'zh-TW'
  }
})

it('lets the keyboard pass a long row of categories', async () => {
  const categories = Array.from({ length: 20 }, (_, i) => ({ id: `k${i}`, name: `分類${i}`, requestable: true, songs: 0 }))
  vi.mocked(client.GET).mockImplementation(((path: string) =>
    ok(path === '/api/admin/song-list' ? { songs: [], categories } : path === '/api/admin/rewards' ? rewards : { rules, replies })) as never)
  const w = mount(SongRulesPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  // The first ones, and the rest behind a button.
  expect(w.findAll('[data-category]')).toHaveLength(10)
  const more = w.get('[data-more-categories]')
  expect(more.text()).toBe(t('songList.moreCategories', { n: 10 }))
  await more.trigger('click')
  expect(w.findAll('[data-category]')).toHaveLength(20)
  await w.get('.skip-list').trigger('click')
  expect(document.activeElement?.textContent).toBe(t('shownList.end'))
})

it('puts a variable into the reply focused last, and offers only what that reply can fill in', async () => {
  const put = vi.spyOn(client, 'PUT').mockImplementation(((_: string, { body }: { body: unknown }) => ok(body)) as never)
  const w = await open()
  const reply = w.get<HTMLInputElement>('#sr-reply-already_queued')
  const chip = (v: string) => w.get<HTMLButtonElement>(`[data-var="${v}"]`)
  expect(chip('position').element.disabled, 'the first reply has a place').toBe(false)
  await reply.trigger('focus')
  reply.element.setSelectionRange(1, 1)
  expect(chip('position').element.disabled).toBe(true)
  await chip('title').trigger('click')
  expect(reply.element.value).toBe('a{歌名}')
  await reply.trigger('blur')
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/song-rules', { body: { rules, replies: { ...replies, already_queued: 'a{歌名}' } } })
})
