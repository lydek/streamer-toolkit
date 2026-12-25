// The buttons at the foot of every dialog, in the order they are drawn and tabbed: delete at the left end, then cancel and
// other secondary actions, then the main action.
import { describe, expect, it } from 'vitest'

const sources = import.meta.glob<string>('./*.vue', { query: '?raw', import: 'default', eager: true })
const ROW = /^( *)<div [^>]*class="[^"]*sheet-actions[^"]*">(.*?)^\1<\/div>/gms
const BUTTON = /<Button\b(?:"[^"]*"|[^">])*>/g

const rows = Object.entries(sources).flatMap(([file, text]) =>
  [...text.replaceAll('\r\n', '\n').matchAll(ROW)].map((m, i) => [`${file} ${i + 1}`, m[2]!.match(BUTTON)!] as const),
)
const danger = (b: string) => b.includes('severity="danger"')
const plain = (b: string) => / text\b/.test(b)

describe('dialog buttons', () => {
  it('are found', () => {
    expect(rows.length).toBeGreaterThanOrEqual(38)
  })

  it.each(rows.filter(([, b]) => b.length > 1))('%s', (_, buttons) => {
    // Deleting what the dialog edits is a plain red button; a confirmation's red button is its main action.
    expect(buttons.slice(1).filter((b) => danger(b) && plain(b))).toEqual([])
    const rest = buttons.filter((b) => !(danger(b) && plain(b)))
    expect(plain(rest.at(-1)!)).toBe(false)
  })
})
