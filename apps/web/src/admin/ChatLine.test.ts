// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { afterEach, describe, expect, it } from 'vitest'
import { nextTick } from 'vue'
import { i18n } from '../i18n'
import ChatLine from './ChatLine.vue'
import { DEFAULT_DISPLAY, seedChatState, sharedChannels } from './chatDisplay'
import type { LoggedChat } from './chatLog'

const msg = (over: Partial<LoggedChat['payload']> = {}, deleted = false): LoggedChat => ({
  id: 'c1',
  type: 'chat.message',
  version: 1,
  seq: 1,
  occurredAt: '2026-11-19T10:00:00.000Z',
  source: 'twitch',
  payload: { userId: '7', userLogin: 'fan', userName: 'Fan', color: null, text: '<b>hi</b>', fragments: [], badges: [], highlighted: false, ...over },
  deleted,
})
const line = (m: LoggedChat, broadcasterId?: string) => mount(ChatLine, { props: { message: m, broadcasterId }, global: { plugins: [i18n] } })
const t = i18n.global.t

afterEach(() => {
  seedChatState()
})

describe('ChatLine', () => {
  it('shows the avatar and the badges Twitch gave images for, and viewer text as text', () => {
    seedChatState({
      avatars: new Map([['7', 'https://static-cdn.jtvnw.net/a.png']]),
      badges: new Map([['moderator/1', { setId: 'moderator', id: '1', title: 'Moderator', url: 'https://static-cdn.jtvnw.net/m' }]]),
    })
    const w = line(
      msg({
        twitchBadges: [
          { setId: 'moderator', id: '1', info: '' },
          { setId: 'unknown', id: '1', info: '' },
        ],
        bits: 100,
        reply: { messageId: 'p', userId: '8', userLogin: 'kai', userName: 'Kai' },
      }),
    )
    const images = w.findAll('img').map((i) => i.attributes('src'))
    expect(images).toEqual(['https://static-cdn.jtvnw.net/a.png', 'https://static-cdn.jtvnw.net/m'])
    expect(w.text()).toContain('<b>hi</b>')
    expect(w.find('b').exists()).toBe(false)
    expect(w.text()).toContain(t('chat.replyTo', { name: 'Kai' }))
    expect(w.text()).toContain(t('chat.bits', { bits: 100 }))
  })

  it('tags custom groups as text with the colour on the border only, under the badge switch', () => {
    const customRoles = [{ id: 'g1', name: '<b>常客</b>', color: '#ff8800' }]
    const tag = line(msg({ customRoles })).get<HTMLElement>('.custom-role')
    expect(tag.text()).toBe('<b>常客</b>')
    expect(tag.element.style.getPropertyValue('--rc')).toBe('#ff8800')
    expect(tag.element.style.color).toBe('var(--p-text-color)')
    seedChatState({ display: { ...DEFAULT_DISPLAY, badges: false } })
    expect(line(msg({ customRoles })).find('.custom-role').exists()).toBe(false)
  })

  it('follows the display settings and marks deleted, shared and own lines', () => {
    seedChatState({ avatars: new Map([['7', 'https://static-cdn.jtvnw.net/a.png']]), display: { ...DEFAULT_DISPLAY, avatars: false, time: false, style: 'compact' } })
    const shared = line(msg({ sharedFrom: { userId: '99', userLogin: 'pianocat', userName: 'PianoCat' } }))
    expect(shared.find('img').exists()).toBe(false)
    expect(shared.find('time').exists()).toBe(false)
    expect(shared.find('.line').classes()).toContain('style-compact')
    expect(shared.text()).toContain(t('chat.sharedFrom', { channel: 'PianoCat' }))
    expect(shared.find('.line').classes()).toContain('from-shared')
    expect(line(msg()).find('.line').classes()).not.toContain('from-shared')
    expect(line(msg({}, true)).text()).toContain(t('chat.deleted'))
    expect(line(msg(), '7').find('.badge').text()).toBe(t('chat.broadcaster'))
  })

  it('lists the other channels of a shared chat, latest first', () => {
    const from = (name: string) => msg({ sharedFrom: { userId: name, userLogin: name, userName: name } })
    expect(sharedChannels([from('A'), msg(), from('B'), from('A')])).toEqual(['A', 'B'])
    expect(sharedChannels([msg()])).toEqual([])
  })
})

