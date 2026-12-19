import { emoteUrl } from '../../emote'
import { type BadgeTable, badgesOf } from './badges'
import { type ChatEvent, ROLES_SHOWN } from './chat'
import fallbackHtml from './templates/default/template.html?raw'

/** A parsed user template: the nodes to mount, where messages go, and the markup for one message. */
export interface ChatTemplate {
  nodes: Node[]
  list: Element
  item: HTMLTemplateElement
}

// The Overlay CSP already blocks inline script; these are removed so nothing active or navigating is mounted.
const BLOCKED = 'script, iframe, frame, frameset, object, embed, base, meta, portal'
const URL_ATTRS = new Set(['src', 'href', 'xlink:href', 'poster', 'action', 'formaction'])
const SAFE_PROTOCOLS = new Set(['http:', 'https:', 'data:'])

/** The URL to keep, relative ones pointed into `base` and tagged with `rev`; `null` for an unsafe scheme. */
function safeUrl(value: string, base: string, rev: string): string | null {
  // Same-document fragments (SVG <use href="#icon">) stay as they are.
  if (value.trim().startsWith('#')) return value
  try {
    const url = new URL(value, base)
    // javascript: and other schemes are dropped too, not only blocked by the Overlay CSP.
    if (!SAFE_PROTOCOLS.has(url.protocol)) return null
    // A fresh query per load makes OBS fetch edited files instead of reusing cached ones.
    if (url.href.startsWith(base)) url.searchParams.set('v', rev)
    return url.href
  } catch {
    return null
  }
}

// A width, height or density descriptor. Anything else (a `(` above all, which makes the browser skip commas) could
// split our candidates differently from the browser's, so a candidate carrying it is left out.
const DESCRIPTOR = /^(\d+[wh]|(\d*\.)?\d+(e[+-]?\d+)?x)$/i

/** Each `srcset` candidate's URL through `safeUrl`, its descriptor kept; unsafe or unparsable candidates are left out. */
function cleanSrcset(value: string, base: string, rev: string): string {
  const out: string[] = []
  let rest = value
  // Only ASCII whitespace separates, as in the HTML spec: a no-break space belongs to the file name.
  while ((rest = rest.replace(/^[\t\n\f\r ,]+/, ''))) {
    let url = /^[^\t\n\f\r ]+/.exec(rest)![0]
    rest = rest.slice(url.length)
    let descriptor = ''
    // A URL may hold commas (data:); one at its very end separates it from the next candidate.
    if (url.endsWith(',')) url = url.replace(/,+$/, '')
    else {
      const end = rest.indexOf(',')
      descriptor = (end < 0 ? rest : rest.slice(0, end)).replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, '')
      rest = end < 0 ? '' : rest.slice(end + 1)
    }
    if (descriptor && !descriptor.split(/[\t\n\f\r ]+/).every((d) => DESCRIPTOR.test(d))) continue
    const safe = safeUrl(url, base, rev)
    // URL parsing trims control characters, so a trailing comma can surface only now; the browser would split there.
    if (safe && !safe.endsWith(',')) out.push(descriptor ? `${safe} ${descriptor}` : safe)
  }
  return out.join(', ')
}

/** An SVG <animate> or <set> that would change a link to an unsafe URL. */
function animatesUnsafeLink(el: Element, base: string): boolean {
  if (!['href', 'xlink:href'].includes(el.getAttribute('attributeName')?.trim().toLowerCase() ?? '')) return false
  const values = [el.getAttribute('to'), el.getAttribute('from'), el.getAttribute('by'), ...(el.getAttribute('values')?.split(';') ?? [])]
  return values.some((v) => v != null && safeUrl(v, base, '') == null)
}

/** Removes active content and points relative URLs into the template folder (`base`), tagged with `rev`. */
export function clean(root: ParentNode, base: string, rev: string) {
  root.querySelectorAll(BLOCKED).forEach((el) => el.remove())
  root.querySelectorAll('animate, set').forEach((el) => animatesUnsafeLink(el, base) && el.remove())
  for (const el of root.querySelectorAll('*')) {
    for (const attr of [...el.attributes]) {
      const { name, value } = attr
      if (name.startsWith('on') || name === 'srcdoc') {
        el.removeAttribute(name)
      } else if (URL_ATTRS.has(name) || name === 'srcset' || name === 'imagesrcset') {
        const safe = name === 'srcset' || name === 'imagesrcset' ? cleanSrcset(value, base, rev) : safeUrl(value, base, rev)
        // Set through the Attr so namespaced attributes (xlink:href) keep their namespace.
        if (safe) attr.value = safe
        else el.removeAttribute(name)
      }
    }
    // querySelectorAll does not look inside <template> content.
    if (el instanceof HTMLTemplateElement) clean(el.content, base, rev)
  }
}

/** Parses inertly (DOMParser runs nothing); `null` when the binding markers are missing. */
export function parseTemplate(html: string, base: string, rev: string): ChatTemplate | null {
  const doc = new DOMParser().parseFromString(html, 'text/html')
  clean(doc, base, rev)
  const list = doc.querySelector('[data-chat-list]')
  const item = doc.querySelector('template[data-chat-message]')
  if (!list || !(item instanceof HTMLTemplateElement)) return null
  item.remove()
  return { nodes: [...doc.head.childNodes, ...doc.body.childNodes], list, item }
}

/** Fetches `<base>template.html`; a missing or broken template falls back to the shipped default, never blank. */
export async function loadTemplate(base: string, rev: string): Promise<ChatTemplate> {
  try {
    const res = await fetch(new URL('template.html', base), { cache: 'no-store' })
    const parsed = res.ok ? parseTemplate(await res.text(), base, rev) : null
    if (parsed) return parsed
  } catch {
    // Fall through to the default.
  }
  return parseTemplate(fallbackHtml, base, rev)!
}

