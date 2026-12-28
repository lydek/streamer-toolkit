// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import BotCommandsPage from './BotCommandsPage.vue'
import { setTwitchOverview } from './status'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const taken = () =>
  Promise.resolve({ error: { code: 'commands.taken', module: 'counter', label: '死亡次數' }, response: new Response(null, { status: 409 }) })

const command = { id: 'c1', name: 'discord', allowed: 'subscriber', reply: '歡迎加入 <b>Discord</b>', more: [], cooldown_seconds: 30, viewer_cooldown_seconds: 0, enabled: true }
let list: unknown[]
let others: unknown[]

beforeAll(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
})
beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  list = [command]
  others = []
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(path === '/api/admin/bot/status' ? { dropped: 2 } : path === '/api/admin/bot/other-commands' ? others : list)) as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  toastAdd.mockReset()
  setTwitchOverview(undefined)
})

async function open(part?: 'others') {
  const w = mount(BotCommandsPage, { props: { part }, global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return w
}
const button = (w: Awaited<ReturnType<typeof open>>, label: string) => w.findAll('button').find((b) => b.text() === label)!

it('shows no empty list while the commands are being read, and a retry when they cannot be', async () => {
  const pending: ((v: unknown) => void)[] = []
  const refused = { error: { code: 'internal' }, response: new Response(null, { status: 500 }) }
  const get = vi.spyOn(client, 'GET').mockImplementation((() => new Promise((r) => pending.push(r))) as never)
  const w = mount(BotCommandsPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  expect(w.text()).toContain(t('app.loading'))
  expect(w.find('.empty').exists()).toBe(false)

  for (const answer of pending) answer(refused)
  await flushPromises()
  const retry = w.get('[role="alert"] button')
  expect(retry.text()).toBe(t('loadFailed.retry'))
  expect(w.find('.empty').exists()).toBe(false)

  get.mockImplementation(((path: string) => ok(path === '/api/admin/bot/other-commands' ? [] : path === '/api/admin/bot/status' ? { dropped: 0 } : [command])) as never)
  await retry.trigger('click')
  await flushPromises()
  expect(w.find('[role="alert"]').exists()).toBe(false)
  expect(w.find('[data-command="c1"]').exists()).toBe(true)
})

it('lists the commands with their reply as text, and says how many messages were dropped', async () => {
  const w = await open()
  const row = w.get('[data-command="c1"]')
  expect(row.text()).toContain('!discord')
  expect(row.get('.reply').text()).toBe('歡迎加入 <b>Discord</b>')
  expect(row.find('.reply b').exists()).toBe(false)
  expect(row.text()).toContain(t('commands.allowed.subscriber'))
  expect(row.text()).toContain(t('bot.seconds', { n: 30 }))
  expect(w.get('[data-dropped]').text()).toBe(t('bot.dropped', { n: 2 }))
})

it('adds a command, saying which feature already has the name', async () => {
  const post = vi.fn((): Promise<unknown> => taken())
  // On a slow machine the form also asks what the reply would become.
  vi.spyOn(client, 'POST').mockImplementation(((path: string, init: unknown) =>
    path === '/api/admin/bot/preview' ? ok({ text: '', left: [] }) : (post as (...args: unknown[]) => unknown)(path, init)) as never)
  const w = await open()
  await button(w, t('bot.commands.add')).trigger('click')
  await w.get('#cmd-name').setValue('!死亡')
  await w.get('#cmd-reply').setValue('死了 {計數:死亡次數} 次')
  await w.get('#cmd-form').trigger('submit')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/bot/commands', {
    body: { name: '!死亡', reply: '死了 {計數:死亡次數} 次', more: [], allowed: 'everyone', cooldown_seconds: 30, viewer_cooldown_seconds: 0, enabled: true },
  })
  expect(w.get('.command-dialog [role="alert"]').text()).toBe(t('errors.commands.taken', { feature: t('modules.names.counter'), label: '死亡次數' }))

  post.mockImplementation(() => ok({ ...command, id: 'c2', name: 'death' }))
  list = [command, { ...command, id: 'c2', name: 'death' }]
  await w.get('#cmd-name').setValue('death')
  await w.get('#cmd-form').trigger('submit')
  await flushPromises()
  // The new row's button takes the focus once the dialog has closed.
  expect(document.activeElement).toBe(w.get('[data-command="c2"] td:last-child button').element)
  expect(w.get('.command-dialog').attributes('open')).toBeUndefined()
})

it('shows the per-viewer cooldown when a command has one, and keeps it when saving', async () => {
  list = [{ ...command, viewer_cooldown_seconds: 3600 }]
  const put = vi.fn(() => ok(command))
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const w = await open()
  const each = t('bot.commands.perViewer', { time: t('bot.hours', { n: 1 }) })
  expect(w.get('[data-command="c1"]').text()).toContain(`${t('bot.seconds', { n: 30 })} · ${each}`)

  await w.get(`[aria-label="${t('bot.commands.editLabel', { name: 'discord' })}"]`).trigger('click')
  await w.get('#cmd-form').trigger('submit')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/bot/commands/{id}', {
    params: { path: { id: 'c1' } },
    body: expect.objectContaining({ cooldown_seconds: 30, viewer_cooldown_seconds: 3600 }),
  })
})

