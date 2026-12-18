// Looks to compare for eyes that tire of the screen (prototype only): new dark palettes beside the app's own themes, and
// a roomier type. Each choice applies at once and is kept in localStorage; nothing here reaches the app's theme setting.
import { ref, watch } from 'vue'
import { THEMES, type ThemeColors, type ThemeId, applyTheme, themeVars } from '../src/admin/themes'

const status = { pink: '#e58fbd', teal: '#5cc9bd', onYellow: '#2a2205' }

/** Not white on near-black: the text a step down, the page lifted, the accent less saturated. */
const soft: ThemeColors = {
  scheme: 'dark',
  s0: '#e3e6ef', s300: '#c3c8d8', s400: '#a0a6ba', s500: '#777d93', s600: '#585d73',
  s700: '#42475c', s800: '#32374b', s900: '#252a3d', s950: '#181b2b',
  primary: '#bfa8ec', primary600: '#8f78c4', onPrimary: '#1b1233',
  green: '#6fcf97', yellow: '#e6c76e', red: '#f09a9a', blue: '#7fabe8', ...status,
}

/** Same blue, text a step brighter so words stand out from the page. */
const softText: ThemeColors = {
  ...soft,
  s0: '#f0f2f8', s300: '#d3d8e6', s400: '#b4bacd',
}

/** Same blue, page and cards a step darker so the gap to the text is wider. */
const softDeep: ThemeColors = {
  ...soft,
  s700: '#3a3f55', s800: '#2a2f44', s900: '#1a1e30', s950: '#12152a',
}

/** Warm grey, for a room with the lights on. */
const warm: ThemeColors = {
  scheme: 'dark',
  s0: '#e9e5df', s300: '#cbc5bc', s400: '#a39c91', s500: '#7e776c', s600: '#5f594f',
  s700: '#47423a', s800: '#38342d', s900: '#2b2823', s950: '#1d1b18',
  primary: '#d8b07a', primary600: '#b08a55', onPrimary: '#2a1b08',
  green: '#8dcf9a', yellow: '#e8cb70', red: '#ee9488', blue: '#8db4de', pink: '#de9bbb', teal: '#62c4b6', onYellow: '#2a2205',
}

/** Low-glare pair: borders close to the cards, so layers show by background steps rather than bright lines. */
const calmSlate: ThemeColors = {
  scheme: 'dark',
  s0: '#e6e9f0', s300: '#c5cbd8', s400: '#9ca4b5', s500: '#6e7688', s600: '#495062',
  s700: '#353b4a', s800: '#292e3b', s900: '#1f232e', s950: '#14171f',
  primary: '#bfa8ec', primary600: '#967cc9', onPrimary: '#19112b',
  green: '#6ec792', yellow: '#dfc16e', red: '#e58e8e', blue: '#7ea8de', pink: '#dc8fb6', teal: '#5cbeb2', onYellow: '#241d06',
}

const studioWarm: ThemeColors = {
  scheme: 'dark',
  s0: '#e7e4de', s300: '#c7c2b9', s400: '#9e988e', s500: '#746e65', s600: '#504b44',
  s700: '#3c3832', s800: '#2f2c27', s900: '#24221e', s950: '#181613',
  primary: '#d4ad7a', primary600: '#ae8858', onPrimary: '#241707',
  green: '#82c48f', yellow: '#e0c26c', red: '#e38d82', blue: '#86acd4', pink: '#d896b3', teal: '#62bdb0', onYellow: '#241d06',
}

/** Neutral grey with no hue, and nothing that is simply fine lit up: green, blue, teal and pink all become grey, so only
 *  amber (waiting) and red (failed) stand out. The accent is a light grey, for the current tab and the main button. */
const quiet: ThemeColors = {
  scheme: 'dark',
  s0: '#e4e4e7', s300: '#c4c4ca', s400: '#9a9aa3', s500: '#71717a', s600: '#52525b',
  s700: '#2e2e33', s800: '#252529', s900: '#1c1c1f', s950: '#141416',
  primary: '#d4d4d8', primary600: '#a1a1aa', onPrimary: '#18181b',
  green: '#a1a1aa', yellow: '#d9b36c', red: '#e08a8a', blue: '#a1a1aa', pink: '#a1a1aa', teal: '#a1a1aa', onYellow: '#241d06',
}

