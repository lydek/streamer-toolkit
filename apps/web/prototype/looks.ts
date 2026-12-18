// Looks to compare for eyes that tire of the screen (prototype only): four dark and light pairs (靜默, 石板, 暖調,
// 高對比) meant to replace the app's ten themes, and a roomier type. Each choice applies at once and is kept in
// localStorage; nothing here reaches the app's theme setting.
import { ref, watch } from 'vue'
import { paintedTheme } from '../src/admin/theme'
import { THEMES, type ThemeColors, type ThemeId, applyTheme, themeVars } from '../src/admin/themes'

/** Low-glare pair: borders close to the cards, so layers show by background steps rather than bright lines. */
const calmSlate: ThemeColors = {
  scheme: 'dark',
  s0: '#e6e9f0', s300: '#c5cbd8', s400: '#9ca4b5', s500: '#6e7688', s600: '#495062',
  // The lightness steps of 靜默中性 with a faint slate cast: the first try's blue ran together with the blue tile icons.
  s700: '#393e4a', s800: '#2b2f39', s900: '#20232b', s950: '#101116',
  primary: '#bfa8ec', primary600: '#967cc9', onPrimary: '#19112b',
  green: '#6ec792', yellow: '#dfc16e', red: '#e58e8e', blue: '#6e93c4', pink: '#dc8fb6', teal: '#5cbeb2', onYellow: '#241d06',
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
  // The page sits one step lower so cards stand off it (s900/s950 1.19, borders s700/s900 1.38).
  s0: '#e6e6ea', s300: '#c7c7cf', s400: '#a3a3ad', s500: '#767680', s600: '#55555f',
  s700: '#383840', s800: '#2c2c33', s900: '#212126', s950: '#101013',
  primary: '#d4d4d8', primary600: '#a1a1aa', onPrimary: '#18181b',
  green: '#a1a1aa', yellow: '#d9b36c', red: '#e08a8a', blue: '#a1a1aa', pink: '#a1a1aa', teal: '#a1a1aa', onYellow: '#241d06',
}

/** 靜默深灰's light side: no hue, the near-black accent with white words; only amber and red keep a colour. */
const quietLight: ThemeColors = {
  scheme: 'light',
  s0: '#18181b', s300: '#3f3f46', s400: '#52525b', s500: '#71717a', s600: '#b4b4bc',
  s700: '#d4d4da', s800: '#e4e4e8', s900: '#ffffff', s950: '#ededf0',
  primary: '#27272a', primary600: '#18181b', onPrimary: '#ffffff',
  green: '#52525b', yellow: '#9a5b00', red: '#b91c1c', blue: '#52525b', pink: '#52525b', teal: '#52525b', onYellow: '#ffffff',
}

/** 錄音室暖灰's light side: 奶茶 with the colour taken down, a low-glare off-white for a room under warm light. */
const warmPaper: ThemeColors = {
  scheme: 'light',
  s0: '#3a3029', s300: '#564a40', s400: '#6e6257', s500: '#887c70', s600: '#c4bab0',
  s700: '#d8cfc5', s800: '#e7e0d7', s900: '#fcfaf6', s950: '#efebe4',
  primary: '#8a6440', primary600: '#74522f', onPrimary: '#fffaf3',
  green: '#2f7a3a', yellow: '#906000', red: '#b23f2e', blue: '#2b6aa8', pink: '#be185d', teal: '#0f766e', onYellow: '#ffffff',
}

