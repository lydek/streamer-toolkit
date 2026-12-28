// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest'
import { defineComponent, h } from 'vue'
import { i18n } from '../i18n'
import { client } from './api'
import { setTwitchOverview, twitchOverview } from './status'
import RedemptionList from './RedemptionList.vue'
import type { RedemptionRecord } from './redemptions'
import { testRouter } from './testRouter'

const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const t = i18n.global.t

const record = (over: Partial<RedemptionRecord> = {}): RedemptionRecord => ({
  id: 'r1',
  twitch_id: 'rd-1',
  reward_id: 'w-own',
  user_login: 'viewer',
  user_name: 'Viewer',
  reward_title: 'Hydrate',
  reward_cost: 100,
  user_input: '',
  status: 'unfulfilled',
  redeemed_at: '2026-11-16T10:00:00.000Z',
  updated_at: '2026-11-16T10:00:00.000Z',
  played: [],
  settle_error: null,
  ...over,
})

const list = (records: RedemptionRecord[]) =>
  mount(RedemptionList, { props: { records, empty: '沒有紀錄' }, global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })

// Lists left mounted would still react to signing in and out.
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  toastAdd.mockReset()
  setTwitchOverview(undefined)
  document.body.innerHTML = ''
})

it('shows the empty text when there are no records', () => {
  expect(list([]).text()).toBe('沒有紀錄')
})

it('shows viewer and Twitch text as text, never as markup', () => {
  const html = '<img src=x onerror="alert(1)"><b>bold</b>'
  const wrapper = list([record({ user_name: html, reward_title: html, user_input: html })])
  expect(wrapper.find('img').exists()).toBe(false)
  expect(wrapper.find('b').exists()).toBe(false)
  expect(wrapper.find('.input').text()).toBe(html)
  expect(wrapper.find('.name').text()).toBe(html)
})

it('names the status in words with its icon, and leaves out an empty input', () => {
  const wrapper = list([record({ status: 'canceled' }), record({ id: 'r2', status: 'unknown', user_input: 'hi' })])
  const statuses = wrapper.findAll('.status')
  expect(statuses.map((s) => s.text())).toEqual([t('redemption.status.canceled'), t('redemption.status.unknown')])
  expect(statuses[0].find('i').attributes('aria-hidden')).toBe('true')
  expect(wrapper.findAll('.input').map((p) => p.text())).toEqual(['hi'])
  expect(wrapper.find('time').attributes('datetime')).toBe('2026-11-16T10:00:00.000Z')
})

it('says what each redemption played: each item and its result, — for nothing, 沒有紀錄 before this was kept', () => {
  const rows = list([
    record({ id: 'a', played: [{ what: 'card', result: 'played' }, { what: 'media', result: 'file_missing' }] }),
    record({ id: 'b', played: [] }),
    record({ id: 'c', played: null }),
  ]).findAll('.played')
  const label = t('redemption.played.label')
  const entry = (what: string, result: string) =>
    t('redemption.played.entry', { what: t(`redemption.played.what.${what}`), result: t(`redemption.played.result.${result}`) })
  expect(rows.map((r) => r.text())).toEqual([
    `${label}${entry('card', 'played')}、${entry('media', 'file_missing')}`,
    label + t('redemption.played.none'),
    label + t('redemption.played.untracked'),
  ])
})

it('says why settling a waiting redemption failed, and nothing once it was handled', () => {
  const rows = list([
    record({ id: 'a', settle_error: 'rewards.not_ours' }),
    record({ id: 'b', settle_error: 'twitch.unreachable', status: 'fulfilled' }),
  ]).findAll('.record')
  expect(rows[0].find('.settle-error').text()).toBe(
    t('redemption.settleFailed', { reason: t('errors.rewards.not_ours') }),
  )
  expect(rows[1].find('.settle-error').exists()).toBe(false)
})

it('names each list’s refund dialog apart, so two lists on one page never share a title', () => {
  const Two = defineComponent({ setup: () => () => [1, 2].map(() => h(RedemptionList, { records: [record()], empty: '' })) })
  const wrapper = mount(Two, { global: { plugins: [testRouter(), i18n, OpenVue] } })
  const [first, second] = wrapper.findAll('dialog').map((d) => d.attributes('aria-labelledby'))
  expect(first).not.toBe(second)
  expect(wrapper.findAll('dialog h2').map((h2) => h2.attributes('id'))).toEqual([first, second])
})

