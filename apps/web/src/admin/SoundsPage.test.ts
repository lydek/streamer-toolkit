// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import FilePick from './FilePick.vue'
import SoundsPage from './SoundsPage.vue'
import * as sounds from './sounds'
import { testRouter } from './testRouter'

vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))

const stubBrowser = () => vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))

describe('SoundsPage', () => {
  it('shows where each sound is used and saves its volume when the slider is let go', async () => {
    stubBrowser()
    const sound = { id: 's1', label: 'Ding', volume: 80, used_by: ['checkin.full'], duration_ms: 1240 }
    vi.spyOn(client, 'GET').mockImplementation((async (path: string) => ({
      data: path === '/api/admin/sounds' ? { sounds: [sound], slots: {}, built_in_volumes: {}, volume: 100 } : [],
      response: new Response(null, { status: 200 }),
    })) as never)
    const put = vi
      .spyOn(client, 'PUT')
      .mockResolvedValue({ data: { ...sound, volume: 40 }, response: new Response(null, { status: 200 }) } as never)
    const wrapper = mount(SoundsPage, { global: { plugins: [testRouter(), i18n, OpenVue] } })
    await flushPromises()
    expect(wrapper.get('li.sound .used').text()).toBe(i18n.global.t('sound.where.checkinFull'))
    expect(wrapper.get('li.sound .length').text()).toBe(i18n.global.t('sound.seconds', { s: '1.2' }))
    await wrapper.get('#sound-volume-s1').setValue('40')
    await flushPromises()
    expect(put.mock.calls).toEqual([
      ['/api/admin/sounds/{id}', { params: { path: { id: 's1' } }, body: { label: 'Ding', volume: 40 } }],
    ])
    wrapper.unmount()
    vi.restoreAllMocks()
  })

  it('shows the length of a sound just imported once it is measured', async () => {
    stubBrowser()
    const sound = { id: 's1', label: 'Ding', volume: 80, used_by: [], used_by_combos: [], duration_ms: null as number | null }
    let listed: (typeof sound)[] = []
    vi.spyOn(client, 'GET').mockImplementation((async (path: string) => ({
      data: path === '/api/admin/sounds' ? { sounds: structuredClone(listed), slots: {}, built_in_volumes: {}, volume: 100 } : [],
      response: new Response(null, { status: 200 }),
    })) as never)
    vi.spyOn(client, 'POST').mockImplementation((async () => {
      listed = [sound]
      return { data: sound, response: new Response(null, { status: 201 }) }
    }) as never)
    let measured!: () => void
    vi.spyOn(sounds, 'measureUnmeasured').mockReturnValue(new Promise((r) => (measured = r)))
    const wrapper = mount(SoundsPage, { global: { plugins: [testRouter(), i18n, OpenVue] } })
    await flushPromises()
    wrapper.getComponent(FilePick).vm.$emit('pick', [new File(['x'], 'ding.wav')])
    await flushPromises()
    expect(wrapper.get('li.sound .length').text()).toBe('')
    listed = [{ ...sound, duration_ms: 1240 }]
    measured()
    await flushPromises()
    expect(wrapper.get('li.sound .length').text()).toBe(i18n.global.t('sound.seconds', { s: '1.2' }))
    wrapper.unmount()
    vi.restoreAllMocks()
  })

  it('keeps what the latest read says when an older read of the sounds answers last', async () => {
    stubBrowser()
    const sound = { id: 's1', label: 'Ding', volume: 80, used_by: [], used_by_combos: [] }
    const list = (volume: number) => ({
      data: { sounds: [{ ...sound, volume }], slots: {}, built_in_volumes: {}, volume: 100 },
      response: new Response(null, { status: 200 }),
    })
    const reads: ((v: unknown) => void)[] = []
    let first = true
    vi.spyOn(client, 'GET').mockImplementation(((path: string) => {
      if (path !== '/api/admin/sounds') return Promise.resolve({ data: [], response: new Response(null, { status: 200 }) })
      if (first) {
        first = false
        return Promise.resolve(list(80))
      }
      return new Promise((r) => reads.push(r))
    }) as never)
    vi.spyOn(client, 'PUT').mockImplementation(((_p: string, init: { body: { volume: number } }) =>
      Promise.resolve({ data: { ...sound, volume: init.body.volume }, response: new Response(null, { status: 200 }) })) as never)
    const wrapper = mount(SoundsPage, { global: { plugins: [testRouter(), i18n, OpenVue] } })
    await flushPromises()
    await wrapper.get('#sound-volume-s1').setValue('40')
    await flushPromises()
    await wrapper.get('#sound-volume-s1').setValue('30')
    await flushPromises()
    expect(reads).toHaveLength(2)
    // The newer read answers first; the older one, with 40, comes after it.
    reads[1]!(list(30))
    await flushPromises()
    reads[0]!(list(40))
    await flushPromises()
    expect((wrapper.get('#sound-volume-s1').element as HTMLInputElement).value).toBe('30')
    wrapper.unmount()
    vi.restoreAllMocks()
  })

  // Vue drops the emits of an unmounted component, and the search unmounts a row.
  it('shows a sound\'s new name when the search took its row away before the save finished', async () => {
    stubBrowser()
    let sounds = Array.from({ length: 20 }, (_, i) => ({ id: `s${i}`, label: `Ding ${i}`, volume: 80, used_by: [], used_by_combos: [] }))
    vi.spyOn(client, 'GET').mockImplementation((async (path: string) => ({
      data: path === '/api/admin/sounds' ? { sounds: structuredClone(sounds), slots: {}, built_in_volumes: {}, volume: 100 } : [],
      response: new Response(null, { status: 200 }),
    })) as never)
    let save!: () => void
    vi.spyOn(client, 'PUT').mockImplementation(((_path: string, init: { body: { label: string } }) =>
      new Promise((resolve) => {
        save = () => {
          sounds = [{ ...sounds[0]!, label: init.body.label }, ...sounds.slice(1)]
          resolve({ data: structuredClone(sounds[0]), response: new Response(null, { status: 200 }) })
        }
      })) as never)
    const wrapper = mount(SoundsPage, { global: { plugins: [testRouter(), i18n, OpenVue] } })
    await flushPromises()
    const input = wrapper.get('li.sound .name')
    await input.setValue('Renamed')
    await input.trigger('blur')
    await flushPromises()
    const search = wrapper.get('.shown-search')
    await search.setValue('zzzz')
    expect(wrapper.findAll('li.sound')).toHaveLength(0)
    save()
    await flushPromises()
    await search.setValue('')
    expect((wrapper.get('li.sound .name').element as HTMLInputElement).value).toBe('Renamed')
    wrapper.unmount()
    vi.restoreAllMocks()
  })

  it('shows the master volume and saves it on release', async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
    vi.spyOn(client, 'GET').mockImplementation((async (path: string) => ({
      data: path === '/api/admin/sounds' ? { sounds: [], slots: {}, built_in_volumes: {}, volume: 80 } : [],
      response: new Response(null, { status: 200 }),
    })) as never)
    const put = vi.spyOn(client, 'PUT').mockResolvedValue({ data: undefined, response: new Response(null, { status: 204 }) } as never)
    const wrapper = mount(SoundsPage, { global: { plugins: [testRouter(), i18n, OpenVue] } })
    await flushPromises()
    const slider = wrapper.get<HTMLInputElement>('#sound-master')
    expect(slider.element.value).toBe('80')
    await slider.setValue('60')
    await flushPromises()
    expect(put.mock.calls).toEqual([['/api/admin/sounds/volume', { body: { volume: 60 } }]])
    wrapper.unmount()
  })

  describe('with combos', () => {
    const file = (id: string, label: string, used_by_combos: { id: string; label: string }[] = []) => ({
      id,
      kind: 'file' as const,
      label,
      volume: 100,
      duration_ms: 1000,
      steps: [],
      used_by: [],
      used_by_combos,
    })
    const combo = {
      ...file('c1', 'Claps'),
      kind: 'combo' as const,
      steps: [{ type: 'sound' as const, sound_id: 's1', volume: 100, repeat: 2, gap_ms: 100 }],
    }
    const mountWith = async (sounds: unknown[]) => {
      stubBrowser()
      vi.spyOn(client, 'GET').mockImplementation((async (path: string) => ({
        data: path === '/api/admin/sounds' ? { sounds, slots: {}, built_in_volumes: {}, volume: 100 } : [],
        response: new Response(null, { status: 200 }),
      })) as never)
      const wrapper = mount(SoundsPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
      await flushPromises()
      return wrapper
    }
    const button = (wrapper: ReturnType<typeof mount>, label: string) => wrapper.findAll('button').find((b) => b.text() === label)

    it('lists a combo among the sounds, marked, and opens the editor for a new one', async () => {
      const wrapper = await mountWith([file('s1', 'Ding', [{ id: 'c1', label: 'Claps' }]), combo])
      expect(wrapper.findAll('.sounds > li')).toHaveLength(2)
      expect(wrapper.get('.combo .tag').text()).toBe(i18n.global.t('sound.combo.tag'))
      await button(wrapper, i18n.global.t('sound.combo.new'))!.trigger('click')
      expect(wrapper.find('form.editor').exists()).toBe(true)
      wrapper.unmount()
      vi.restoreAllMocks()
    })

    it('cannot start a combo before there is a file to play', async () => {
      const wrapper = await mountWith([])
      expect(button(wrapper, i18n.global.t('sound.combo.new'))!.attributes('disabled')).toBeDefined()
      wrapper.unmount()
      vi.restoreAllMocks()
    })

    it('warns when deleting a sound a combo plays, and does not offer to', async () => {
      const wrapper = await mountWith([file('s1', 'Ding', [{ id: 'c1', label: 'Claps' }]), combo])
      await wrapper.get('li.sound button.delete, li.sound [aria-label="' + i18n.global.t('sound.delete') + ' Ding"]').trigger('click')
      expect(wrapper.get('li.sound .confirm').text()).toContain(i18n.global.t('sound.combo.inUse', { combos: 'Claps' }))
      const confirm = wrapper.findAll('li.sound .confirm button').find((b) => b.text() === i18n.global.t('sound.confirmDelete'))!
      expect(confirm.attributes('disabled')).toBeDefined()
      wrapper.unmount()
      vi.restoreAllMocks()
    })
  })
})