export const PALETTES = [
  { id: 'default', label: '原樣', hint: '薰衣草（現行預設）' },
  { id: 'quiet', label: '靜默深灰', hint: '深色・預設', colors: quiet },
  { id: 'quietLight', label: '靜默淺灰', hint: '淺色', colors: quietLight },
  { id: 'calmSlate', label: '靜謐石板', hint: '深色', colors: calmSlate },
  { id: 'daylight', label: '日光', hint: '淺色' },
  { id: 'studioWarm', label: '錄音室暖灰', hint: '深色', colors: studioWarm },
  { id: 'warmPaper', label: '暖紙', hint: '淺色', colors: warmPaper },
  { id: 'contrast', label: '高對比深', hint: '深色' },
  { id: 'contrast-light', label: '高對比淺', hint: '淺色' },
] as const
export type PaletteId = (typeof PALETTES)[number]['id']

// Fonts beside the ones the system has: files in fonts-trial/ named <family>-<weight>.<ext> (git-ignored, see its .gitignore).
const trialFiles = import.meta.glob('./fonts-trial/*.{woff2,otf,ttf}', { query: '?url', import: 'default', eager: true }) as Record<string, string>
const TRIALS = [
  { id: 'lineseed', label: 'LINE Seed TW', hint: '微圓角黑體，400／700' },
  { id: 'gensen', label: '源泉圓體 TW', hint: '圓體，400／700' },
  { id: 'huninn', label: 'jf open 粉圓', hint: '圓體，只有一個字重' },
].filter((t) => Object.keys(trialFiles).some((f) => f.includes(`/${t.id}-`)))
export const FONTS = [
  { id: 'off', label: '字體：微軟正黑' },
  { id: 'noto', label: '字體：Noto Sans TC', hint: '本機已安裝，有 500 字重' },
  ...TRIALS.map((t) => ({ id: t.id, label: `字體：${t.label}`, hint: t.hint })),
] as const
export type FontId = (typeof FONTS)[number]['id']

export const ROOMY = [
  { id: 'off', label: '字距行距：原樣' },
  { id: 'on', label: '字距行距：寬鬆', hint: '行高 1.7、字距 +0.01em' },
] as const

const read = <T extends string>(key: string, ok: readonly T[], fallback: T) => {
  const v = localStorage.getItem(key) as T | null
  return v && ok.includes(v) ? v : fallback
}
// The pick of the comparison (2026-12-19): 靜默中性 with LINE Seed TW, where its files are on this computer.
export const palette = ref<PaletteId>(read('proto.palette', PALETTES.map((p) => p.id), 'quiet'))
const FIRST_FONT: FontId = FONTS.some((f) => f.id === 'lineseed') ? 'lineseed' : 'off'
export const font = ref<FontId>(read('proto.font', FONTS.map((f) => f.id), FIRST_FONT))
export const roomy = ref<'off' | 'on'>(read('proto.roomy', ['off', 'on'], 'off'))

function paint() {
  const root = document.documentElement
  const found = PALETTES.find((p) => p.id === palette.value)
  root.classList.toggle('proto-plain-icons', !!found && found.id !== 'default')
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

const loaded = new Set<string>()
/** Fetches a trial font's files the first time it is chosen, not for every page load. */
function loadTrial(id: string) {
  if (loaded.has(id)) return
  loaded.add(id)
  for (const [file, url] of Object.entries(trialFiles)) {
    const [, name, weight] = /\/(\w+)-(\d+)\./.exec(file) ?? []
    if (name === id) void new FontFace(`trial-${id}`, `url(${url})`, { weight }).load().then((f) => document.fonts.add(f))
  }
}

export function startLooks() {
  const root = document.documentElement
  watch(palette, (id) => {
    localStorage.setItem('proto.palette', id)
    // The app's own theme back, as 設定 saved it.
    if (id === 'default') {
      root.classList.remove('proto-plain-icons')
      applyTheme(paintedTheme.value as ThemeId)
    } else paint()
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
      if (v === 'off') delete root.dataset.font
      else {
        root.dataset.font = v
        loadTrial(v)
      }
    },
    { immediate: true },
  )
  paint()
  new MutationObserver(() => {
    if (!wanted()) paint()
  }).observe(root, { attributes: true, attributeFilter: ['style', 'data-theme'] })
}