const switchOf = (w: Awaited<ReturnType<typeof open>>, name: string) =>
  w.get<HTMLInputElement>(`[aria-label="${t('bot.commands.enableLabel', { name })}"]`)

it('keeps every sentence of a reply: from the switch, and when one is changed, removed and brought back in the dialog', async () => {
  list = [{ ...command, more: ['乙', '丙'] }]
  const put = vi.fn<(...args: unknown[]) => unknown>(() => ok(command))
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const sent = () => (put.mock.lastCall![1] as { body: { reply: string; more: string[] } }).body
  const w = await open()
  await switchOf(w, 'discord').setValue(false)
  await flushPromises()
  expect(sent()).toMatchObject({ enabled: false, reply: command.reply, more: ['乙', '丙'] })

  await w.get(`[aria-label="${t('bot.commands.editLabel', { name: 'discord' })}"]`).trigger('click')
  // A variable goes into the sentence last typed in.
  const second = w.get<HTMLTextAreaElement>('#cmd-reply-1')
  second.element.focus()
  await second.trigger('focus')
  second.element.setSelectionRange(1, 1)
  await w.get('.command-dialog [data-var="user"]').trigger('click')
  await flushPromises()
  const texts = () => w.findAll<HTMLTextAreaElement>('.reply-lines textarea').map((a) => a.element.value)
  const changed = second.element.value
  expect(changed).not.toBe('乙')
  expect(texts()).toEqual([command.reply, changed, '丙'])

  // Removed, then asked about deleting the command and back: 復原 is still there.
  await w.get(`[aria-label="${t('bot.commands.removeLine', { n: 2 })}"]`).trigger('click')
  expect(texts()).toEqual([command.reply, '丙'])
  await w.get('.command-dialog .delete').trigger('click')
  await w.get('.command-dialog [autofocus]').trigger('click')
  await w.get('.reply-lines .undo').trigger('click')
  expect(texts()).toEqual([command.reply, changed, '丙'])
  await w.get('#cmd-form').trigger('submit')
  await flushPromises()
  expect(sent()).toMatchObject({ reply: command.reply, more: [changed, '丙'] })
})

it('puts a switch back to what is saved when the save fails', async () => {
  vi.spyOn(client, 'PUT').mockImplementation((() => taken()) as never)
  const w = await open()
  const input = switchOf(w, 'discord')
  expect(input.element.checked).toBe(true)
  await input.setValue(false)
  await flushPromises()
  expect(input.element.checked).toBe(true)
  // What the switch draws and announces, not only the checkbox under it.
  expect(input.attributes('aria-checked')).toBe('true')
})

it('keeps a switch changed while the dialog was opening when its command is edited', async () => {
  let release: (v: unknown) => void = () => {}
  const put = vi.fn((_: string, { body }: { body: typeof command }) => {
    list = [{ ...command, ...body }]
    return put.mock.calls.length === 1 ? new Promise((r) => (release = r)) : ok(command)
  })
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const w = await open()
  await switchOf(w, 'discord').setValue(false)
  await w.get(`[aria-label="${t('bot.commands.editLabel', { name: 'discord' })}"]`).trigger('click')
  release(await ok(command))
  await flushPromises()
  await w.get('#cmd-form').trigger('submit')
  await flushPromises()
  expect(put).toHaveBeenCalledTimes(2)
  expect(put.mock.lastCall![1].body.enabled).toBe(false)
})

