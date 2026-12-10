import { expect, it } from 'vitest'

// A FormRow hint sits outside its field, so a screen reader reads it only when the field points at it with
// `aria-describedby` (an OpenVue ToggleSwitch or Select takes it through `pt`, on its focusable part).
const sources = import.meta.glob<string>('./**/*.vue', { eager: true, query: '?raw', import: 'default' })
// The 聊天過濾 hints hold the rule's own number fields; a status hint announces itself.
const EXEMPT = ['ChatFilterPage.vue']

it('every FormRow hint is named by its field with aria-describedby', () => {
  const missing: string[] = []
  let checked = 0
  for (const [path, source] of Object.entries(sources)) {
    if (EXEMPT.some((f) => path.endsWith(`/${f}`))) continue
    for (const [row] of source.matchAll(/<FormRow\b[\s\S]*?<\/FormRow>/g)) {
      const at = row.indexOf('#hint')
      if (at < 0) continue
      const hint = row.slice(at)
      if (/role="status"/.test(hint)) continue
      checked++
      const id = hint.match(/\s:?id="([^"]+)"/)?.[1]
      const refs = row.match(/aria-describedby[^\n]*/g) ?? []
      // A ToggleSwitch or Select keeps plain attrs on its root div: it must name the hint through `pt`.
      const onRoot = /<(ToggleSwitch|Select)\b(?:"[^"]*"|[^>"])*\s:?aria-describedby=/.test(row)
      if (!id || !refs.some((l) => l.includes(id)) || onRoot) missing.push(`${path}: ${row.slice(0, 70)}`)
    }
  }
  // The scan found the rows, so an empty list means something.
  expect(checked).toBeGreaterThan(15)
  expect(missing).toEqual([])
})
