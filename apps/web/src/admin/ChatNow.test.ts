// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import ToastService from 'openvue/toastservice'
import { describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import { i18n } from '../i18n'
import type { ChatEvent } from '../overlay/chat/chat'
import { client } from './api'
import ChatNow from './ChatNow.vue'
import { type ChatLog, EMPTY_LOG, pause, receive } from './chatLog'
import { saveTheme } from './theme'

const chat = (n: number, payload: Partial<ChatEvent['payload']> = {}): ChatEvent => ({
  id: `c${n}`,
  type: 'chat.message',
  version: 1,
  seq: n,
  occurredAt: '2026-11-15T10:00:00.000Z',
  source: 'twitch',
  payload: { userId: '7', userLogin: 'v', userName: 'V', color: null, text: `m${n}`, fragments: [], badges: [], highlighted: false, ...payload },
})

function setup(log: ChatLog, broadcasterId?: string) {
  // The component emits on mount already, before mount() returns.
  let current = log
  const wrapper: ReturnType<typeof mount<typeof ChatNow>> = mount(ChatNow, {
    props: {
      log,
      broadcasterId,
      'onUpdate:log': (next: ChatLog) => {
        current = next
        void Promise.resolve().then(() => wrapper.setProps({ log: current }))
      },
    },
    global: { plugins: [i18n, OpenVue, ToastService] },
    attachTo: document.body,
  })
  return wrapper
}

/** Fakes the layout jsdom does not do: content `height` px tall in a 100 px box. */
function layout(el: HTMLElement, height: number) {
  Object.defineProperty(el, 'scrollHeight', { configurable: true, value: height })
  Object.defineProperty(el, 'clientHeight', { configurable: true, value: 100 })
}

/** Keeps `scrollTop` within the content, as a browser does and jsdom does not. */
function clampScroll(el: HTMLElement) {
  let top = 0
  const max = () => Math.max(0, el.scrollHeight - el.clientHeight)
  Object.defineProperty(el, 'scrollTop', { configurable: true, get: () => Math.min(top, max()), set: (v: number) => (top = Math.min(v, max())) })
}

describe('ChatNow', () => {
  it('is a log that does not announce itself and renders viewer text as text', () => {
    const wrapper = setup(receive(EMPTY_LOG, [chat(1, { userName: '<b>x</b>', text: '<img src=x onerror=alert(1)>' })]))
    const log = wrapper.get('[role="log"]')
    expect(log.attributes('aria-live')).toBe('off')
    expect(log.find('img').exists()).toBe(false)
    expect(log.find('b').exists()).toBe(false)
    expect(log.text()).toContain('<img src=x onerror=alert(1)>')
    wrapper.unmount()
  })

  it('badges the broadcaster only', () => {
    const wrapper = setup(receive(EMPTY_LOG, [chat(1, { userId: '42' }), chat(2)]), '42')
    const msgs = wrapper.findAll('.msg')
    expect(msgs[0].find('.badge').text()).toBe(i18n.global.t('chat.broadcaster'))
    expect(msgs[1].find('.badge').exists()).toBe(false)
    wrapper.unmount()
  })

  it('fits the name colors to the surface again after a theme switch', async () => {
    vi.spyOn(client, 'PUT').mockResolvedValue({ response: new Response(null, { status: 204 }) } as never)
    document.body.style.backgroundColor = 'rgb(0, 0, 0)'
    const wrapper = setup(receive(EMPTY_LOG, [chat(1, { color: '#FFFFFF' })]))
    await nextTick()
    const name = () => wrapper.get('.name').attributes('style')
    expect(name()).toContain('rgb(255, 255, 255)')
    document.body.style.backgroundColor = 'rgb(255, 255, 255)'
    await saveTheme('daylight')
    await flushPromises()
    expect(name()).not.toContain('rgb(255, 255, 255)')
    wrapper.unmount()
    document.body.style.backgroundColor = ''
    vi.restoreAllMocks()
  })

  it('colors names readably', () => {
    const wrapper = setup(receive(EMPTY_LOG, [chat(1, { color: '#0000FF' })]))
    const style = wrapper.get('.name').attributes('style')
    expect(style).toMatch(/color:/)
    expect(style).not.toMatch(/rgb\(0, 0, 255\)|#0000ff/i)
    wrapper.unmount()
  })

  it('pauses on scrolling up, counts new messages and resumes at the bottom', async () => {
    const wrapper = setup(receive(EMPTY_LOG, [chat(1), chat(2)]))
    const el = wrapper.get('[role="log"]').element as HTMLElement
    layout(el, 500)
    el.scrollTop = 400
    await wrapper.get('[role="log"]').trigger('scroll')
    el.scrollTop = 200
    await wrapper.get('[role="log"]').trigger('scroll')
    expect(wrapper.props('log').paused).toBe(true)

    await wrapper.setProps({ log: receive(wrapper.props('log'), [chat(3)]) })
    expect(wrapper.text()).toContain(i18n.global.t('chat.paused', { n: 1 }))
    expect(el.scrollTop).toBe(200)

    el.scrollTop = 400
    await wrapper.get('[role="log"]').trigger('scroll')
    expect(wrapper.props('log')).toMatchObject({ paused: false, unseen: 0 })
    wrapper.unmount()
  })

  it('ignores scroll events without movement, such as the drawer moving between aside and dialog', async () => {
    const wrapper = setup(receive(EMPTY_LOG, [chat(1)]))
    const el = wrapper.get('[role="log"]').element as HTMLElement
    await flushPromises()
    layout(el, 500)
    // Content grew without a scroll to the end yet: not at the bottom, but the reader did not scroll up.
    await wrapper.get('[role="log"]').trigger('scroll')
    expect(wrapper.props('log').paused).toBe(false)
    wrapper.unmount()
  })

  it('keeps following when something above the list makes it smaller, and still pauses for the reader', async () => {
    const wrapper = setup(receive(EMPTY_LOG, [chat(1), chat(2)]))
    const log = wrapper.get('[role="log"]')
    const el = log.element as HTMLElement
    await flushPromises()
    layout(el, 500)
    clampScroll(el)
    await wrapper.setProps({ log: receive(wrapper.props('log'), [chat(3)]) })
    expect(el.scrollTop).toBe(400)
    // The browser's scroll event for that comes a frame later; by then a bar above has made the box shorter.
    Object.defineProperty(el, 'clientHeight', { configurable: true, value: 60 })
    await log.trigger('scroll')
    expect(wrapper.props('log').paused).toBe(false)

    el.scrollTop = 200
    await log.trigger('scroll')
    expect(wrapper.props('log').paused).toBe(true)
    wrapper.unmount()
  })

  it('stays at the newest line when the list gets shorter, unless the reader scrolled up', async () => {
    let resized = () => {}
    vi.stubGlobal('ResizeObserver', class {
      constructor(callback: () => void) {
        resized = callback
      }
      observe() {}
      disconnect() {}
    })
    const wrapper = setup(receive(EMPTY_LOG, [chat(1), chat(2)]))
    vi.unstubAllGlobals()
    const log = wrapper.get('[role="log"]')
    const el = log.element as HTMLElement
    await flushPromises()
    layout(el, 500)
    clampScroll(el)
    el.scrollTop = 400
    await log.trigger('scroll')
    Object.defineProperty(el, 'clientHeight', { configurable: true, value: 60 })
    resized()
    expect(el.scrollTop).toBe(440)

    el.scrollTop = 200
    await log.trigger('scroll')
    expect(wrapper.props('log').paused).toBe(true)
    resized()
    expect(el.scrollTop).toBe(200)
    wrapper.unmount()
  })

  it('ignores a scroll event that arrives after the list is gone', async () => {
    const wrapper = setup(receive(EMPTY_LOG, [chat(1)]))
    const el = wrapper.get('[role="log"]').element
    await flushPromises()
    const failed = vi.fn((e: ErrorEvent) => e.preventDefault())
    window.addEventListener('error', failed)
    wrapper.unmount()
    el.dispatchEvent(new Event('scroll'))
    window.removeEventListener('error', failed)
    expect(failed).not.toHaveBeenCalled()
  })

  it('stays at the newest line when an image loads and the list grows, unless the reader scrolled up', async () => {
    const wrapper = setup(receive(EMPTY_LOG, [chat(1), chat(2)]))
    const log = wrapper.get('[role="log"]')
    const el = log.element as HTMLElement
    await flushPromises()
    const img = document.createElement('img')
    el.append(img)
    layout(el, 500)
    img.dispatchEvent(new Event('load'))
    expect(el.scrollTop).toBe(500)

    el.scrollTop = 300
    await log.trigger('scroll')
    expect(wrapper.props('log').paused).toBe(true)
    layout(el, 700)
    img.dispatchEvent(new Event('load'))
    expect(el.scrollTop).toBe(300)
    wrapper.unmount()
  })

  it('announces a lost connection', async () => {
    const wrapper = setup(EMPTY_LOG)
    expect(wrapper.get('[role="status"]').text()).toBe('')
    await wrapper.setProps({ disconnected: true })
    expect(wrapper.get('[role="status"]').text()).toBe(i18n.global.t('chat.disconnected'))
    wrapper.unmount()
  })

  it('has a Pause / Jump to latest button', async () => {
    const wrapper = setup(receive(EMPTY_LOG, [chat(1)]))
    const el = wrapper.get('[role="log"]').element as HTMLElement
    layout(el, 500)
    await wrapper.get('button').trigger('click')
    expect(wrapper.props('log').paused).toBe(true)
    expect(wrapper.get('button').text()).toBe(i18n.global.t('chat.jump'))
    await wrapper.get('button').trigger('click')
    await nextTick()
    expect(wrapper.props('log').paused).toBe(false)
    expect(el.scrollTop).toBe(500)
    wrapper.unmount()
  })

  it('starts following when reopened', async () => {
    const wrapper = setup(pause(receive(EMPTY_LOG, [chat(1)])))
    await flushPromises()
    expect(wrapper.props('log').paused).toBe(false)
    wrapper.unmount()
  })

  it('in dock mode hides its bar, stays paused on reopen and shows the new-messages button', async () => {
    const paused = receive(pause(receive(EMPTY_LOG, [chat(1)])), [chat(2)])
    const wrapper = mount(ChatNow, {
      props: { log: paused, inDock: true },
      global: { plugins: [i18n, OpenVue, ToastService] },
      attachTo: document.body,
    })
    await flushPromises()
    expect(wrapper.find('.bar').exists()).toBe(false)
    expect(wrapper.emitted('update:log')).toBeUndefined()
    const pill = wrapper.get('button.dock-new')
    expect(pill.text()).toBe(i18n.global.t('dock.newMessages', { n: 1 }))
    await pill.trigger('click')
    expect(wrapper.emitted('update:log')![0][0]).toMatchObject({ paused: false, unseen: 0 })
    wrapper.unmount()
  })
})