/** The message's text, each emote as Twitch's image; one that fails to load shows its name. */
function textParts({ text, fragments }: ChatEvent['payload']): (Node | string)[] {
  if (!fragments?.length) return [text]
  return fragments.map((f) => {
    const url = f.type === 'emote' ? emoteUrl(f.emoteId, '3.0') : undefined
    if (!url) return f.text
    const img = document.createElement('img')
    img.className = 'chat-emote'
    img.alt = img.title = f.text
    img.onerror = () => img.replaceWith(f.text)
    img.src = url
    return img
  })
}

function fill(item: HTMLTemplateElement, m: ChatEvent): DocumentFragment {
  const frag = item.content.cloneNode(true) as DocumentFragment
  // Viewer input only ever goes in as text or image attributes, never as markup.
  for (const el of frag.querySelectorAll<HTMLElement>('[data-field]')) {
    if (el.dataset.field === 'userName') el.textContent = m.payload.userName
    else if (el.dataset.field === 'text') el.replaceChildren(...textParts(m.payload))
  }
  if (m.payload.color) {
    for (const el of frag.children) (el as HTMLElement).style.setProperty('--user-color', m.payload.color)
  }
  return frag
}

/** Each badge as Twitch's image; one that fails to load shows its name. */
function badgeNodes(m: ChatEvent, table: BadgeTable): Node[] {
  return badgesOf(m, table).map((b) => {
    const img = document.createElement('img')
    img.className = 'chat-badge-img'
    img.alt = img.title = b.title
    img.onerror = () => {
      const name = document.createElement('span')
      name.className = 'chat-badge'
      name.textContent = b.title
      img.replaceWith(name)
    }
    img.src = b.url
    return img
  })
}

/** The sender's first few custom groups, then how many more, as in the admin's chat. The group's colour only goes on the border, so any colour stays readable. */
function roleNodes(m: ChatEvent): Node[] {
  const roles = m.payload.customRoles ?? []
  const chips = roles.slice(0, ROLES_SHOWN).map((role) => {
    const chip = document.createElement('span')
    chip.className = 'chat-role'
    chip.textContent = role.name
    chip.style.borderColor = role.color
    return chip
  })
  if (roles.length > ROLES_SHOWN) {
    const more = document.createElement('span')
    more.className = 'chat-role'
    more.textContent = `+${roles.length - ROLES_SHOWN}`
    chips.push(more)
  }
  return chips
}

/** Resolves once the stylesheets under `root` have loaded or failed, or after `timeoutMs`. */
export function stylesheetsLoaded(root: ParentNode, timeoutMs = 3000): Promise<void> {
  const pending = [...root.querySelectorAll<HTMLLinkElement>('link[rel~="stylesheet"]')]
    .filter((link) => !link.sheet)
    .map(
      (link) =>
        new Promise<void>((done) => {
          link.addEventListener('load', () => done(), { once: true })
          link.addEventListener('error', () => done(), { once: true })
        }),
    )
  return Promise.race([Promise.all(pending).then(() => {}), new Promise<void>((done) => setTimeout(done, timeoutMs))])
}

/**
 * The look of a message's text in a mounted template, for plain text shown outside it (the connection status).
 * Measured on a throwaway message, since a template may style the text through the message (bubble) and none may
 * be shown yet.
 */
export function textStyle({ list, item }: ChatTemplate) {
  const probe = item.content.cloneNode(true) as DocumentFragment
  const nodes = [...probe.childNodes]
  const text = probe.querySelector('[data-field="text"]') ?? list
  list.append(probe)
  const { color, fontFamily, fontSize, textShadow } = getComputedStyle(text)
  nodes.forEach((n) => n.remove())
  return { color, fontFamily, fontSize, textShadow }
}

/**
 * Mounts `template` into `host`; the returned renderer adds and removes only the messages that changed. A new badge
 * table redraws just the badges, in the elements the built-in templates mark with `data-builtin-badges` (not part of
 * the user template contract).
 */
export function mount(host: Element, { nodes, list, item }: ChatTemplate): (messages: ChatEvent[], badges?: BadgeTable) => void {
  host.replaceChildren(...nodes)
  type Shown = { message: ChatEvent; nodes: ChildNode[]; slots: Element[] }
  let shown: Shown[] = []
  let table: BadgeTable = new Map()
  const drop = (s: Shown) => s.nodes.forEach((n) => n.remove())
  const wear = (s: Shown) => s.slots.forEach((el) => el.replaceChildren(...badgeNodes(s.message, table), ...roleNodes(s.message)))
  return (messages, badges = table) => {
    const keep = new Set(messages.map((m) => m.id))
    for (const s of shown) if (!keep.has(s.message.id)) drop(s)
    shown = shown.filter((s) => keep.has(s.message.id))
    // Messages only append or drop from the front; anything else (a new snapshot) redraws them all.
    if (!shown.every((s, i) => s.message.id === messages[i].id)) {
      shown.forEach(drop)
      shown = []
    }
    if (badges !== table) {
      table = badges
      shown.forEach(wear)
    }
    for (const message of messages.slice(shown.length)) {
      const frag = fill(item, message)
      const added: Shown = { message, nodes: [...frag.childNodes], slots: [...frag.querySelectorAll('[data-builtin-badges]')] }
      wear(added)
      shown.push(added)
      list.append(frag)
    }
  }
}
