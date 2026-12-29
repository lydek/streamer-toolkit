// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { ApiError, type Schemas, client } from './api'
import type { Combo } from './combo'
import ComboEditor from './ComboEditor.vue'
import { previewUrl, stopPreview } from './preview'
import limits from '../api/limits.json'

const toggled = vi.hoisted(() => [] as [string, unknown][])
vi.mock('./preview', async (original) => {
  const real = await original<typeof import('./preview')>()
  return { ...real, toggleTimelinePreview: (key: string, points: unknown) => toggled.push([key, points]) }
})

const t = i18n.global.t
const file = (id: string, label: string, duration_ms: number | null): Schemas['Sound'] => ({
  id,
  kind: 'file',
  label,
  volume: 100,
  duration_ms,
  steps: [],
  used_by: [],
  used_by_combos: [],
})
const FILES = [file('a', 'Ding', 1000), file('b', 'Clap', 2000)]
const ok = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) }) as never

beforeEach(() => {
  toggled.length = 0
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
})
afterEach(() => {
  stopPreview()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

const mountEditor = (props: { combo?: Combo } = {}) =>
  mount(ComboEditor, { props: { files: FILES, ...props }, global: { plugins: [i18n, OpenVue] }, attachTo: document.body })

describe('ComboEditor', () => {
  it('starts with one sound step, and saves a new combo without the editor’s own step keys', async () => {
    const post = vi.spyOn(client, 'POST').mockResolvedValue(ok({ ...FILES[0], id: 'c1', kind: 'combo' }))
    const wrapper = mountEditor()
    await wrapper.get('input.name, .name input, input[maxlength="100"]').setValue('  Two claps ')
    await wrapper.findAll('button').find((b) => b.text() === t('sound.combo.addWait'))!.trigger('click')
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/sounds/combos', {
      body: {
        label: '  Two claps ',
        volume: 100,
        steps: [
          { type: 'sound', sound_id: 'a', volume: 100, repeat: 1, gap_ms: 100 },
          { type: 'wait', ms: 500 },
        ],
      },
    })
    expect(wrapper.emitted('saved')).toHaveLength(1)
    wrapper.unmount()
  })

  it('says why it cannot be saved as soon as it is so: no sound step left', async () => {
    const wrapper = mountEditor()
    await wrapper.get('input[maxlength="100"]').setValue('x')
    await wrapper.get(`button[aria-label="${t('sound.combo.remove', { n: 1 })}"]`).trigger('click')
    expect(wrapper.get('[role="alert"]').text()).toBe(t('sound.combo.error.noSound'))
    expect(wrapper.get<HTMLButtonElement>('button[type="submit"]').element.disabled).toBe(true)
    wrapper.unmount()
  })

  it('removes one step for a double click', async () => {
    const steps = ['a', 'b', 'a'].map((sound_id) => ({ type: 'sound' as const, sound_id, volume: 100, repeat: 1, gap_ms: 0 }))
    const wrapper = mountEditor({ combo: { ...file('c1', 'Claps', 1000), kind: 'combo' as const, steps } })
    const first = () => wrapper.get(`button[aria-label="${t('sound.combo.remove', { n: 1 })}"]`)
    await first().trigger('click', { detail: 1 })
    await first().trigger('click', { detail: 2 })
    expect(wrapper.findAll('ol > li')).toHaveLength(2)
    // The next step's first control, not its own delete button.
    expect(document.activeElement?.getAttribute('aria-label')).toBe(t('sound.combo.pick', { n: 1 }))
    wrapper.unmount()
  })

  it('names the combo limits from limits.json', () => {
    const { comboStepsMax, comboRepeatMax, comboPointsMax, comboGapMaxMs, comboLengthMaxMs } = limits.sound
    const sound = (repeat: number, gap_ms: number) => ({ type: 'sound' as const, sound_id: 'a', volume: 100, repeat, gap_ms })
    const shown = (steps: ReturnType<typeof sound>[]) => {
      const wrapper = mountEditor({ combo: { ...file('c1', 'Claps', 1000), kind: 'combo' as const, volume: 100, steps } })
      const text = wrapper.get('[role="alert"]').text()
      wrapper.unmount()
      return text
    }
    expect(shown(Array.from({ length: comboStepsMax + 1 }, () => sound(1, 0)))).toBe(`最多 ${comboStepsMax} 步。`)
    const full = Math.ceil((comboPointsMax + 1) / comboRepeatMax)
    expect(full).toBeLessThanOrEqual(comboStepsMax)
    expect(shown(Array.from({ length: full }, () => sound(comboRepeatMax, 0)))).toBe(`展開後最多 ${comboPointsMax} 個播放點。`)
    expect(comboRepeatMax * comboGapMaxMs).toBeGreaterThan(comboLengthMaxMs)
    expect(shown([sound(comboRepeatMax, comboGapMaxMs)])).toBe(`總長度最多 ${comboLengthMaxMs / 1000} 秒。`)
  })

  it('shows the Host’s refusal and keeps the editor open', async () => {
    vi.spyOn(client, 'POST').mockRejectedValue(new ApiError('sound.combo_too_long'))
    const wrapper = mountEditor()
    await wrapper.get('input[maxlength="100"]').setValue('x')
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(wrapper.get('[role="alert"]').text()).not.toBe('')
    expect(wrapper.emitted('saved')).toBeUndefined()
    wrapper.unmount()
  })

  it('changes an existing combo by its ID', async () => {
    const combo = {
      ...file('c1', 'Claps', 3000),
      kind: 'combo' as const,
      volume: 90,
      steps: [{ type: 'sound' as const, sound_id: 'b', volume: 60, repeat: 3, gap_ms: 200 }],
    }
    const put = vi.spyOn(client, 'PUT').mockResolvedValue(ok(combo))
    const wrapper = mountEditor({ combo })
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/sounds/combos/{id}', { params: { path: { id: 'c1' } }, body: { label: 'Claps', volume: 90, steps: combo.steps } })
    wrapper.unmount()
  })

  it('previews the steps as they are now, at the step times the combo volume', async () => {
    const combo = { ...file('c1', 'Claps', 3000), kind: 'combo' as const, volume: 50, steps: [{ type: 'sound' as const, sound_id: 'b', volume: 80, repeat: 2, gap_ms: 250 }] }
    const wrapper = mountEditor({ combo })
    await wrapper.findAll('button').find((b) => b.text() === t('sound.play'))!.trigger('click')
    expect(toggled).toEqual([
      [
        'combo:c1',
        [
          { url: '/sounds/b', atMs: 0, volume: 40 },
          { url: '/sounds/b', atMs: 250, volume: 40 },
        ],
      ],
    ])
    wrapper.unmount()
  })

  it('stops its preview when it goes away', async () => {
    vi.stubGlobal('Audio', class { volume = 1; play = () => Promise.resolve(); pause() {} })
    const { togglePreview } = await vi.importActual<typeof import('./preview')>('./preview')
    togglePreview('combo:new')
    expect(previewUrl.value).toBe('combo:new')
    mountEditor().unmount()
    expect(previewUrl.value).toBeUndefined()
  })
})