describe('ChatLine pin button', () => {
  const button = (m: LoggedChat, pinnable = true) =>
    mount(ChatLine, { props: { message: m, pinnable }, global: { plugins: [i18n] } }).find(`button[aria-label="${t('chat.pin')}"]`)

  it('is there only for a message Twitch can pin', async () => {
    expect(button(msg()).exists()).toBe(true)
    expect(button(msg(), false).exists()).toBe(false)
    expect(button({ ...msg(), source: 'simulation' }).exists()).toBe(false)
    expect(button(msg({ sharedFrom: { userId: '9', userLogin: 'kai', userName: 'Kai' } })).exists()).toBe(false)
    expect(button(msg({}, true)).exists()).toBe(false)
  })

  it('names the message to pin', async () => {
    const w = mount(ChatLine, { props: { message: msg(), pinnable: true }, global: { plugins: [i18n] } })
    await w.find('button').trigger('click')
    expect(w.emitted('pin')).toEqual([['c1']])
  })
})

describe('ChatLine moderation buttons', () => {
  const labels = (m: LoggedChat, over: object = {}) =>
    mount(ChatLine, { props: { message: m, broadcasterId: '42', moderate: true, ...over }, global: { plugins: [i18n] } })
      .findAll('.acts button')
      .map((b) => b.attributes('aria-label'))
  const [reply, remove, timeout, ban] = ['reply', 'deleteMessage', 'timeout', 'ban'].map((k) => t(`chat.${k}`))
  const badge = (setId: string) => msg({ twitchBadges: [{ setId, id: '1', info: '' }] })

  it('offers only what Twitch takes for that message', () => {
    expect(labels(msg())).toEqual([reply, remove, timeout, ban])
    expect(labels(msg(), { expired: true })).toEqual([reply, timeout, ban])
    // A moderator's message stays, the moderator can still be timed out; nothing is done to the broadcaster.
    expect(labels(badge('moderator'))).toEqual([reply, timeout, ban])
    expect(labels(badge('lead_moderator'))).toEqual([reply, timeout, ban])
    expect(labels(badge('broadcaster'))).toEqual([reply])
    expect(labels(msg({ userId: '42' }))).toEqual([reply])
    // A deleted message leaves only its viewer to act on.
    expect(labels(msg({}, true), { pinnable: true })).toEqual([timeout, ban])
    expect(labels(msg({ userId: '42' }, true), { pinnable: true })).toEqual([])
    expect(labels({ ...msg(), source: 'simulation' })).toEqual([])
    expect(labels(msg({ sharedFrom: { userId: '9', userLogin: 'kai', userName: 'Kai' } }))).toEqual([])
  })

  it('keeps the focus on the line when the message, and the button that had it, goes', async () => {
    const w = mount(ChatLine, { props: { message: msg(), broadcasterId: '42', moderate: true }, global: { plugins: [i18n] }, attachTo: document.body })
    const button = (label: string) => w.get<HTMLElement>(`button[aria-label="${label}"]`).element
    button(remove!).focus()
    await w.setProps({ message: msg({}, true) })
    await nextTick()
    expect(document.activeElement).toBe(w.get('.line').element)
    // One that is still there keeps it.
    await w.setProps({ message: msg() })
    button(ban!).focus()
    await w.setProps({ message: msg({}, true) })
    await nextTick()
    expect(document.activeElement).toBe(button(ban!))
    w.unmount()
  })

  it('has none of them where only 置頂 is offered', () => {
    expect(labels(msg(), { moderate: false, pinnable: true })).toEqual([t('chat.pin')])
  })
})
