// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

const { get, put } = vi.hoisted(() => ({ get: vi.fn(), put: vi.fn() }))
vi.mock('./api', () => ({ api: (p: Promise<unknown>) => p, client: { GET: get, PUT: put } }))

let light = false
let flip: () => void
beforeEach(() => {
  vi.resetModules()
  vi.resetAllMocks()
  localStorage.clear()
  delete document.documentElement.dataset.theme
  light = false
  vi.stubGlobal('matchMedia', () => ({
    get matches() {
      return light
    },
    addEventListener: (_: string, f: () => void) => (flip = f),
    removeEventListener: () => {},
  }))
})
afterEach(() => vi.unstubAllGlobals())

const shown = () => document.documentElement.dataset.theme

it('starts in the cached theme, then takes the saved one and caches its name only', async () => {
  localStorage.setItem('admin-theme', 'mocha')
  let answer!: (v: unknown) => void
  get.mockReturnValue(new Promise((resolve) => (answer = resolve)))
  const { startTheme, loadTheme } = await import('./theme')
  startTheme()
  expect(shown()).toBe('mocha')
  answer('slate')
  await loadTheme()
  expect(shown()).toBe('slate')
  expect({ ...localStorage }).toEqual({ 'admin-theme': 'slate' })
})

it('follows the system between lavender and daylight', async () => {
  get.mockResolvedValue('system')
  const { startTheme, loadTheme, themeChoice } = await import('./theme')
  startTheme()
  await loadTheme()
  expect([themeChoice.value, shown()]).toEqual(['system', undefined])
  light = true
  flip()
  expect(shown()).toBe('daylight')
})

it('shows a pick at once, keeps it over a late read, and puts the saved theme back when saving fails', async () => {
  let answer!: (v: unknown) => void
  get.mockReturnValue(new Promise((resolve) => (answer = resolve)))
  const { startTheme, loadTheme, saveTheme } = await import('./theme')
  startTheme()
  put.mockResolvedValueOnce(undefined)
  const first = saveTheme('sakura')
  expect(shown()).toBe('sakura')
  answer('slate')
  await loadTheme()
  await first
  expect(shown()).toBe('sakura')
  put.mockRejectedValueOnce(new Error('down'))
  await expect(saveTheme('graphite')).rejects.toThrow('down')
  expect(shown()).toBe('sakura')
})

it("keeps the old Aura rule that options and menu items change colour at once, which OpenVue's Aura dropped", async () => {
  const [{ mount }, { default: OpenVue }, { default: Select }, { theme }] = await Promise.all([
    import('@vue/test-utils'),
    import('openvue/config'),
    import('openvue/select'),
    import('./theme'),
  ])
  const wrapper = mount(Select, { global: { plugins: [[OpenVue, { theme: { preset: theme } }]] } })
  const css = [...document.querySelectorAll('style')].map((s) => s.textContent).join('\n')
  expect(css).toMatch(/li\.p-select-option,[^{]*div\.p-menu-item-content,[^{]*\{\s*transition:\s*none;/)
  wrapper.unmount()
})