it('puts a switch back when it was pressed while another row was saving', async () => {
  list = [command, { ...command, id: 'c2', name: 'lurk' }]
  let release: (v: unknown) => void = () => {}
  const put = vi.fn(() => new Promise((r) => (release = r)))
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const w = await open()
  await switchOf(w, 'discord').setValue(false)
  const other = switchOf(w, 'lurk')
  await other.setValue(false)
  expect(put).toHaveBeenCalledTimes(1)
  release({ data: command, response: new Response(null, { status: 200 }) })
  await flushPromises()
  expect(other.element.checked).toBe(true)
  expect(other.attributes('aria-checked')).toBe('true')
})

it('keeps the focus in the bulk bar when every command is ticked from it', async () => {
  list = [command, { ...command, id: 'c2', name: 'lurk' }]
  const w = await open()
  await w.get('[data-command="c1"] input[type="checkbox"]').setValue(true)
  const all = w.findAll('.bulk-float button').find((b) => b.text() === t('bulkRows.all'))!
  ;(all.element as HTMLElement).focus()
  await all.trigger('click')
  await flushPromises()
  expect(w.findAll('.bulk-float button').some((b) => b.text() === t('bulkRows.all'))).toBe(false)
  expect(document.activeElement).toBe(w.get('[data-bulk-clear]').element)
  // Too few commands for a search box: the bar gone, the focus goes to 新增指令, not to the help before it.
  await w.get('[data-bulk-clear]').trigger('click')
  await flushPromises()
  expect(document.activeElement?.textContent).toContain(t('bot.commands.add'))
})

it('turns a command off from its switch, and deletes one after asking', async () => {
  const put = vi.fn(() => ok(command))
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const del = vi.fn(() => ok())
  vi.spyOn(client, 'DELETE').mockImplementation(del as never)
  const w = await open()
  await w.get(`[aria-label="${t('bot.commands.enableLabel', { name: 'discord' })}"]`).trigger('change')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/bot/commands/{id}', {
    params: { path: { id: 'c1' } },
    body: { name: 'discord', reply: '歡迎加入 <b>Discord</b>', more: [], allowed: 'subscriber', cooldown_seconds: 30, viewer_cooldown_seconds: 0, enabled: false },
  })

  await w.get(`[aria-label="${t('bot.commands.editLabel', { name: 'discord' })}"]`).trigger('click')
  await button(w, t('bot.commands.delete')).trigger('click')
  expect(w.get('#cmd-title').text()).toBe(t('bot.commands.deleteTitle', { name: 'discord' }))
  // The confirmation opens on 取消, so a stray Enter deletes nothing.
  await flushPromises()
  expect(document.activeElement?.textContent).toBe(t('features.cancel'))
  await button(w, t('bot.commands.delete')).trigger('click')
  await flushPromises()
  expect(del).toHaveBeenCalledWith('/api/admin/bot/commands/{id}', { params: { path: { id: 'c1' } } })
})

it('deletes once, however often its button is pressed before the answer', async () => {
  let answer!: (r: unknown) => void
  const del = vi.fn(() => new Promise((done) => (answer = done)))
  vi.spyOn(client, 'DELETE').mockImplementation(del as never)
  const w = await open()
  await w.get(`[aria-label="${t('bot.commands.editLabel', { name: 'discord' })}"]`).trigger('click')
  await button(w, t('bot.commands.delete')).trigger('click')
  for (let i = 0; i < 2; i++) await button(w, t('bot.commands.delete')).trigger('click')
  answer({ response: new Response(null, { status: 204 }) })
  await flushPromises()
  expect(del).toHaveBeenCalledTimes(1)
  expect(toastAdd).not.toHaveBeenCalled()
})

