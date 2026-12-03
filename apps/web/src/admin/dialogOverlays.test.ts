import { expect, it } from 'vitest'

// A modal <dialog> (every drawer, and the edit dialogs, which are AppDialog) is in the top layer, so a PrimeVue overlay appended to
// `body` opens behind it. Inside one, overlays need `append-to="self"` (see drawer.ts).
const sources = import.meta.glob<string>('./**/*.vue', { eager: true, query: '?raw', import: 'default' })
const files = Object.keys(sources).map((path) => path.slice(2))
const source = (f: string) => sources[`./${f}`]
// An opening tag; `=>` in a bound arrow function does not end it.
const TAG = /<([A-Z][A-Za-z]*)\b(?:=>|[^>])*>/g
const OVERLAYS = ['Select', 'MultiSelect', 'AutoComplete', 'DatePicker', 'CascadeSelect', 'TreeSelect', 'Popover', 'ContextMenu']
// Menus open an overlay only as a popup.
const POPUP_MENUS = ['Menu', 'TieredMenu']

/** `rel` (`./X.vue`, `../x/Y.vue`) from `file`, as a key of `files` (relative to this folder). */
function resolve(file: string, rel: string) {
  const parts = file.split('/').slice(0, -1)
  for (const seg of rel.split('/')) {
    if (seg === '..') parts.pop()
    else if (seg !== '.') parts.push(seg)
  }
  return parts.join('/')
}

/** The components a file imports from this folder or its subfolders, by local name. */
const imports = (file: string) =>
  new Map([...source(file).matchAll(/import (\w+) from '(\.\.?\/[^']+\.vue)'/g)].map(([, name, rel]) => [name, resolve(file, rel)]))

/** Components a file imports, followed through their own imports. */
function reachable(file: string, seen = new Set<string>()) {
  if (seen.has(file) || !files.includes(file)) return seen
  seen.add(file)
  for (const dep of imports(file).values()) reachable(dep, seen)
  return seen
}

it('opens every dropdown inside a modal dialog above the dialog', () => {
  // The edit dialogs are <AppDialog>; a drawer is a <dialog> of its own.
  const dialogs = (f: string) => [...source(f).matchAll(/<(dialog|AppDialog)\b[\s\S]*?<\/\1>/g)].map((m) => m[0])
  // Wholly inside a dialog: a drawer and what it uses, and what a <dialog> elsewhere uses, followed through.
  const inside = new Set(files.filter((f) => f.endsWith('Drawer.vue')).flatMap((f) => [...reachable(f)]))
  for (const f of files) {
    const local = imports(f)
    for (const [, name] of dialogs(f).join('').matchAll(TAG)) if (local.has(name)) reachable(local.get(name)!, inside)
  }
  const missing: string[] = []
  for (const f of files) {
    for (const part of inside.has(f) ? [source(f)] : dialogs(f)) {
      for (const [tag, name] of part.matchAll(TAG)) {
        const overlay = OVERLAYS.includes(name) || (POPUP_MENUS.includes(name) && /\spopup\b/.test(tag))
        if (overlay && !tag.includes('append-to="self"')) missing.push(`${f}: ${tag.slice(0, 60)}`)
      }
    }
  }
  // The scan reached a drawer's components and a dialog's own, so an empty list means something.
  expect([...inside]).toEqual(expect.arrayContaining(['MixerRow.vue', 'CheckinImport.vue']))
  expect(files.filter((f) => /<AppDialog\b/.test(source(f)))).toContain('BotCommandsPage.vue')
  expect(missing).toEqual([])
})
