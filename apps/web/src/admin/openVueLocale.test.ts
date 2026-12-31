// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import MultiSelect from 'openvue/multiselect'
import Select from 'openvue/select'
import { describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { filterNamePt, openVueLocale } from './openVueLocale'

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

  it('names the months and days in the current language', () => {
    const locale = i18n.global.locale as { value: string }
    // The test setup throws on a missing text, and `en` is not done yet.
    i18n.global.setLocaleMessage('en' as 'zh-TW', i18n.global.getLocaleMessage('zh-TW'))
    locale.value = 'en'
    try {
      expect(openVueLocale()).toMatchObject({ showMonthAfterYear: false, monthNamesShort: expect.arrayContaining(['Nov']) })
    } finally {
      locale.value = 'zh-TW'
    }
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

it.each([['Select', Select], ['MultiSelect', MultiSelect]])('names the search box of a long %s, by its placeholder when it has one', async (_, component) => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  const nameOf = async (props: object) => {
    const w = mount(component as typeof Select, {
      props: { options: ['a', 'b'], filter: true, appendTo: 'self', ...props },
      global: { plugins: [i18n, [OpenVue, { pt: filterNamePt }]] },
      attachTo: document.body,
    })
    ;(w.vm as unknown as { show: () => void }).show()
    await flushPromises()
    const name = w.get('input[role="searchbox"]').attributes('aria-label')
    w.unmount()
    return name
  }
  expect(await nameOf({})).toBe('搜尋')
  expect(await nameOf({ filterPlaceholder: '跳到頁' })).toBe('跳到頁')
})
