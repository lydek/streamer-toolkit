// Judges a recorded journey (journeys.mjs). Pure, so the rules are tested without a browser.

// Keystroke-Level Model operators (Card, Moran & Newell), in seconds. They compare paths; they are not stopwatch times.
const THINK = 1.35
const POINT = 1.1
const CLICK = 0.2
const HOME = 0.4
const KEY = 0.28
// A Chinese character takes about three keys in 注音.
const KEYS_PER_CJK = 3

// Our own limits, not a standard: `live` is something done while talking or playing, `setup` is done off stream.
// No limit on the seconds: they mostly follow the steps, and the rest is the text a task needs anyway.
export const LIMITS = {
  live: { steps: 3, pages: 1 },
  setup: { steps: 10, pages: 2 },
}
// WCAG 2.5.8 (AA) minimum target size, in CSS px.
const MIN_TARGET = 24
// WCAG 1.4.3 for text, 1.4.11 for icons.
const lowContrast = (s) => s.contrast != null && s.contrast < (s.iconOnly ? 3 : 4.5)

export const keysFor = (text) => [...text].reduce((n, c) => n + (c.charCodeAt(0) > 0x2e7f ? KEYS_PER_CJK : 1), 0)

export function secondsFor(step) {
  const typing = step.text ? HOME + keysFor(step.text) * KEY : 0
  // Looking for something off screen: one more decision and a move to the scroll wheel.
  const scrolling = step.offScreen ? THINK + HOME : 0
  return THINK + POINT + CLICK + typing + scrolling
}

/** `major` findings make a path hard to use, `minor` ones are worth a look. */
export function judge({ when, steps, error }) {
  const limit = LIMITS[when]
  const seconds = steps.reduce((sum, s) => sum + secondsFor(s), 0)
  const paths = steps.flatMap((s) => [s.from, s.to ?? s.from]).filter((p, i, all) => i === 0 || p !== all[i - 1])
  const pages = Math.max(0, paths.length - 1)
  const major = []
  const minor = []
  const at = (list) => list.map((s) => `第 ${s.n} 步「${s.label}」`).join('、')
  const flag = (into, text, list) => list.length && into.push(`${text}：${at(list)}`)

  if (steps.length > limit.steps) major.push(`步驟太多：${steps.length} 步（上限 ${limit.steps}）`)
  if (pages > limit.pages) major.push(`換頁太多：${pages} 次（上限 ${limit.pages}）`)
  if (new Set(paths).size < paths.length) major.push(`走回頭路：${paths.join(' → ')}`)
  flag(major, '操作後 1 秒內畫面沒有變化', steps.filter((s) => s.responded === false))
  flag(minor, '被通知蓋住', steps.filter((s) => s.underToast))
  flag(minor, '要先捲動才看得到', steps.filter((s) => s.offScreen))
  flag(minor, `目標小於 ${MIN_TARGET}px`, steps.filter((s) => Math.min(s.width, s.height) < MIN_TARGET))
  flag(minor, '只有圖示，沒有文字', steps.filter((s) => s.iconOnly))

  flag(minor, '文字和底色的對比不夠', steps.filter(lowContrast))

  const verdict = error ? '走不完' : major.length ? '難用' : minor.length ? '可改善' : '順手'
  return { verdict, seconds, pages, major, minor }
}