it('tries the reply with a sample viewer and lists what would not be replaced, without saving or sending', async () => {
  vi.useFakeTimers()
  const post = vi.fn((_: string, init: { body: { template: string } }) => ok({ text: `填好的 ${init.body.template}`, left: ['{觀衆}', '{random:1-100000000000000000000}'] }))
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  const put = vi.spyOn(client, 'PUT')
  const w = await open()
  await button(w, t('bot.commands.add')).trigger('click')
  await w.get('#cmd-reply').setValue('嗨 {觀衆}')
  await vi.advanceTimersByTimeAsync(300)
  expect(w.get('[data-left]').text()).toBe(t('bot.left', { list: '{觀衆}、{random:1-10000…' }))

  await w.get('[data-try="viewer"]').setValue('阿明')
  await w.get('[data-try="args"]').setValue('@小魚')
  await w.get('[data-try="run"]').trigger('click')
  await flushPromises()
  expect(post).toHaveBeenLastCalledWith('/api/admin/bot/preview', { body: { template: '嗨 {觀衆}', viewer: '阿明', args: '@小魚' } })
  expect(w.get('.try [role="status"]').text()).toBe('填好的 嗨 {觀衆}')
  // Only the preview was asked: nothing was saved, and the result goes with the reply it was made from.
  expect(post.mock.calls.every(([path]) => path === '/api/admin/bot/preview')).toBe(true)
  expect(put).not.toHaveBeenCalled()
  await w.get('#cmd-reply').setValue('改了')
  expect(w.get('.try [role="status"]').text()).toBe('')
  vi.useRealTimers()
})

it('lists other features’ commands read-only, and will not save a name one of them has', async () => {
  others = [
    { module: 'checkin', label: null, name: '打卡', allowed: 'everyone', fixed: false },
    { module: 'clips', label: null, name: 'so', allowed: 'moderator', fixed: true },
    { module: 'songs', label: null, name: '點歌', allowed: 'everyone', fixed: false },
  ]
  let w = await open('others')
  expect(w.find('[data-command]').exists()).toBe(false)
  const checkin = w.get('[data-other="打卡"]')
  expect(checkin.text()).toContain(t('bot.owners.checkin'))
  expect(checkin.get('a').attributes('href')).toContain('/checkin-rules')
  expect(checkin.find('button, input').exists()).toBe(false)
  const so = w.get('[data-other="so"]')
  expect(so.text()).toContain(t('bot.commands.fixed'))
  expect(so.find('a').exists()).toBe(false)
  // Nowhere changes the song request command yet, so nothing links there.
  expect(w.get('[data-other="點歌"]').find('a').exists()).toBe(false)
  w.unmount()

  w = await open()
  expect(w.find('[data-others]').exists()).toBe(false)
  await button(w, t('bot.commands.add')).trigger('click')
  await w.get('#cmd-reply').setValue('x')
  const refused = () => !(w.get('#cmd-name').element as HTMLInputElement).checkValidity()
  const said = () => (w.find('#cmd-name-clash').exists() ? w.get('#cmd-name-clash').text() : '')
  await w.get('#cmd-name').setValue(' !打卡 ')
  expect(said()).toContain(t('bot.commands.takenBy', { name: '!打卡', feature: t('bot.owners.checkin') }))
  // Where to change it, but no link: leaving the page would drop what is typed.
  expect(said()).toContain(t('bot.commands.editThere', { feature: t('bot.owners.checkin') }))
  expect(w.find('.command-dialog a').exists()).toBe(false)
  expect(refused()).toBe(true)
  await w.get('#cmd-name').setValue('SO')
  expect(said()).toBe(t('bot.commands.takenFixed', { name: '!SO', feature: '推薦頻道' }))
  expect(refused()).toBe(true)
  await w.get('#cmd-name').setValue('Discord')
  expect(said()).toBe(t('bot.commands.takenHere', { name: '!Discord' }))
  await w.get('#cmd-name').setValue('!new')
  expect(said()).toBe('')
  expect(refused()).toBe(false)
})

it('says so when no other feature has a command', async () => {
  const w = await open('others')
  expect(w.get('[data-others] .empty').text()).toBe(t('bot.commands.noOthers'))
  expect(w.find('table').exists()).toBe(false)
})

it('opens a command under the name it is typed with in chat', async () => {
  const w = await open()
  await w.get(`[aria-label="${t('bot.commands.editLabel', { name: 'discord' })}"]`).trigger('click')
  expect(w.get<HTMLInputElement>('#cmd-name').element.value).toBe('!discord')
  // Its own name is not taken.
  expect(w.find('#cmd-name-clash').exists()).toBe(false)
})

