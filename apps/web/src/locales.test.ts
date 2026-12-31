import { expect, it } from 'vitest'
import { languageOptions } from './admin/language'

// i18n.ts merges the files with Object.assign, so a top-level key in two files would silently drop one copy.
it('gives each top-level zh-TW key to exactly one file', () => {
  const files = import.meta.glob<Record<string, unknown>>('./locales/zh-TW/*.json', { eager: true, import: 'default' })
  const owners = new Map<string, string[]>()
  for (const [file, messages] of Object.entries(files)) {
    for (const key of Object.keys(messages)) owners.set(key, [...(owners.get(key) ?? []), file])
  }
  expect([...owners].filter(([, paths]) => paths.length > 1)).toEqual([])
  expect(owners.has('errors')).toBe(true)
})

// The feature is 推薦頻道 on screen; only the chat command keeps its name (`!so`).
it('never calls shoutouts SO in the zh-TW text', () => {
  const files = import.meta.glob<string>('./locales/zh-TW/*.json', { eager: true, query: '?raw', import: 'default' })
  const so = Object.entries(files).flatMap(([file, text]) =>
    text.split('\n').filter((line) => /(?<![A-Za-z_!])SO(?![A-Za-z_])/.test(line)).map((line) => `${file} ${line.trim()}`),
  )
  expect(so).toEqual([])
})

// JSON.parse keeps the last of two same-named keys in one object, so the first message would vanish without a sound.
it('has no key twice in the same object of a file', () => {
  const files = import.meta.glob<string>('./locales/*/*.json', { eager: true, query: '?raw', import: 'default' })
  const twice: string[] = []
  for (const [file, text] of Object.entries(files)) {
    const tokens = [...text.matchAll(/"(?:[^"\\]|\\.)*"|[{}:]/g)]
    const levels = [new Set<string>()]
    tokens.forEach((tok, i) => {
      const v = tok[0]
      if (v === '{') levels.push(new Set())
      else if (v === '}') levels.pop()
      else if (v.startsWith('"') && tokens[i + 1]?.[0] === ':') {
        const level = levels.at(-1)!
        if (level.has(v)) twice.push(`${file} ${v}`)
        level.add(v)
      }
    })
  }
  expect(twice).toEqual([])
})

const texts = (o: object, path = ''): [string, string][] =>
  Object.entries(o).flatMap(([k, v]) => (typeof v === 'string' ? [[`${path}${k}`, v] as [string, string]] : texts(v, `${path}${k}.`)))
const params = (text: string) => [...new Set(text.match(/\{[^}]*\}/g))].sort().join()

// A missing text falls back to zh-TW; one zh-TW no longer has, or one that drops a value, would go unnoticed.
it('gives the other languages only zh-TW’s keys, in the same files and with the same values, and all of them once ready', () => {
  const all = import.meta.glob<string>('./locales/*/*.json', { eager: true, query: '?raw', import: 'default' })
  const read = (language: string) =>
    new Map(
      Object.entries(all)
        .filter(([file]) => file.startsWith(`./locales/${language}/`))
        .flatMap(([file, messages]) => texts(JSON.parse(messages) as object, `${file.split('/').at(-1)} `)),
    )
  const source = read('zh-TW')
  for (const { value, disabled } of languageOptions().filter((l) => l.value !== 'zh-TW')) {
    const own = read(value)
    expect([...own].filter(([key, text]) => !source.has(key) || params(text) !== params(source.get(key)!)), value).toEqual([])
    if (!disabled) expect([...source.keys()].filter((key) => !own.has(key)), value).toEqual([])
  }
})
