// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
// @ts-expect-error -- no @types/node in the web app; Vitest runs on Node.
import { readFileSync } from 'node:fs'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { contrast, parseHex } from '../admin/chatLog'
import ConsoleApp from './ConsoleApp.vue'
import { errorText, t } from './console'
import limits from '../api/limits.json'

class Socket {
  static all: Socket[] = []
  onmessage?: (e: { data: string }) => void
  onclose: (() => void) | null = null
  close() {}
  constructor() {
    Socket.all.push(this)
  }
  send(type: string, seq: number, payload: unknown) {
    this.onmessage!({ data: JSON.stringify({ type, seq, occurredAt: new Date().toISOString(), payload }) })
  }
}

let session = 200
let sessionAsked = 0

beforeEach(() => {
  vi.useFakeTimers()
  Socket.all = []
  session = 200
  sessionAsked = 0
  vi.stubGlobal('WebSocket', Socket)
  vi.stubGlobal('fetch', async (path: string) => {
    if (path !== '/api/console/session') return new Response('{"sounds":[]}')
    sessionAsked++
    return new Response('{}', { status: session })
  })
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

async function paired() {
  const wrapper = mount(ConsoleApp)
  await flushPromises()
  return wrapper
}

it('offers music and marathon buttons only when they can do something', async () => {
  const wrapper = await paired()
  const off = (label: string) => wrapper.findAll('button').find((b) => b.text() === t(label))!.element.disabled
  const buttons = () => ['music.play', 'music.next', 'marathon.pause', 'marathon.add'].map(off)
  const ws = Socket.all[0]
  expect(buttons()).toEqual([true, true, true, true])

  ws.send('bgm.player', 1, { state: 'stopped', playlist: null, track: null })
  ws.send('counter.marathon', 2, { running: false, paused: false, remainingMs: 0 })
  await flushPromises()
  expect(buttons()).toEqual([true, true, true, true])

  ws.send('bgm.player', 3, { state: 'stopped', playlist: 'p1', track: null })
  ws.send('counter.marathon', 4, { running: true, paused: false, remainingMs: 60_000 })
  await flushPromises()
  expect(buttons()).toEqual([false, false, false, false])

  ws.send('counter.marathon', 5, { running: false, paused: true, remainingMs: 60_000 })
  await flushPromises()
  expect([off('marathon.resume'), off('marathon.add')]).toEqual([false, false])
  wrapper.unmount()
})

it('keeps a failed action on screen longer than a done one, as an alert', async () => {
  let ok = false
  vi.stubGlobal('fetch', async (path: string) => (path === '/api/console/queue/stop' && !ok ? new Response('{}', { status: 500 }) : new Response('{"sounds":[]}')))
  const wrapper = await paired()
  const stop = async () => {
    await wrapper.findAll('button').find((b) => b.text() === t('queue.stop'))!.trigger('click')
    await flushPromises()
  }
  await stop()
  expect(wrapper.find('.notice[role="alert"]').text()).not.toBe('')
  expect(wrapper.get('.notice[role="status"]').text()).toBe('')
  vi.advanceTimersByTime(5000)
  await flushPromises()
  const first = wrapper.get('.notice[role="alert"]').element
  // The same failure again is a new alert, so it is read out again.
  await stop()
  expect(wrapper.get('.notice[role="alert"]').element).not.toBe(first)

  // The next answer takes its place.
  ok = true
  await stop()
  expect(wrapper.find('.notice[role="alert"]').exists()).toBe(false)
  expect(wrapper.get('.notice[role="status"]').text()).toBe(t('queue.stopped'))

  // One that goes through without a word takes it away too, and leaves what was done.
  const quiet = async () => {
    await wrapper.findAll('button').find((b) => b.text() === t('sounds.stop'))!.trigger('click')
    await flushPromises()
  }
  await quiet()
  expect(wrapper.get('.notice[role="status"]').text()).toBe(t('queue.stopped'))
  ok = false
  await stop()
  expect(wrapper.find('.notice[role="alert"]').exists()).toBe(true)
  await quiet()
  expect(wrapper.find('.notice[role="alert"]').exists()).toBe(false)
  wrapper.unmount()
})

it('tells a sound list that could not be read from an empty one, and reads it again on request', async () => {
  let answer = () => new Response('{}', { status: 500 })
  vi.stubGlobal('fetch', async (path: string) => (path === '/api/console/sounds' ? answer() : new Response('{}')))
  const wrapper = await paired()
  expect(wrapper.text()).toContain(t('sounds.failed'))
  expect(wrapper.text()).not.toContain(t('sounds.none'))

  answer = () => new Response('{"sounds":[]}')
  await wrapper.findAll('button').find((b) => b.text() === t('sounds.retry'))!.trigger('click')
  await flushPromises()
  expect(wrapper.text()).toContain(t('sounds.none'))
  expect(wrapper.text()).not.toContain(t('sounds.failed'))
  wrapper.unmount()
})

it('goes by the newest read of the sounds, whatever an older one says after it, and keeps the focus after 重試', async () => {
  const answers: ((sounds?: string) => Promise<void>)[] = []
  vi.stubGlobal('fetch', (path: string) => {
    if (path !== '/api/console/sounds') return Promise.resolve(new Response('{}'))
    return new Promise((r) =>
      answers.push(async (sounds) => {
        r(sounds ? new Response(`{"sounds":${sounds}}`) : new Response('{}', { status: 500 }))
        await flushPromises()
      }),
    )
  })
  const wrapper = mount(ConsoleApp, { attachTo: document.body })
  await flushPromises()
  const reconnect = async () => {
    Socket.all.at(-1)!.send('bgm.player', 1, { state: 'stopped', playlist: '', track: null })
    Socket.all.at(-1)!.onclose!()
    await flushPromises()
  }
  await reconnect()
  expect(answers).toHaveLength(2)
  await answers[1]('[{"id":"a","label":"Horn"}]')
  await answers[0]()
  expect(wrapper.text()).toContain('Horn')
  expect(wrapper.text()).not.toContain(t('sounds.failed'))

  // 重試 goes once it worked: the focus is on the heading, not lost.
  vi.advanceTimersByTime(60_000)
  await reconnect()
  await answers[2]()
  const retry = wrapper.findAll('button').find((b) => b.text() === t('sounds.retry'))!
  retry.element.focus()
  await retry.trigger('click')
  await answers[3]('[{"id":"b","label":"Bell"}]')
  expect(wrapper.text()).toContain('Bell')
  expect(retry.element.isConnected).toBe(false)
  expect(document.activeElement?.id).toBe('sound-title')
  wrapper.unmount()
})

it('keeps the sounds it has and says the list is old when a reconnect cannot read it', async () => {
  let answer = () => new Response('{"sounds":[{"id":"a","label":"Horn"}]}')
  vi.stubGlobal('fetch', async (path: string) => (path === '/api/console/sounds' ? answer() : new Response('{}')))
  const wrapper = await paired()
  expect(wrapper.text()).not.toContain(t('sounds.failed'))
  answer = () => new Response('{}', { status: 500 })
  Socket.all.at(-1)!.send('bgm.player', 1, { state: 'stopped', playlist: '', track: null })
  Socket.all.at(-1)!.onclose!()
  await flushPromises()
  expect(wrapper.text()).toContain('Horn')
  expect(wrapper.text()).toContain(t('sounds.failed'))
  wrapper.unmount()
})

it('keeps the text of the filled buttons readable (WCAG AA)', () => {
  const css = readFileSync('src/console/console.css', 'utf8') as string
  const color = (value: string) => parseHex(value.replace(/var\((--[\w-]+)\)/, (_, name: string) => css.match(new RegExp(`${name}: (#\\w+)`))![1]))!
  for (const kind of ['primary', 'danger']) {
    const [, background, text] = css.match(new RegExp(`button\\.${kind} \\{[^}]*background: ([^;]+);\\s*color: ([^;]+);`))!
    expect(contrast(color(background), color(text)), kind).toBeGreaterThanOrEqual(4.5)
  }
})

it('names the code length and the device limits from limits.json while pairing', async () => {
  let refusal = 'console.name_invalid'
  vi.stubGlobal('fetch', async (path: string) =>
    path === '/pair' ? new Response(JSON.stringify({ code: refusal }), { status: 400 }) : new Response('{}', { status: 401 }),
  )
  const wrapper = mount(ConsoleApp)
  await flushPromises()
  expect(wrapper.get('#code').attributes('placeholder')).toBe(`${limits.console.codeDigits} 位數字`)
  await wrapper.get('#code').setValue('1234 5678')
  await wrapper.get('#name').setValue('手機')
  await wrapper.get('form').trigger('submit')
  await flushPromises()
  expect(wrapper.get('#name-error').text()).toBe(`裝置名稱要 1～${limits.console.deviceNameMax} 字，不能換行。`)
  refusal = 'console.devices_full'
  await wrapper.get('form').trigger('submit')
  await flushPromises()
  expect(wrapper.get('#code-error').text()).toBe(`已經有 ${limits.console.maxDevices} 台裝置，請先在電腦上撤銷一台。`)
  wrapper.unmount()
})

it('says a device was revoked as soon as the Host closes its socket', async () => {
  const wrapper = await paired()
  Socket.all[0].send('obs.status', 1, { state: 'connected' })
  session = 401
  Socket.all[0].onclose!()
  await flushPromises()
  expect(wrapper.text()).toContain(t('pair.revoked'))
  wrapper.unmount()
})

it('checks at once only for the first of two closes in a row', async () => {
  const wrapper = await paired()
  const asked = sessionAsked
  Socket.all[0].send('obs.status', 1, { state: 'connected' })
  Socket.all[0].onclose!()
  await flushPromises()
  expect(sessionAsked).toBe(asked + 1)
  const next = Socket.all.at(-1)!
  next.send('obs.status', 1, { state: 'connected' })
  next.onclose!()
  await flushPromises()
  expect(sessionAsked).toBe(asked + 1)
  await vi.advanceTimersByTimeAsync(2000)
  expect(sessionAsked).toBe(asked + 2)
  wrapper.unmount()
})

it('waits before asking again when a socket closes without having answered', async () => {
  const wrapper = await paired()
  Socket.all[0].onclose!()
  await flushPromises()
  expect(sessionAsked).toBe(1)
  await vi.advanceTimersByTimeAsync(2000)
  expect(sessionAsked).toBe(2)
  wrapper.unmount()
})

it('names a missing playlist and keeps the send button on one line', () => {
  expect(errorText('music.no_playlist')).toBe('還沒選歌單。')
  // jsdom does no layout: the rule itself is what can be checked.
  // Read from disk: Vitest gives CSS imports as empty strings.
  const css = readFileSync('src/console/console.css', 'utf8')
  expect(css).toMatch(/\.say button \{\s*flex: none;\s*white-space: nowrap;/)
})

it('stays at the newest message when a narrower window wraps the lines, unless the reader scrolled up', async () => {
  let resized = () => {}
  vi.stubGlobal('ResizeObserver', class {
    constructor(callback: () => void) {
      resized = callback
    }
    observe() {}
    disconnect() {}
  })
  const wrapper = await paired()
  const list = wrapper.get('.chat').element
  // jsdom lays nothing out.
  const height = (value: number) => Object.defineProperty(list, 'scrollHeight', { value, configurable: true })
  Object.defineProperty(list, 'clientHeight', { value: 100 })
  height(500)
  list.scrollTop = 400
  await wrapper.get('.chat').trigger('scroll')
  height(700)
  resized()
  expect(list.scrollTop).toBe(700)

  list.scrollTop = 120
  await wrapper.get('.chat').trigger('scroll')
  height(900)
  resized()
  expect(list.scrollTop).toBe(120)
  wrapper.unmount()
})

it('marks simulated chat', async () => {
  const wrapper = await paired()
  const say = (seq: number, source: string) =>
    Socket.all[0].onmessage!({ data: JSON.stringify({ type: 'chat.message', seq, id: `m${seq}`, source, occurredAt: '', payload: { userName: 'Fan', text: 'hi' } }) })
  say(1, 'twitch')
  say(2, 'simulation')
  await flushPromises()
  expect(wrapper.findAll('.chat li').map((li) => li.find('.tag').exists())).toEqual([false, true])
  wrapper.unmount()
})

it('keeps the chat at the newest message, unless the reader scrolled up', async () => {
  const wrapper = await paired()
  const say = async (seq: number) => {
    Socket.all[0].send('chat.message', seq, { userName: 'Fan', text: `m${seq}` })
    await flushPromises()
  }
  await say(1)
  const list = wrapper.get('.chat').element
  // jsdom lays nothing out.
  Object.defineProperties(list, { scrollHeight: { value: 500 }, clientHeight: { value: 100 } })
  list.scrollTop = 400
  await say(2)
  expect(list.scrollTop).toBe(500)
  list.scrollTop = 120
  await say(3)
  expect(list.scrollTop).toBe(120)
  wrapper.unmount()
})
