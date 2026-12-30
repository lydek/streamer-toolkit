// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import ObsSourcesPage from './ObsSourcesPage.vue'
import { OVERLAYS } from './obsSources'
import { testRouter } from './testRouter'

const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
vi.mock('./liveState', async (original) => ({ ...(await original<object>()), useLiveEvents: () => ({ value: {} }) }))

const t = i18n.global.t

const sources = {
  connected: true,
  local: true,
  live_scene: 'Game',
  scenes: ['Opening', 'Game', 'Chatting'],
  sources: [{ name: 'Chat', overlay: '/overlay/chat/', scenes: ['Game', 'Chatting'], indirect: [] }],
}

enableAutoUnmount(afterEach)
beforeEach(() => {
  HTMLDialogElement.prototype.showModal = function () {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (value?: string) {
    if (value !== undefined) this.returnValue = value
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
})
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('OBS 來源', () => {
  it('keeps an overlay the Host does not have out of OBS, though dev mode gives it its address', async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({ data: path === '/api/admin/obs/sources' ? sources : [], response: new Response(null, { status: 200 }) })) as never)
    const goals = OVERLAYS.find((o) => o.id === 'goals')!
    goals.path = '/overlay/goals/'
    onTestFinished(() => void (goals.path = undefined))
    const w = mount(ObsSourcesPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    const off = (id: string) => {
      const name = t(`obsSources.names.${id}`)
      const control = (label: string) => w.get(`[aria-label="${label}"]`).attributes('disabled') !== undefined
      return [control(t('obsSources.inSceneFor', { name, scene: 'Game' })), control(t('copy.label', { name: t('copy.overlay', { name }) }))]
    }
    expect(off('goals')).toEqual([true, true])
    expect(off('alerts')).toEqual([false, false])
  })

  it('leaves a switch as OBS has it when the change is refused', async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data: path === '/api/admin/obs/sources' ? structuredClone(sources) : [],
        response: new Response(null, { status: 200 }),
      })) as never)
    const post = vi.spyOn(client, 'POST').mockImplementation((() =>
      Promise.resolve({ error: { code: 'obs.request_failed' }, response: new Response(null, { status: 502 }) })) as never)
    const w = mount(ObsSourcesPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    const alerts = () => w.get(`input[aria-label="${t('obsSources.inSceneFor', { name: t('obsSources.names.alerts'), scene: 'Game' })}"]`)
    await alerts().trigger('change')
    await flushPromises()
    expect(post).toHaveBeenCalled()
    expect((alerts().element as HTMLInputElement).checked).toBe(false)
  })

  it('asks which source of two goes, leaves the other, and moves the focus on from the button that goes', async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
    const source = (name: string, scene: string) => ({ name, overlay: '/overlay/chat/', scenes: [scene], indirect: [] })
    let now = [source('Chat', 'Game'), source('Chat 2', 'Chatting')]
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data:
          path === '/api/admin/obs/sources' ? { ...structuredClone(sources), sources: now }
          : path === '/api/admin/obs/sources/extra' ? { kept: 'Chat', removed: ['Chat 2'] }
          : [],
        response: new Response(null, { status: 200 }),
      })) as never)
    let refuse = true
    const remove = vi.spyOn(client, 'DELETE').mockImplementation((() => {
      if (refuse) return Promise.resolve({ error: { code: 'obs.extra_in_group' }, response: new Response(null, { status: 409 }) })
      now = [{ ...source('Chat', 'Game'), scenes: ['Game', 'Chatting'] }]
      return Promise.resolve({ response: new Response(null, { status: 204 }) })
    }) as never)
    const w = mount(ObsSourcesPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    const button = () => w.find<HTMLButtonElement>(`button[aria-label="${t('obsSources.removeExtraFor', { name: t('obsSources.names.chat') })}"]`)
    const answer = async (label: string) => {
      await button().trigger('click')
      await flushPromises()
      const dialog = w.get('dialog[open]')
      expect(dialog.text()).toContain(t('obsSources.removeExtraText', { name: 'Chat' }))
      expect(dialog.get('li').text()).toBe(t('obsSources.removeExtraLine', { name: 'Chat 2', scenes: 'Chatting' }))
      await dialog.findAll('button').find((b) => b.text() === label)!.trigger('click')
      await flushPromises()
    }
    // The focus is what a cancel goes back to: the button keeps it while the Host is asked.
    button().element.focus()
    await answer(t('features.cancel'))
    expect(document.activeElement).toBe(button().element)
    expect(remove).not.toHaveBeenCalled()
    await answer(t('obsSources.removeExtra'))
    expect(remove).toHaveBeenCalledOnce()
    // Refused: the warning and its button stay.
    expect(button().element.disabled).toBe(false)
    refuse = false
    await answer(t('obsSources.removeExtra'))
    expect(remove).toHaveBeenLastCalledWith('/api/admin/obs/sources/extra', { body: { overlay: '/overlay/chat/', keep: 'Chat', remove: ['Chat 2'] } })
    expect(button().exists()).toBe(false)
    expect(document.activeElement?.id).toBe('obs-scene')
  })

  it('asks once for two clicks with the switches waiting, and says so when no second source is left', async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
    const source = (name: string, scene: string) => ({ name, overlay: '/overlay/chat/', scenes: [scene], indirect: [] })
    let now = [source('Chat', 'Game'), source('Chat 2', 'Chatting')]
    const answers: (() => void)[] = []
    const get = vi.spyOn(client, 'GET').mockImplementation(((path: string) => {
      const answer = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) })
      if (path === '/api/admin/obs/sources/extra') return new Promise((r) => answers.push(() => r(answer({ kept: 'Chat', removed: now.slice(1).map((s) => s.name) }))))
      return Promise.resolve(answer(path === '/api/admin/obs/sources' ? { ...structuredClone(sources), sources: now } : []))
    }) as never)
    const asked = () => get.mock.calls.filter((c) => (c as unknown[])[0] === '/api/admin/obs/sources/extra').length
    const w = mount(ObsSourcesPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    const button = () => w.find<HTMLButtonElement>(`button[aria-label="${t('obsSources.removeExtraFor', { name: t('obsSources.names.chat') })}"]`)
    const alerts = () => w.get<HTMLInputElement>(`input[aria-label="${t('obsSources.inSceneFor', { name: t('obsSources.names.alerts'), scene: 'Game' })}"]`)

    button().element.focus()
    await button().trigger('click')
    await button().trigger('click')
    expect(asked()).toBe(1)
    expect(alerts().element.disabled).toBe(true)
    expect(document.activeElement).toBe(button().element)
    answers[0]()
    await flushPromises()
    expect(alerts().element.disabled).toBe(false)
    await w.get('dialog[open]').findAll('button').find((b) => b.text() === t('features.cancel'))!.trigger('click')

    // Taken out in OBS meanwhile: nothing to ask, the warning goes and the focus moves on.
    now = now.slice(0, 1)
    await button().trigger('click')
    expect(asked()).toBe(2)
    answers[1]()
    await flushPromises()
    expect(w.find('dialog[open]').exists()).toBe(false)
    expect(button().exists()).toBe(false)
    expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ severity: 'info', summary: t('obsSources.noExtra', { name: t('obsSources.names.chat') }) }))
    expect(document.activeElement?.id).toBe('obs-scene')
  })

  it('shows a switch on but disabled, with how, where the overlay is only in a group or a nested scene', async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
    const only = (name: string, overlay: string, via: 'group' | 'nested') => ({ name, overlay, scenes: ['Game'], indirect: [{ scene: 'Game', via }] })
    const data = {
      ...sources,
      sources: [
        only('Chat', '/overlay/chat/', 'group'),
        only('Alerts', '/overlay/alerts/', 'nested'),
        // A second source of the sound is an item of the scene itself, so that one can be taken out.
        only('Sound', '/overlay/sound/', 'nested'),
        { name: 'Sound 2', overlay: '/overlay/sound/', scenes: ['Game'], indirect: [] },
      ],
    }
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data: path === '/api/admin/obs/sources' ? data : [],
        response: new Response(null, { status: 200 }),
      })) as never)
    const w = mount(ObsSourcesPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    const cell = (id: string) => {
      const input = w.get(`input[aria-label="${t('obsSources.inSceneFor', { name: t(`obsSources.names.${id}`), scene: 'Game' })}"]`)
      const element = input.element as HTMLInputElement
      return [element.checked, element.disabled, element.closest('td')!.textContent!.trim()]
    }
    expect(cell('chat')).toEqual([true, true, t('obsSources.via.group')])
    expect(cell('alerts')).toEqual([true, true, t('obsSources.via.nested')])
    expect(cell('sound')).toEqual([true, false, ''])
  })

  it('shows another scene from the list, moves focus to the picker and leaves the scene on air alone', async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data: path === '/api/admin/obs/sources' ? sources : [],
        response: new Response(null, { status: 200 }),
      })) as never)
    const put = vi.spyOn(client, 'PUT')
    const w = mount(ObsSourcesPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    const chat = () => w.findAll('tbody tr').find((r) => r.text().includes(t('obsSources.names.chat')))!
    expect(w.text()).toContain(t('obsSources.switchHint'))
    expect(w.get('#obs-scene').text()).toBe('Game（直播中）')

    await chat().findAll('.others button').find((b) => b.text() === 'Chatting')!.trigger('click')
    await flushPromises()

    expect(w.text()).toContain(t('obsSources.inScene', { scene: 'Chatting' }))
    expect((chat().get('input[role="switch"]').element as HTMLInputElement).checked).toBe(true)
    expect(chat().findAll('.others button').map((b) => b.text())).toEqual([t('obsSources.liveScene', { scene: 'Game' })])
    expect(document.activeElement?.id).toBe('obs-scene')
    expect(put).not.toHaveBeenCalled()
  })
})
