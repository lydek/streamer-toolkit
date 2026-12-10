// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import { i18n } from '../i18n'
import HomeTile from './HomeTile.vue'
import { openerSelector } from './page'
import { testRouter } from './testRouter'

const tile = () =>
  mount(HomeTile, {
    props: { id: 'stream-info', name: '直播資訊', icon: 'pi pi-pencil', tint: 'muted', line: { state: 'loading' }, expanded: false, unbuilt: true },
    global: { plugins: [testRouter(), i18n] },
  })

afterEach(() => {
  vi.unstubAllEnvs()
  vi.useRealTimers()
})

it('keeps a feature not built yet a grey block that goes nowhere', () => {
  const w = tile()
  expect(w.get('.tile.off').element.tagName).toBe('DIV')
  expect(w.find('a').exists()).toBe(false)
})

it('opens the page of a feature not built yet in dev mode', () => {
  vi.stubEnv('MODE', 'development')
  const link = tile().get('a.tile')
  expect(link.attributes('href')).toBe('/stream-info')
  // Back on home, focus returns to it (page.ts).
  expect(openerSelector(link.element)).toBe('[data-page-opener="stream-info"]')
})

it('a throttled line rebuilt with the same fields does not hold back the next real change', async () => {
  vi.useFakeTimers()
  const line = (text: string) => ({ state: 'ready' as const, text })
  const w = mount(HomeTile, {
    props: { id: 'chat', name: '聊天室', icon: 'pi pi-comments', tint: 'primary', line: line('a'), expanded: false },
    global: { plugins: [testRouter(), i18n] },
  })
  await w.setProps({ line: line('b') }) // t0: shown at once
  expect(w.text()).toContain('b')
  vi.advanceTimersByTime(3000)
  await w.setProps({ line: line('b') }) // t0+3000: rebuilt with equal fields
  vi.advanceTimersByTime(1000)
  await w.setProps({ line: line('c') }) // t0+4000: still outside the window from t0
  await nextTick()
  expect(w.text()).toContain('c')
})

it('a line that changes only its number or unit is a real change', async () => {
  const line = (num: string, unit: string) => ({ state: 'ready' as const, text: 'x', num, unit })
  const w = mount(HomeTile, {
    // `immediate` like the scene tile, whose scene name is the line's `num`.
    props: { id: 'scene', name: '場景與模式', icon: 'pi pi-images', tint: 'blue', line: line('Game', '個'), expanded: false, immediate: true },
    global: { plugins: [testRouter(), i18n] },
  })
  await w.setProps({ line: line('BRB', '個') })
  expect(w.text()).toContain('BRB')
  await w.setProps({ line: line('BRB', '首') })
  expect(w.text()).toContain('首')
})
