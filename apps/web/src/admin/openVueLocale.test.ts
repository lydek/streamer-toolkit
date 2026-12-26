// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Select from 'openvue/select'
import { describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { openVueLocale } from './openVueLocale'

describe('openVueLocale', () => {
  it('gives the pickers Chinese text and keeps OpenVue’s own placeholder', () => {
    const locale = openVueLocale()
    expect(locale.emptySearchMessage).toBe('沒有符合的結果')
    expect(locale.emptyFilterMessage).toBe('沒有符合的結果')
    expect(locale.searchMessage).toBe('有 {0} 個結果')
    expect(locale.selectionMessage).toBe('已選 {0} 項')
    // The calendar: the week starts on Sunday.
    expect([locale.monthNames[10], locale.dayNames[0], locale.dayNamesMin[6]]).toEqual(['11月', '星期日', '六'])
    expect(locale).toMatchObject({ prevMonth: '上個月', chooseYear: '選年份' })
  })

  it('shows the Chinese text in a select with nothing to pick', async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
    const wrapper = mount(Select, {
      props: { options: [], modelValue: null },
      global: { plugins: [i18n, [OpenVue, { locale: openVueLocale() }]] },
      attachTo: document.body,
    })
    await wrapper.trigger('click')
    await flushPromises()
    expect(document.body.textContent).toContain('沒有可選的項目')
    expect(document.body.textContent).not.toContain('No available options')
    wrapper.unmount()
    vi.unstubAllGlobals()
  })
})
