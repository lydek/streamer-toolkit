import { type BotVar, VAR_NAMES } from './botVars'
import { BRACES, VALUES } from './varValues'

/** Whether `{inner}` is filled in by a message that can use `vars`; `english` where their English names work too.
    `counters`: the ones there are, by the exact name the Host looks up. */
export const knows =
  (vars: readonly BotVar[], english = true, counters?: readonly string[]) =>
  (inner: string) => {
    const colon = inner.indexOf(':')
    const name = colon < 0 ? inner : inner.slice(0, colon)
    const found = vars.find((v) => VAR_NAMES[v] === name || (english && v === name))
    if (!found) return false
    const value = VALUES[found]
    if (!value) return colon < 0
    const given = inner.slice(colon + 1)
    return colon >= 0 && value(given) && (found !== 'count' || !counters || counters.includes(given))
  }

/** Every `{…}` in `text`, with where it sits and whether it is one of the field's variables. */
export const variables = (text: string, known: (inner: string) => boolean) =>
  [...text.matchAll(BRACES)].map((m) => ({ start: m.index, end: m.index + m[0].length, ok: known(m[1]!) }))