it('says the bot account needs signing in again, or why Twitch refused it', async () => {
  const account = (bot_account: unknown) => setTwitchOverview({ status: { state: 'signed_in' }, scopes: [], bot_account } as never)
  account({ state: 'expired', login: 'mybot' })
  const w = await open()
  expect(w.get('[data-bot-expired]').text()).toContain(t('bot.account.expired'))
  expect(w.get('[data-bot-expired] a').attributes('href')).toContain('/settings/connections')

  account({ state: 'signed_in', login: 'mybot', refusal: { reason: 'slow_mode', message: '' } })
  await flushPromises()
  expect(w.find('[data-bot-expired]').exists()).toBe(false)
  expect(w.get('[data-bot-refused]').text()).toContain(t('bot.account.reasons.slow_mode'))

  account({ state: 'signed_in', login: 'mybot' })
  await flushPromises()
  expect(w.find('[data-bot-refused]').exists()).toBe(false)
})

it('says in a toast why a save was refused once its dialog is gone, and still shows a command added after', async () => {
  const answers: ((v: unknown) => void)[] = []
  vi.spyOn(client, 'POST').mockImplementation((() => new Promise((r) => answers.push(r))) as never)
  const w = await open()
  const add = async () => {
    await button(w, t('bot.commands.add')).trigger('click')
    await w.get('#cmd-name').setValue('death')
    await w.get('#cmd-reply').setValue('x')
    await w.get('#cmd-form').trigger('submit')
    ;(w.get('.command-dialog').element as HTMLDialogElement).close()
  }
  await add()
  // Opened again, so an open dialog alone does not make the refusal its own.
  await button(w, t('bot.commands.add')).trigger('click')
  answers[0](await taken())
  await flushPromises()
  expect(w.find('.command-dialog [role="alert"]').exists()).toBe(false)
  expect(toastAdd).toHaveBeenCalledTimes(1)
  ;(w.get('.command-dialog').element as HTMLDialogElement).close()

  await add()
  list = [command, { ...command, id: 'c2', name: 'death' }]
  answers[1](await ok({ ...command, id: 'c2', name: 'death' }))
  await flushPromises()
  expect(document.activeElement).toBe(w.get('[data-command="c2"] td:last-child button').element)
})

it('closes the dialog of a command that was saved though the list cannot be read again, and says so', async () => {
  const post = vi.spyOn(client, 'POST').mockImplementation((() => ok({ ...command, id: 'c2', name: 'death' })) as never)
  const w = await open()
  await button(w, t('bot.commands.add')).trigger('click')
  await w.get('#cmd-name').setValue('death')
  await w.get('#cmd-reply').setValue('死了')
  vi.mocked(client.GET).mockImplementation((() => Promise.resolve({ error: { code: 'settings.save_failed' }, response: new Response(null, { status: 500 }) })) as never)
  await w.get('#cmd-form').trigger('submit')
  await flushPromises()
  // Left open with 「存檔失敗」, a second press would have added it twice.
  expect(w.get('.command-dialog').attributes('open')).toBeUndefined()
  expect(w.text()).toContain(t('errors.settings.save_failed'))
  expect(post).toHaveBeenCalledTimes(1)
})

it('hands the focus of a deleted command to the next one, or to 新增', async () => {
  list = [command, { ...command, id: 'c2', name: 'death' }]
  vi.spyOn(client, 'DELETE').mockImplementation((() => {
    list = list.slice(1)
    return ok()
  }) as never)
  const w = await open()
  const remove = async (name: string) => {
    // The dialog gives the focus back to the button that opened it.
    const edit = w.get<HTMLElement>(`[aria-label="${t('bot.commands.editLabel', { name })}"]`)
    edit.element.focus()
    await edit.trigger('click')
    await button(w, t('bot.commands.delete')).trigger('click')
    await button(w, t('bot.commands.delete')).trigger('click')
    await flushPromises()
  }
  await remove('discord')
  expect(document.activeElement).toBe(w.get('[data-command="c2"] td:last-child button').element)
  await remove('death')
  expect(document.activeElement).toBe(button(w, t('bot.commands.add')).element)
})