describe('handling a waiting redemption', () => {
  beforeAll(() => {
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.open = true
    }
    HTMLDialogElement.prototype.close = function (this: HTMLDialogElement, value?: string) {
      if (value !== undefined) this.returnValue = value
      this.open = false
      this.dispatchEvent(new Event('close'))
    }
  })
  const signedIn = (scopes: string[]) => {
    setTwitchOverview({ client_id: 'cid', eventsub_connected: true, irc_connected: false, scopes, status: { state: 'signed_in', user_id: '1', login: 'me' } })
  }
  const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
  const rewards = [{ id: 'w-own', manageable: true }, { id: 'w-dash', manageable: false }]
  const button = (w: ReturnType<typeof list>, label: string) => w.findAll('button').find((b) => b.text() === label)

  it('marks one of the toolkit’s rewards fulfilled, and refunds only after confirming', async () => {
    signedIn(['channel:manage:redemptions'])
    vi.spyOn(client, 'GET').mockImplementation((() => ok(rewards)) as never)
    const put = vi.fn(() => ok())
    vi.spyOn(client, 'PUT').mockImplementation(put as never)
    const w = list([record(), record({ id: 'r2', twitch_id: 'rd-2', reward_id: 'w-dash' }), record({ id: 'r3', status: 'fulfilled' })])
    await flushPromises()
    const [own, dash, done] = w.findAll('.record')
    expect(own.findAll('button').map((b) => b.text())).toEqual([t('redemption.fulfil'), t('redemption.refund')])
    // Made in the Twitch dashboard: only Twitch can handle it, and hovering says so.
    expect(dash.find('button').exists()).toBe(false)
    expect(dash.get('.not-ours').attributes('title')).toBe(t('redemption.notOurs'))
    expect(done.find('.actions').exists()).toBe(false)

    await button(w, t('redemption.fulfil'))!.trigger('click')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/redemptions/{twitch_id}/status', {
      params: { path: { twitch_id: 'rd-1' } },
      body: { reward_id: 'w-own', status: 'fulfilled' },
    })

    await button(w, t('redemption.refund'))!.trigger('click')
    const titleId = document.querySelector('dialog[open]')!.getAttribute('aria-labelledby')!
    expect(document.getElementById(titleId)?.textContent).toBe(t('redemption.refundTitle', { name: 'Viewer', reward: 'Hydrate' }))
    ;[...document.querySelectorAll<HTMLButtonElement>('dialog button')].find((b) => b.textContent?.includes(t('features.cancel')))!.click()
    await flushPromises()
    expect(put).toHaveBeenCalledTimes(1)
    await button(w, t('redemption.refund'))!.trigger('click')
    ;[...document.querySelectorAll<HTMLButtonElement>('dialog button')].find((b) => b.textContent === t('redemption.refund'))!.click()
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/redemptions/{twitch_id}/status', {
      params: { path: { twitch_id: 'rd-1' } },
      body: { reward_id: 'w-own', status: 'canceled' },
    })
  })

  it('keeps the buttons of each redemption off until its own answer, with two on their way', async () => {
    signedIn(['channel:manage:redemptions'])
    vi.spyOn(client, 'GET').mockImplementation((() => ok(rewards)) as never)
    const answers: (() => void)[] = []
    vi.spyOn(client, 'PUT').mockImplementation((() => new Promise((r) => answers.push(() => r(ok() as never)))) as never)
    const w = list([record(), record({ id: 'r2', twitch_id: 'rd-2' })])
    await flushPromises()
    const fulfil = (i: number) => w.findAll('.record')[i].findAll('button').find((b) => b.text() === t('redemption.fulfil'))!
    const off = () => [0, 1].map((i) => fulfil(i).attributes('disabled') !== undefined)
    await fulfil(0).trigger('click')
    await fulfil(1).trigger('click')
    expect(off()).toEqual([true, true])
    answers[1]()
    await flushPromises()
    expect(off()).toEqual([true, false])
    answers[0]()
    await flushPromises()
    expect(off()).toEqual([false, false])
  })

  it('offers to grant the scope first when the sign-in lacks it', async () => {
    signedIn([])
    vi.spyOn(client, 'GET').mockImplementation((() => ok(rewards)) as never)
    const w = list([record()])
    await flushPromises()
    expect(w.get('.record').findAll('button').map((b) => b.text())).toEqual([t('redemption.grant')])
    // The button says what it grants.
    expect(t('redemption.grant')).toBe('授權處理')
  })

  it('reads the rewards once signed in, and forgets them on signing out', async () => {
    const get = vi.spyOn(client, 'GET').mockImplementation((() => ok(rewards)) as never)
    vi.spyOn(client, 'PUT').mockImplementation((() => ok()) as never)
    const w = list([record()])
    await flushPromises()
    expect(get).not.toHaveBeenCalled()
    expect(w.find('.actions').exists()).toBe(false)
    signedIn(['channel:manage:redemptions'])
    await flushPromises()
    expect(get).toHaveBeenCalledTimes(1)
    expect(button(w, t('redemption.fulfil'))).toBeDefined()
    setTwitchOverview({ ...twitchOverview.value!, scopes: [], status: { state: 'signed_out' } })
    await flushPromises()
    expect(w.find('.actions').exists()).toBe(false)
  })

  it('keeps keyboard focus in the list when a handled redemption leaves it (home lists only waiting ones)', async () => {
    signedIn(['channel:manage:redemptions'])
    vi.spyOn(client, 'GET').mockImplementation((() => ok(rewards)) as never)
    const [a, b, c] = [record(), record({ id: 'r2', twitch_id: 'rd-2' }), record({ id: 'r3', twitch_id: 'rd-3' })]
    const w = mount(RedemptionList, {
      props: { records: [a, b, c], empty: '沒有紀錄', layout: 'rows' },
      global: { plugins: [testRouter(), i18n, OpenVue] },
      attachTo: document.body,
    })
    await flushPromises()
    const fulfil = (i: number) => w.findAll('.row')[i].findAll('button').find((x) => x.text() === t('redemption.fulfil'))!.element

    // Handling one disables its buttons, which drops focus to <body> in a browser.
    vi.spyOn(client, 'PUT').mockImplementation((() => {
      ;(document.activeElement as HTMLElement).blur()
      return ok()
    }) as never)
    const handle = async (i: number) => {
      fulfil(i).focus()
      fulfil(i).click()
      await flushPromises()
    }

    // The middle one goes: focus moves to the row that took its place, not to its button (the same key would handle it).
    await handle(1)
    await w.setProps({ records: [a, c] })
    expect(document.activeElement).toBe(w.findAll('.row')[1].element)
    expect(w.findAll('.row')[1].text()).toContain(t('redemption.fulfil'))

    // The last one goes: focus moves up to the one before it.
    await handle(1)
    await w.setProps({ records: [a] })
    expect(document.activeElement).toBe(w.findAll('.row')[0].element)

    // None left: focus lands on the text that says so.
    await w.setProps({ records: [] })
    expect(document.activeElement?.textContent).toBe('沒有紀錄')

    // It comes back to the one handled while that is still listed.
    await w.setProps({ records: [a, b] })
    await handle(1)
    expect(document.activeElement).toBe(fulfil(1))

    // Another one going while focus is elsewhere leaves focus alone.
    await w.setProps({ records: [a, b] })
    const outside = document.body.appendChild(document.createElement('button'))
    outside.focus()
    await w.setProps({ records: [a] })
    expect(document.activeElement).toBe(outside)
  })

  it('keeps focus on a handled redemption that stays in the list (drawer, full page) once its buttons are gone', async () => {
    signedIn(['channel:manage:redemptions'])
    vi.spyOn(client, 'GET').mockImplementation((() => ok(rewards)) as never)
    vi.spyOn(client, 'PUT').mockImplementation((() => ok()) as never)
    const [a, b] = [record(), record({ id: 'r2', twitch_id: 'rd-2' })]
    const w = list([a, b])
    await flushPromises()
    const [, second] = w.findAll('.record')
    second.findAll('button').find((x) => x.text() === t('redemption.fulfil'))!.element.focus()
    await w.setProps({ records: [a, { ...b, status: 'fulfilled' }] })
    expect(w.findAll('.record')[1].find('button').exists()).toBe(false)
    expect(document.activeElement).toBe(w.findAll('.record')[1].element)
  })

  it('keeps each button under the pointer on its own viewer while new redemptions come in', async () => {
    signedIn(['channel:manage:redemptions'])
    vi.spyOn(client, 'GET').mockImplementation((() => ok(rewards)) as never)
    vi.spyOn(client, 'PUT').mockImplementation((() => ok()) as never)
    const [a, b, n] = [record(), record({ id: 'r2', twitch_id: 'rd-2' }), record({ id: 'r3', twitch_id: 'rd-3' })]
    for (const layout of ['table', 'rows', undefined] as const) {
      const w = mount(RedemptionList, { props: { records: [a, b], empty: '', layout }, global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
      await flushPromises()
      const shown = () => w.findAll('[data-record]').map((r) => r.attributes('data-record'))
      await w.get('[data-record]').trigger('pointermove')
      await w.setProps({ records: [n, a, b] })
      expect(shown()).toEqual(['r1', 'r2'])
      // The one handled here goes with the next read; the new one still waits.
      await w.findAll('button').find((x) => x.text() === t(layout === 'table' ? 'redemption.fulfilShort' : 'redemption.fulfil'))!.trigger('click')
      await flushPromises()
      await w.setProps({ records: [n, b] })
      expect(shown()).toEqual(['r2'])
      document.body.click()
      await flushPromises()
      expect(shown()).toEqual(['r3', 'r2'])
      w.unmount()
    }
  })

  it('never puts the keyboard on another viewer’s button when newer ones push the focused one off', async () => {
    signedIn(['channel:manage:redemptions'])
    vi.spyOn(client, 'GET').mockImplementation((() => ok(rewards)) as never)
    const w = list([record(), record({ id: 'r2', twitch_id: 'rd-2' })])
    await flushPromises()
    w.findAll('.record')[1].find<HTMLElement>('button').element.focus()
    await w.setProps({ records: [record({ id: 'r3', twitch_id: 'rd-3' }), record()] })
    expect(document.activeElement).toBe(w.findAll('.record')[1].element)
  })

  it('puts the keyboard on no other viewer’s button when the focused one was settled on Twitch', async () => {
    signedIn(['channel:manage:redemptions'])
    vi.spyOn(client, 'GET').mockImplementation((() => ok(rewards)) as never)
    const [a, b, c] = [record(), record({ id: 'r2', twitch_id: 'rd-2' }), record({ id: 'r3', twitch_id: 'rd-3' })]
    // `none`: not pressed here at all; else pressed, and refused as no longer waiting, `before` or after the read without it.
    for (const pressed of ['none', 'before', 'after'] as const) {
      const w = mount(RedemptionList, { props: { records: [a, b, c], empty: '', layout: 'rows' }, global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
      vi.spyOn(client, 'PUT').mockImplementation((async () => {
        ;(document.activeElement as HTMLElement).blur()
        if (pressed === 'before') await w.setProps({ records: [a, c] })
        return { error: { code: 'redemptions.not_pending' }, response: new Response(null, { status: 404 }) }
      }) as never)
      await flushPromises()
      const fulfil = w.findAll('.row')[1]!.find<HTMLElement>('button').element
      fulfil.focus()
      if (pressed !== 'none') fulfil.click()
      await flushPromises()
      if (pressed !== 'before') await w.setProps({ records: [a, c] })
      document.body.click()
      await flushPromises()
      expect(w.findAll('.row').map((r) => r.attributes('data-record')), pressed).toEqual(['r1', 'r3'])
      expect(document.activeElement, pressed).toBe(w.findAll('.row')[1]!.element)
      w.unmount()
    }
  })

  it('puts the keyboard on no other viewer’s button either when handling the focused one failed, or it stayed listed', async () => {
    signedIn(['channel:manage:redemptions'])
    vi.spyOn(client, 'GET').mockImplementation((() => ok(rewards)) as never)
    const second = record({ id: 'r2', twitch_id: 'rd-2' })
    const newer = record({ id: 'r3', twitch_id: 'rd-3' })
    for (const refused of [true, false]) {
      vi.spyOn(client, 'PUT').mockImplementation((() => (refused ? Promise.resolve({ error: { code: 'twitch.unreachable' }, response: new Response(null, { status: 502 }) }) : ok())) as never)
      const w = list([record(), second])
      await flushPromises()
      const fulfil = w.findAll('.record')[1].find<HTMLElement>('button').element
      fulfil.focus()
      fulfil.click()
      await flushPromises()
      if (!refused) await w.setProps({ records: [record(), { ...second, status: 'fulfilled' }] })
      await w.setProps({ records: [newer, record()] })
      expect(document.activeElement).toBe(w.findAll('.record')[1].element)
      w.unmount()
    }
  })

  it('keeps the keyboard in the list when a refund’s record was read anew while it was confirmed', async () => {
    signedIn(['channel:manage:redemptions'])
    vi.spyOn(client, 'GET').mockImplementation((() => ok(rewards)) as never)
    const [a, b] = [record(), record({ id: 'r2', twitch_id: 'rd-2' })]
    const w = list([a, b])
    vi.spyOn(client, 'PUT').mockImplementation((async () => {
      ;(document.activeElement as HTMLElement).blur()
      await w.setProps({ records: [{ ...a }] })
      return ok()
    }) as never)
    await flushPromises()
    const refund = w.findAll('.record')[1].findAll<HTMLElement>('button').find((x) => x.text() === t('redemption.refund'))!.element
    refund.focus()
    refund.click()
    await w.setProps({ records: [{ ...a }, { ...b }] })
    refund.focus()
    ;[...document.querySelectorAll<HTMLButtonElement>('dialog button')].find((x) => x.textContent === t('redemption.refund'))!.click()
    await flushPromises()
    expect(document.activeElement?.closest('[data-record]')?.getAttribute('data-record')).toBe('r1')
  })

  it('reads the rewards only when something is waiting', async () => {
    signedIn([])
    const get = vi.spyOn(client, 'GET').mockImplementation((() => ok(rewards)) as never)
    list([record({ status: 'fulfilled' })])
    await flushPromises()
    expect(get).not.toHaveBeenCalled()
  })
})

it('as rows (home), each waiting redemption is one line, and refunding is still confirmed', async () => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement, value?: string) {
    if (value !== undefined) this.returnValue = value
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
  setTwitchOverview({ client_id: 'cid', eventsub_connected: true, irc_connected: false, scopes: ['channel:manage:redemptions'], status: { state: 'signed_in', user_id: '1', login: 'me' } })
  vi.spyOn(client, 'GET').mockImplementation((() => Promise.resolve({ data: [{ id: 'w-own', manageable: true }], response: new Response(null, { status: 200 }) })) as never)
  const put = vi.fn(() => Promise.resolve({ response: new Response(null, { status: 204 }) }))
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const wrapper = mount(RedemptionList, {
    props: { records: [record({ user_input: '<b>晴天</b>' })], empty: '', layout: 'rows' },
    global: { plugins: [testRouter(), i18n, OpenVue] },
    attachTo: document.body,
  })
  await flushPromises()
  expect(wrapper.get('.row-text').text()).toBe(t('redemption.lineWithInput', { name: 'Viewer', reward: 'Hydrate', input: '<b>晴天</b>' }))
  expect(wrapper.find('b').exists()).toBe(false)
  const button = (label: string, scope = '.row') => wrapper.findAll(`${scope} button`).find((b) => b.text() === label)!
  await button(t('redemption.refund')).trigger('click')
  expect(put).not.toHaveBeenCalled()
  await button(t('redemption.refund'), 'dialog').trigger('click')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/redemptions/{twitch_id}/status', {
    params: { path: { twitch_id: 'rd-1' } },
    body: { reward_id: 'w-own', status: 'canceled' },
  })
})
