// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import { i18n } from '../i18n'
import ImageCropper from './ImageCropper.vue'

describe('ImageCropper', () => {
  it('saves on the release of an arrow, not of the key that brought the focus', async () => {
    const w = mount(ImageCropper, { global: { plugins: [i18n] }, props: { src: '', width: 200, height: 100, modelValue: { x: 0, y: 0, w: 50, h: 50 } } })
    for (const key of ['Tab', 'Shift', 'a']) await w.get('.frame').trigger('keyup', { key })
    expect(w.emitted('commit')).toBeUndefined()
    await w.get('.frame').trigger('keydown', { key: 'ArrowRight' })
    expect(w.emitted('commit')).toBeUndefined()
    await w.get('.frame').trigger('keyup', { key: 'ArrowRight' })
    expect(w.emitted('commit')).toHaveLength(1)
  })

  it('saves once when the focus leaves with an arrow held', async () => {
    const w = mount(ImageCropper, { global: { plugins: [i18n] }, props: { src: '', width: 200, height: 100, modelValue: { x: 0, y: 0, w: 50, h: 50 } } })
    await w.get('.frame').trigger('keydown', { key: 'ArrowRight' })
    await w.get('.frame').trigger('blur')
    expect(w.emitted('commit')).toHaveLength(1)
    await w.get('.frame').trigger('keyup', { key: 'ArrowRight' })
    expect(w.emitted('commit')).toHaveLength(1)
  })
})
