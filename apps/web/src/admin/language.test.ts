// @vitest-environment jsdom
import { afterEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { alertTitle } from '../overlay/alerts/alerts'
import { hintText } from '../overlay/songs/hint'
import { onDrawerSubmit } from './drawer'
import { currentLanguage, languageOptions, saveLanguage, startLanguage } from './language'

const { get, put, unbuilt } = vi.hoisted(() => ({ get: vi.fn(), put: vi.fn(), unbuilt: { shown: true } }))
vi.mock('./api', () => ({ api: (p: Promise<unknown>) => p, client: { GET: get, PUT: put } }))
vi.mock('./tabs', () => ({ showUnbuilt: () => unbuilt.shown }))

const t = i18n.global.t as (key: string, named?: Record<string, unknown>) => string
// A function, as the build makes of each text: a plain one would need the compiler the app does not have.
i18n.global.mergeLocaleMessage('zh-TW', { onlyInChinese: () => '只有繁中' })

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  vi.useRealTimers()
  unbuilt.shown = true
  i18n.global.locale.value = 'zh-TW'
  document.documentElement.lang = 'zh-TW'
})

async function start(saved: unknown) {
  get.mockImplementation(async () => {
    if (saved instanceof Error) throw saved
    return saved
  })
  await startLanguage()
}

it.each([
  ['zh-CN', '语言'],
  ['en', 'Language'],
  ['ja', '言語'],
])('starts in the saved %s, with zh-TW for a text it does not have yet', async (saved, text) => {
  await start(saved)
  expect(currentLanguage()).toBe(saved)
  expect(document.documentElement.lang).toBe(saved)
  expect(t('settings.language')).toBe(text)
  // testSetup.ts fails a test on a missing text; here it is missing on purpose.
  const onMissing = i18n.global.getMissingHandler()
  i18n.global.setMissingHandler(() => {})
  try {
    expect(t('onlyInChinese')).toBe('只有繁中')
  } finally {
    i18n.global.setMissingHandler(onMissing)
  }
})

it.each([[null], ['fr'], [new Error('offline')]])('stays in zh-TW when the Host answers %s', async (saved) => {
  vi.spyOn(console, 'error').mockImplementation(() => {})
  await start(saved)
  expect(currentLanguage()).toBe('zh-TW')
  expect(t('settings.language')).toBe('語言')
})

it('outside dev mode offers and starts only in a language whose texts are done', async () => {
  unbuilt.shown = false
  await start('ja')
  expect(currentLanguage()).toBe('zh-TW')
  expect(languageOptions().filter((l) => !l.disabled).map((l) => l.value)).toEqual(['zh-TW'])
})

it.each([
  ['raid', { viewers: 1 }, 'Fish is raiding with 1 viewer!'],
  ['raid', { viewers: 12 }, 'Fish is raiding with 12 viewers!'],
  ['cheer', { bits: 1 }, 'Fish cheered 1 Bit!'],
  ['resubscribe', { months: 3 }, 'Fish resubscribed for 3 months!'],
  ['gift', { count: 1 }, 'Fish gifted 1 sub!'],
] as const)('counts what a %s brings in English: %o', async (kind, amount, text) => {
  await start('en')
  expect(alertTitle({ kind, userName: 'Fish', ...amount })).toBe(text)
})

it('counts the days of a song hint in English', async () => {
  await start('en')
  expect(hintText(t, { title: 'Lemon', days: 1 })).toContain('1 day ago')
  expect(hintText(t, { title: 'Lemon', days: 3 })).toContain('3 days ago')
})

it('starts in zh-TW when the Host does not answer in time, and a late answer changes nothing', async () => {
  vi.useFakeTimers()
  vi.spyOn(console, 'error').mockImplementation(() => {})
  let answer!: (saved: string) => void
  get.mockReturnValue(new Promise((resolve) => (answer = resolve)))
  const started = startLanguage()
  await vi.advanceTimersByTimeAsync(3000)
  await started
  answer('en')
  await vi.advanceTimersByTimeAsync(0)
  expect(currentLanguage()).toBe('zh-TW')
})

it('leaves no timer behind once the Host has answered', async () => {
  vi.useFakeTimers()
  await start(null)
  expect(vi.getTimerCount()).toBe(0)
})

it.each([true, false])('saves settings changed meanwhile before the window reloads, and stays when that fails (%s)', async (saved) => {
  const reload = vi.fn()
  vi.stubGlobal('location', { reload })
  const submit = vi.fn(async () => saved)
  const remove = onDrawerSubmit(submit)
  try {
    expect(await saveLanguage('en')).toBe(saved)
  } finally {
    remove()
  }
  expect(submit).toHaveBeenCalledOnce()
  expect(reload).toHaveBeenCalledTimes(saved ? 1 : 0)
})

it('keeps two sentences apart in English', async () => {
  await start('en')
  expect(t('chatFilter.pasteAdded', { n: 1 }) + t('chatFilter.pasteListed', { n: 2 })).toBe('Added 1. 2 already in the list.')
})
