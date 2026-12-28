import limits from '../api/limits.json'

/** A pasted text's addresses. A comma ends one only outside a path: `a.org/x,b.org` is one address of a.org. */
const addresses = (text: string) =>
  text
    .split(/[\s，、]+/)
    .flatMap((part) => part.split(/,(?=https?:\/\/)/i))
    .flatMap((part) => {
      const [, names, path] = /^((?:https?:\/\/)?[^/?#]*)(.*)$/i.exec(part)!
      const all = names!.split(',')
      return [...all.slice(0, -1), all.at(-1)! + path]
    })

/** As the Host compares it (chat_filter's `plain`): characters that do not show gone, full-width ASCII as ASCII. */
const plain = (text: string) =>
  text
    .replace(/[\u00ad\u034f\u180e\u200b-\u200f\u202a-\u202e\u2060-\u2064\u2066-\u2069\ufe00-\ufe0f\ufeff\u{e0000}-\u{e007f}]/gu, '')
    .replace(/[\uff01-\uff5e]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0xfee0))
    .replaceAll('\u3000', ' ')

// What the Host takes (chat_filter's `check`). It refuses a whole write for one bad item, so those are sorted out here.
const isAddress = (text: string) =>
  /^[a-z0-9-]+(\.[a-z0-9-]+)+\.?$/i.test(
    plain(text)
      .trim()
      .replace(/^https?:\/\//i, '')
      .split(/[/?#]/)[0]!
      .replace(/^www\./i, ''),
  )
const isTerm = (text: string) => plain(text).replaceAll('*', '').trim() !== '' && [...text].length <= limits.chatFilter.termMaxChars

/** A pasted list of 聊天過濾, taken apart: a blocked word may hold spaces and commas, an address cannot. */
export function pastedItems(list: 'terms' | 'urls', text: string) {
  const parts = (list === 'urls' ? addresses(text) : text.split(/[\r\n\t]+/)).map((p) => p.trim()).filter(Boolean)
  const fits = list === 'urls' ? isAddress : isTerm
  return { items: parts.filter(fits), bad: parts.filter((p) => !fits(p)) }
}
