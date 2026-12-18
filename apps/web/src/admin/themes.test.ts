// @vitest-environment jsdom
import { describe, expect, it } from 'vitest'
import { DEFAULT_THEME, THEME_IDS, THEMES, applyTheme, themeVars } from './themes'
import appBar from './AppBar.vue?raw'
import chatLine from './ChatLine.vue?raw'
import style from './style.css?raw'

const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16))
const lum = (c: number[]) =>
  c
    .map((v) => v / 255)
    .map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4))
    .reduce((s, v, i) => s + v * [0.2126, 0.7152, 0.0722][i], 0)
const ratioOf = (a: number[], b: number[]) => {
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x)
  return (hi + 0.05) / (lo + 0.05)
}
const ratio = (a: string, b: string) => ratioOf(rgb(a), rgb(b))
/** `color-mix(in srgb, a pct%, b)`, as the banners and tints draw their background. */
const mixed = (a: string, pct: number, b: string) => rgb(a).map((v, i) => Math.round((v * pct + rgb(b)[i] * (100 - pct)) / 100))
/** A value from themeVars: a hex colour or a color-mix of two. */
const cssColor = (value: string) => {
  const mix = value.match(/^color-mix\(in srgb, (#\w{6}) (\d+)%, (#\w{6})\)$/)
  return mix ? mixed(mix[1], Number(mix[2]), mix[3]) : rgb(value)
}
/** The token a rule really writes its text in, so going back to a weaker one fails. */
const textToken = (source: string, selector: string) =>
  source.match(new RegExp(`^\\${selector} \\{[^}]*?\\scolor: var\\(--p-([a-z0-9-]+)\\)`, 'm'))?.[1]

describe.each(THEME_IDS)('theme %s (WCAG AA)', (id) => {
  const c = THEMES[id]

  it('text and muted text on the page and on cards: at least 4.5:1', () => {
    for (const bg of [c.s900, c.s950]) {
      expect(ratio(c.s0, bg)).toBeGreaterThanOrEqual(4.5)
      expect(ratio(c.s400, bg)).toBeGreaterThanOrEqual(4.5)
    }
  })

  it('the lighter muted text on the viewer dialog tiles (7% text over the card): at least 4.5:1', () => {
    expect(ratioOf(rgb(c.s300), mixed(c.s0, 7, c.s900))).toBeGreaterThanOrEqual(4.5)
  })

  it('field borders and the accent on cards: at least 3:1', () => {
    expect(ratio(c.s500, c.s900)).toBeGreaterThanOrEqual(3)
    expect(ratio(c.primary, c.s900)).toBeGreaterThanOrEqual(3)
  })

  it('the pink and teal stripes on cards: at least 3:1', () => {
    for (const hue of [c.pink, c.teal]) expect(ratio(hue, c.s900)).toBeGreaterThanOrEqual(3)
  })

  it('text on the accent and on yellow: at least 4.5:1', () => {
    expect(ratio(c.onPrimary, c.primary)).toBeGreaterThanOrEqual(4.5)
    expect(ratio(c.onYellow, c.yellow)).toBeGreaterThanOrEqual(4.5)
  })

  it('status colours as text on cards: at least 4.5:1', () => {
    for (const hue of [c.green, c.yellow, c.red, c.blue]) expect(ratio(hue, c.s900)).toBeGreaterThanOrEqual(4.5)
  })

  it('text on a solid status button, also on hover and when pressed: at least 4.5:1', () => {
    for (const hue of [c.green, c.yellow, c.red, c.blue]) {
      const text = c.scheme === 'light' ? rgb(c.s900) : mixed(hue, 18, c.s900)
      for (const bg of [rgb(hue), mixed(hue, 80, c.s0), mixed(hue, 60, c.s0)]) {
        expect(ratioOf(text, bg)).toBeGreaterThanOrEqual(4.5)
      }
    }
  })

  it('status tag text on its tint: at least 4.5:1', () => {
    // Aura's dark Tag: hue-300 on hue-500 at 16% over the card.
    for (const hue of [c.green, c.yellow, c.red, c.blue]) {
      expect(ratioOf(mixed(hue, 80, c.s0), mixed(hue, 16, c.s900))).toBeGreaterThanOrEqual(4.5)
    }
  })

  it.each([
    ['the first-chat and returning tags', chatLine, '.first'],
    ['the bits tag', chatLine, '.bits'],
    ['the skip link', style, '.skip-link'],
  ])('%s on surface 800: at least 4.5:1', (_, source, selector) => {
    const vars: Record<string, string> = { ...themeVars(c), '--p-text-color': c.s0, '--p-primary-color': c.primary }
    const token = textToken(source, selector)
    expect(token).toBeDefined()
    expect(ratioOf(cssColor(vars[`--p-${token}`]), rgb(c.s800))).toBeGreaterThanOrEqual(4.5)
  })

  it('the current sub-tab on surface 800: at least 4.5:1', () => {
    const vars: Record<string, string> = { ...themeVars(c), '--p-primary-color': c.primary }
    const tokens = appBar.match(/^\.sub-tabs a\[aria-current\] \{[^}]*?\scolor: light-dark\(var\(--p-([a-z0-9-]+)\), var\(--p-([a-z0-9-]+)\)\)/m)
    expect(tokens).not.toBeNull()
    const token = c.scheme === 'light' ? tokens![1] : tokens![2]
    expect(ratioOf(cssColor(vars[`--p-${token}`]), rgb(c.s800))).toBeGreaterThanOrEqual(4.5)
  })

  it('banner text on its tint: at least 4.5:1', () => {
    // Missing Twitch permissions use the primary tint (.banner.perm).
    for (const hue of [c.green, c.yellow, c.red, c.primary]) expect(ratioOf(rgb(c.s0), mixed(hue, 14, c.s900))).toBeGreaterThanOrEqual(4.5)
  })
})

describe('applyTheme', () => {
  it('sets the theme on <html> and replaces it with the next one', () => {
    const root = document.createElement('html')
    applyTheme('daylight', root)
    expect(root.dataset.theme).toBe('daylight')
    expect(root.style.getPropertyValue('--p-surface-900')).toBe('#ffffff')
    expect(root.style.getPropertyValue('color-scheme')).toBe('light')
    expect(root.style.getPropertyValue('--p-highlight-color')).toBe('#1a1c2b')

    applyTheme('quiet', root)
    expect(root.dataset.theme).toBe('quiet')
    expect(root.style.getPropertyValue('--p-surface-900')).toBe('#212126')
    expect(root.style.getPropertyValue('color-scheme')).toBe('dark')
  })

  it('lightens shadows on every light theme only, and clears that when switching away', () => {
    const root = document.createElement('html')
    for (const id of THEME_IDS) {
      applyTheme(id, root)
      expect(root.style.getPropertyValue('--tk-shadow-scale'), id).toBe(THEMES[id].scheme === 'light' ? '0.25' : '')
    }
    applyTheme('daylight', root)
    applyTheme('studio-warm', root)
    expect(root.style.getPropertyValue('--tk-shadow-scale')).toBe('')
  })

  it('treats an unknown id as the default theme', () => {
    const root = document.createElement('html')
    applyTheme('studio-warm', root)
    applyTheme('nope', root)
    expect(root.dataset.theme).toBe(DEFAULT_THEME)
    expect(root.style.getPropertyValue('--p-surface-950')).toBe(THEMES[DEFAULT_THEME].s950)
  })

  it('every theme sets the same properties, so switching never leaves one behind', () => {
    const names = Object.keys(themeVars(THEMES[DEFAULT_THEME])).sort()
    for (const id of THEME_IDS) expect(Object.keys(themeVars(THEMES[id])).sort()).toEqual(names)
  })
})
