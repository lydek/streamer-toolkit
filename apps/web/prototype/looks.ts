// Looks to compare for eyes that tire of the screen (prototype only): the type and a roomier spacing. Colours are the
// app's own themes (設定 › 外觀); the tiles' plain icons and the striped notices (many-switch.css) go with all of them.
// Each choice applies at once and is kept in localStorage.
import { ref, watch } from 'vue'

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
// The pick of the comparison (2026-12-19): LINE Seed TW, where its files are on this computer.
const FIRST_FONT: FontId = FONTS.some((f) => f.id === 'lineseed') ? 'lineseed' : 'off'
export const font = ref<FontId>(read('proto.font', FONTS.map((f) => f.id), FIRST_FONT))
export const roomy = ref<'off' | 'on'>(read('proto.roomy', ['off', 'on'], 'off'))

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
  root.classList.add('proto-plain-icons')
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
}