export const PALETTES = [
  { id: 'default', label: '原樣', hint: '薰衣草（現行預設）' },
  { id: 'soft', label: '柔和深藍', hint: '字不純白、底拉亮、主色降彩度', colors: soft },
  { id: 'softText', label: '柔和・字更亮', hint: '同柔和深藍，字亮一階（約 15:1）', colors: softText },
  { id: 'softDeep', label: '柔和・底更深', hint: '同柔和深藍，底與卡片再暗一階', colors: softDeep },
  { id: 'warm', label: '暖炭灰', hint: '偏暖的灰、琥珀主色', colors: warm },
  { id: 'calmSlate', label: '靜謐石板', hint: '', colors: calmSlate },
  { id: 'studioWarm', label: '錄音室暖灰', hint: '', colors: studioWarm },
  { id: 'quiet', label: '靜默中性', hint: '無色偏灰；正常狀態不亮色，只剩琥珀與紅', colors: quiet },
  { id: 'graphite', label: '石墨', hint: '內建：中性灰、藍主色' },
  { id: 'mocha', label: '摩卡', hint: '內建：暖咖啡' },
  { id: 'daylight', label: '日光', hint: '內建：淺色' },
] as const
export type PaletteId = (typeof PALETTES)[number]['id']

export const FONTS = [
  { id: 'off', label: '字體：微軟正黑' },
  { id: 'noto', label: '字體：Noto Sans TC', hint: '本機已安裝，有 500 字重' },
] as const

export const ROOMY = [
  { id: 'off', label: '字距行距：原樣' },
  { id: 'on', label: '字距行距：寬鬆', hint: '行高 1.7、字距 +0.01em' },
] as const

const read = <T extends string>(key: string, ok: readonly T[], fallback: T) => {
  const v = localStorage.getItem(key) as T | null
  return v && ok.includes(v) ? v : fallback
}
export const palette = ref<PaletteId>(read('proto.palette', PALETTES.map((p) => p.id), 'default'))
export const font = ref<'off' | 'noto'>(read('proto.font', ['off', 'noto'], 'off'))
export const roomy = ref<'off' | 'on'>(read('proto.roomy', ['off', 'on'], 'off'))

function paint() {
  const root = document.documentElement
  const found = PALETTES.find((p) => p.id === palette.value)
  if (!found || found.id === 'default') return false
  if ('colors' in found) {
    applyTheme('graphite')
    for (const [name, value] of Object.entries(themeVars(found.colors))) root.style.setProperty(name, value)
    root.dataset.theme = found.id
  } else applyTheme(found.id in THEMES ? (found.id as ThemeId) : 'lavender')
  return true
}

/** Whether what the document has is what the choice says; the app's own theme painting puts its own back at times. */
const wanted = () => {
  const found = PALETTES.find((p) => p.id === palette.value)
  if (!found || found.id === 'default') return true
  const expected = 'colors' in found ? found.colors.s950 : THEMES[found.id as ThemeId].s950
  return document.documentElement.style.getPropertyValue('--p-surface-950') === expected
}

export function startLooks() {
  const root = document.documentElement
  watch(palette, (id) => {
    localStorage.setItem('proto.palette', id)
    if (id === 'default') applyTheme('lavender')
    else paint()
  })
  watch(
    roomy,
    (v) => {
      localStorage.setItem('proto.roomy', v)
      root.classList.toggle('proto-roomy', v === 'on')
    },
    { immediate: true },
  )
  watch(
    font,
    (v) => {
      localStorage.setItem('proto.font', v)
      root.classList.toggle('proto-noto', v === 'noto')
    },
    { immediate: true },
  )
  paint()
  new MutationObserver(() => {
    if (!wanted()) paint()
  }).observe(root, { attributes: true, attributeFilter: ['style', 'data-theme'] })
}
