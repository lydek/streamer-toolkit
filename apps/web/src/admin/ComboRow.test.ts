// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import type { Combo } from './combo'
import ComboRow from './ComboRow.vue'
import { previewUrl, stopPreview } from './preview'

const toggled = vi.hoisted(() => [] as [string, unknown][])
vi.mock('./preview', async (original) => {
  const real = await original<typeof import('./preview')>()
  return { ...real, toggleTimelinePreview: (key: string, points: unknown) => toggled.push([key, points]) }
})

const t = i18n.global.t
const combo: Combo = {
  id: 'c1',
  kind: 'combo',
  label: 'Claps',
  volume: 100,
  duration_ms: 2500,
  steps: [{ type: 'sound', sound_id: 'a', volume: 100, repeat: 2, gap_ms: 300 }],
  used_by: [],
  used_by_combos: [],
}
const mountRow = (usedBy: string[] = [], onDeleted: (c: unknown) => unknown = () => {}) =>
  mount(ComboRow, { props: { combo, usedBy, onDeleted, onError: () => {} }, global: { plugins: [i18n, OpenVue] }, attachTo: document.body })

afterEach(() => {
  toggled.length = 0
  stopPreview()
  vi.restoreAllMocks()
})

describe('ComboRow', () => {
  it('shows its size and where it is used, or that it is not', () => {
    const wrapper = mountRow(['打卡：集滿'])
    expect(wrapper.text()).toContain(t('sound.combo.summary', { n: 1, s: '2.5' }))
    expect(wrapper.get('.used').text()).toBe('打卡：集滿')
    wrapper.unmount()
    const bare = mountRow()
    expect(bare.get('.used').text()).toBe(t('sound.unused'))
    bare.unmount()
  })

  it('previews the combo’s timeline, and shows it playing while it does', async () => {
    const wrapper = mountRow()
    const play = wrapper.get('button.play')
    expect(play.attributes('aria-pressed')).toBe('false')
    await play.trigger('click')
    expect(toggled).toEqual([
      [
        'combo:c1',
        [
          { url: '/sounds/a', atMs: 0, volume: 100 },
          { url: '/sounds/a', atMs: 300, volume: 100 },
        ],
      ],
    ])
    wrapper.unmount()
  })

  it('stops its preview when it goes away', async () => {
    vi.stubGlobal('Audio', class { volume = 1; play = () => Promise.resolve(); pause() {} })
    const { togglePreview } = await vi.importActual<typeof import('./preview')>('./preview')
    togglePreview('combo:c1')
    const wrapper = mountRow()
    expect(wrapper.get('button.play').attributes('aria-pressed')).toBe('true')
    wrapper.unmount()
    expect(previewUrl.value).toBeUndefined()
    vi.unstubAllGlobals()
  })

  it('asks before deleting, then deletes by ID', async () => {
    const del = vi.spyOn(client, 'DELETE').mockResolvedValue({ data: undefined, response: new Response(null, { status: 204 }) } as never)
    const deleted: unknown[] = []
    const wrapper = mountRow(['打卡：集滿'], (c) => deleted.push(c))
    await wrapper.get('button.delete').trigger('click')
    expect(del).not.toHaveBeenCalled()
    expect(wrapper.get('.confirm').text()).toContain('打卡：集滿')
    await wrapper.get('.confirm button').trigger('click')
    await flushPromises()
    expect(del).toHaveBeenCalledWith('/api/admin/sounds/{id}', { params: { path: { id: 'c1' } } })
    expect(deleted).toEqual([combo])
    wrapper.unmount()
  })

  it('reports a delete that ends after a search took the row away', async () => {
    let answer!: (v: unknown) => void
    vi.spyOn(client, 'DELETE').mockReturnValue(new Promise((r) => (answer = r)) as never)
    const deleted: unknown[] = []
    const wrapper = mountRow([], (c) => deleted.push(c))
    await wrapper.get('button.delete').trigger('click')
    await wrapper.get('.confirm button').trigger('click')
    wrapper.unmount()
    answer({ data: undefined, response: new Response(null, { status: 204 }) })
    await flushPromises()
    expect(deleted).toEqual([combo])
  })
})
