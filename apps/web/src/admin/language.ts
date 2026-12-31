import { i18n } from '../i18n'
import type { Messages } from '../overlay/i18n'
import { type Schemas, api, client } from './api'
import { useDrawer } from './drawer'
import { showUnbuilt } from './tabs'

export type Language = Schemas['AdminLanguage']

/** Each language by its own name, never translated. `ready`: its texts are done; until then only dev mode can pick it. */
const LANGUAGES: { value: Language; label: string; ready: boolean }[] = [
  { value: 'zh-TW', label: '繁體中文', ready: true },
  { value: 'zh-CN', label: '简体中文', ready: false },
  { value: 'en', label: 'English', ready: false },
  { value: 'ja', label: '日本語', ready: false },
]
export const languageOptions = () => LANGUAGES.map(({ ready, ...l }) => ({ ...l, disabled: !ready && !showUnbuilt() }))

// zh-TW is always loaded (src/i18n.ts): a text the others do not have yet shows in it.
const FILES = import.meta.glob<Messages>(['../locales/*/*.json', '!../locales/zh-TW/*.json'], { import: 'default' })

export const currentLanguage = () => i18n.global.locale.value as Language

async function show(language: Language) {
  const files = Object.entries(FILES).filter(([file]) => file.startsWith(`../locales/${language}/`))
  const messages = await Promise.all(files.map(([, load]) => load()))
  i18n.global.setLocaleMessage(language as 'zh-TW', Object.assign({}, ...messages))
  // Texts not done yet are expected here: a dev console line for each would bury the rest.
  i18n.global.missingWarn = false
  i18n.global.fallbackWarn = false
  i18n.global.locale.value = language as 'zh-TW'
  document.documentElement.lang = language
}

const ANSWER_MS = 3000

/** Called before the app mounts, so nothing is drawn or worked out in the wrong language. A failed read keeps zh-TW, and
 *  so does one with no answer in time: the window must not stay empty, and a late answer changes nothing. */
export async function startLanguage() {
  let timer: ReturnType<typeof setTimeout> | undefined
  try {
    const saved = await Promise.race([
      api(client.GET('/api/admin/language')),
      new Promise<never>((_, reject) => (timer = setTimeout(() => reject(new Error('no answer in time')), ANSWER_MS))),
    ])
    if (saved && saved !== currentLanguage() && languageOptions().some((l) => l.value === saved && !l.disabled)) await show(saved)
  } catch (e) {
    console.error('The saved language could not be loaded', e)
  } finally {
    clearTimeout(timer)
  }
}

/** Saves the language and opens the window again in it: some texts are read only once, when their page is made. Settings
 *  changed meanwhile are saved first, as when leaving a page; if that fails the page stays, so nothing typed is lost, and
 *  the language shows the next time the window opens. `false`: the page stayed. */
export async function saveLanguage(next: Language) {
  await api(client.PUT('/api/admin/language', { body: next }))
  const left = await useDrawer().close()
  if (left) location.reload()
  return left
}
