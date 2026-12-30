// What a template looks like, as the old file's editor drew it: HTML and rules built here, drawn by frame.js inside
// TemplateCanvas.vue's sandboxed frame, never in the admin document, so the streamer's extra CSS cannot reach the app.
// Every value that can be typed goes through `esc`.
import { lookHtml, lookVars } from './packs'
import { type Adv, FIELD, IMG, KINDS, type Layer, WORDS, type WordKind, fontCss, tooBig } from './model'
import { RADIUS, avatarHtml, cardNumbers, counted, designHtml, frameHtml, stampFit, stampsLook } from './cards'
import { MOMENTS, WHOLE, effectOf, webFrames } from './effects'
import { t } from './i18n'
import { type Draft, type Sel, cardContent, chatEvents, words } from './store'

export const esc = (text: string) => text.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!)
// The variables are stored as the app's card style stores them (cardStyle.ts), so they are not translated.
const fill = (text: string, { slots, stamped, total }: ReturnType<typeof cardNumbers>, sample: string) =>
  esc(text).replaceAll('#觀眾#', '小魚').replaceAll('#章數#', counted(stamped, sample)).replaceAll('#次數#', counted(total, sample)).replaceAll('#格數#', String(slots))
const EFFECT: Record<string, string> = { none: 'none', stroke: '0 0 0.12em #000, 0 0 0.12em #000, 0 0 0.12em #000', shadow: '0 0.08em 0.25em #000c' }

export const selQuery = (s: Sel) => (s.t === 'l' ? `[data-layer="${s.id}"]` : `[data-part="${s.id}"]`)
export const keyOf = (s: Sel) => `${s.t}:${s.id}`
const LAYER_NAME_CHARS = 12
export const layerName = (l: Layer) => (l.type === 'image' ? l.file! : l.text!.slice(0, LAYER_NAME_CHARS) || t('templateEditor.layers.textName'))
export const partOf = (st: Draft, id: string) => KINDS[st.kind].parts.find((p) => p.id === id)!
export const layerOf = (st: Draft, id: string) => st.layers.find((l) => l.id === id)!
export const nameOf = (st: Draft, s: Sel | null) => (!s ? t('templateEditor.layers.whole') : s.t === 'l' ? layerName(layerOf(st, s.id)) : partOf(st, s.id).label)

/** The wording split at its variables: each field value goes in as text, a field the kind lacks stays as typed. */
export function wordsHtml(o: WordKind, kind: string, name: (value: string) => string): string {
  const { text, fields, sample } = WORDS[o][kind]!
  return (words[o][kind] || text)
    .split(/(\{[^{}]+\})/)
    .map((seg) => {
      const m = /^\{(.+)\}$/.exec(seg)
      const f = m && (FIELD[m[1]!] ?? m[1]!)
      if (!f || !fields.includes(f)) return esc(seg)
      const value = esc(String(sample[f]))
      return f === 'user' ? name(value) : value
    })
    .join('')
}

// Sample viewers; roles are what the message carries in data-roles (Twitch roles, then custom roles as role-<id>).
interface Msg {
  n: string
  c: string | null
  av: string
  roles: string[]
  t: string
  first?: boolean
  bits?: number
  highlighted?: boolean
}
const msg = (n: string, c: string | null, av: string, roles: string[], t: string, extra: Partial<Msg> = {}): Msg => ({ n, c, av, roles, t, ...extra })
const CHAT = [
  msg('小魚', '#7dd3fc', '#3a3f6b', ['moderator', 'subscriber', 'role-r1'], '可以點晴天嗎'),
  msg('阿凱', null, '#3f5a4a', [], '晚安～今天唱什麼'),
  msg('莓莓', '#f9a8d4', '#5a3f4f', ['vip', 'subscriber', 'role-r2'], '歡迎揪團的大家！'),
  msg('橘子', '#fdba74', '#4b4a2f', [], '主播喝水'),
  msg('小雨', '#a5b4fc', '#2f4b5a', ['subscriber'], '+1'),
]
const MIX: (Msg | { ev: string })[] = [
  msg('streamer_demo', '#c4b5fd', '#5a3f6b', ['broadcaster', 'subscriber'], '好喔等等唱'),
  CHAT[0]!,
  { ev: 'follow' },
  CHAT[2]!,
  { ev: 'redeem' },
  msg('路人甲', null, '#33384f', [], '第一次來，這裡好熱鬧', { first: true }),
  msg('橘子', '#fdba74', '#4b4a2f', [], 'Cheer100 加油', { bits: 100 }),
  { ev: 'sub' },
  msg('小雨', '#a5b4fc', '#2f4b5a', ['subscriber'], '醒目訊息：生日快樂！', { highlighted: true }),
  { ev: 'raid' },
]
export const CUSTOM_ROLES: Record<string, [string, string]> = { 'role-r1': ['繪師', '#f472b6'], 'role-r2': ['老觀眾', '#facc15'] }
// Priority order, highest first.
export const ROLES: [string, string][] = ['broadcaster', 'moderator', 'vip', 'role-r1', 'role-r2', 'subscriber'].map((r) => [r, CUSTOM_ROLES[r]?.[0] ?? t(`templateEditor.roles.${r}`)])
const ROLE_ORDER = ['subscriber', 'role-r2', 'role-r1', 'vip', 'moderator', 'broadcaster'] // later wins when a viewer has several
const BADGE: Record<string, string> = { broadcaster: t('templateEditor.card.broadcasterBadge'), moderator: 'M', vip: 'V', subscriber: 'S' }
const EV_ICON: Record<string, string> = { follow: 'pi-heart-fill', sub: 'pi-star-fill', raid: 'pi-users', redeem: 'pi-gift' }
const A_ICON: Record<string, string> = { follow: 'pi-heart-fill', subscribe: 'pi-star-fill', resubscribe: 'pi-star-fill', gift: 'pi-gift', cheer: 'pi-bolt', raid: 'pi-users', hypetrain: 'pi-bolt' }
const A_MSG: Record<string, string> = { resubscribe: '最喜歡這裡了', cheer: '主播今天也好好聽！' }
const EMOTE = '<span class="te-emote"></span>'

function body(st: Draft): string {
  const k = KINDS[st.kind]
  const v = st.vals as Record<string, string> & Record<string, number>
  const on = (key: string) => !!st.vals[key]
  const cq = (px: number) => `${((px / k.w) * 100).toFixed(3)}cqw`
  const rgba = (hex: string, a: number) => hex + Math.round((a / 100) * 255).toString(16).padStart(2, '0')
  // An inline box cannot move: an alert's name, which can have effects, is a box of its own.
  const name = (value: string) =>
    `<span data-part="title-name" style="color:${on('tnSame') ? 'inherit' : v.tnColor};font-weight:${on('tnBold') ? 800 : 400}${st.kind === 'alerts' ? ';display:inline-block;max-width:100%' : ''}">${value}</span>`

  if (st.kind === 'chat') {
    let list: (Msg | { ev: string })[] = Array.from({ length: st.sample === '8' ? 8 : 3 }, (_, i) => CHAT[i % CHAT.length]!)
    if (st.sample === 'long') list = [CHAT[0]!, msg('超級無敵長的名字一號觀眾_tw', '#86efac', '#2f4b5a', ['subscriber'], `這則訊息比較長，看看換行和表情 ${EMOTE} 會不會擠在一起 ${EMOTE}`), CHAT[2]!]
    if (st.sample === 'mix') list = MIX
    const focus = st.roleOpen && !st.sel && st.role
    const event = (kind: string) =>
      `<div class="te-ev${chatEvents[kind] ? '' : ' te-off'}" data-part="event" data-kind="${kind}" style="background:${rgba(v.evBg!, v.evAlpha!)};border-radius:${cq(v.radius!)};color:${v.evColor};font-size:${cq(v.evSize!)};text-shadow:${EFFECT[v.stroke!]}">` +
      (on('evIconOn') ? `<i class="pi ${EV_ICON[kind]}" data-part="event-icon" style="color:${v.evIconColor}"></i>` : '') +
      `<span data-part="event-title">${wordsHtml('chat', kind, name)}</span></div>`
    const line = (m: Msg) => {
      // The runtime inserts the icon of the highest role that has one.
      const icon = ROLE_ORDER.reduce((found, r) => (m.roles.includes(r) && st.variants[`role:${r}`]?.icon) || found, '')
      const top = ['broadcaster', 'moderator', 'vip', 'subscriber'].find((r) => m.roles.includes(r))
      const tag = m.roles.map((r) => CUSTOM_ROLES[r]).find(Boolean)
      return (
        `<div class="te-msg${focus && m.roles.includes(focus) ? ' hit' : ''}" data-part="msg" data-roles="${m.roles.join(' ')}"${m.first ? ' data-first' : ''}${m.bits ? ` data-bits="${m.bits}"` : ''}${m.highlighted ? ' data-highlighted' : ''} style="background:${rgba(v.msgBg!, v.msgAlpha!)};border-radius:${cq(v.radius!)};font-size:${cq(v.textSize!)};text-shadow:${EFFECT[v.stroke!]};flex-direction:${v.avatarSide === 'right' ? 'row-reverse' : 'row'}">` +
        (on('avatarOn') ? avatarHtml(st, 'te-av', m.av, '', esc(m.n[0]!)) : '') +
        `<span>${icon ? `<span class="te-ricon" style="background:${IMG[icon] ?? '#64748b'} center / cover"></span>` : ''}${on('badgeOn') && top ? `<span class="te-bdg" data-part="badge">${BADGE[top]}</span>` : ''}` +
        `<b data-part="name" style="color:${on('nameTwitch') && m.c ? m.c : v.nameColor};font-size:${cq(v.nameSize!)};font-weight:${on('nameBold') ? 800 : 500}">${esc(m.n)}</b>` +
        (on('roleOn') && tag ? `<span class="te-rtag" data-part="role-tag" style="--rc:${tag[1]}">${esc(tag[0])}</span>` : '') +
        `<span data-part="text" style="color:${v.textColor}">${m.t}</span></span></div>`
      )
    }
    return `<div class="te-fill${focus ? ' role-focus' : ''}" style="display:flex;flex-direction:${v.flow === 'top' ? 'column-reverse' : 'column'};justify-content:flex-end;gap:${cq(v.gap!)};padding:${cq(12)};background:${v.bgImg ? `${IMG[v.bgImg]},` : ''}${rgba(v.bgColor!, v.bgAlpha!)};font-family:${fontCss(v.font)}">${list.map((m) => ('ev' in m ? event(m.ev) : line(m))).join('')}</div>`
  }

  if (st.kind === 'alerts') {
    const message = A_MSG[st.sample]
    const p = st.pos.card!
    const icon = !on('iconOn')
      ? ''
      : v.iconImg
        ? `<span data-part="icon" style="display:inline-block;width:${cq(v.iconSize!)};height:${cq(v.iconSize!)};border-radius:20%;background:${IMG[v.iconImg]}"></span>`
        : `<i class="pi ${A_ICON[st.sample]}" data-part="icon" style="color:${v.iconColor};font-size:${cq(v.iconSize!)}"></i>`
    return (
      `<div class="mv te-alert${v.layout === 'row' ? ' horiz' : ''}" data-part="card" data-kind="${st.sample}" style="${pctBox(st, p)};background:${rgba(v.cardBg!, v.cardAlpha!)};border-radius:${cq(v.radius!)};font-family:${fontCss(v.font)};text-shadow:${EFFECT[v.stroke!]}">` +
      icon +
      `<div><div data-part="title" style="color:${v.titleColor};font-size:${cq(v.titleSize!)};font-weight:800">${wordsHtml('alerts', st.sample, name)}</div>` +
      (on('msgOn') && message ? `<div data-part="message" style="color:${v.msgColor};font-size:${cq(v.msgSize!)}">${message}</div>` : '') +
      '</div></div>'
    )
  }

  const rep = st.sample === 'rep'
  const numbers = cardNumbers(st)
  const { slots, stamped, full } = numbers
  const title = fill(cardContent.title, numbers, st.sample)
  const desc = fill(cardContent.sub, numbers, st.sample)
  const background = `${v.bgImg ? `${IMG[v.bgImg]},` : ''}${rgba(v.cardBg!, v.cardAlpha!)}`
  if (on('design')) return designHtml(st, { title, desc, background, stampImage: v.stampImg ? IMG[v.stampImg]! : '', font: fontCss(v.font) })
  const cols = Math.min(cardContent.cols, slots)
  // What stands above the stamps: the avatar, or two lines of title (.te-who keeps it to that) and the description.
  const top = Math.max(on('avatarOn') ? v.avatarSize! : 0, 2 * 1.5 * v.titleSize! + (on('descOn') ? 23 : 0))
  const { size, gap } = stampFit(slots, cols, { w: 680, h: Math.min(264, 330 - top), gap: 8, max: 124 })
  const shape = `border-radius:${RADIUS[v.stampShape!]}`
  const frame = frameHtml(v.stampFrame, v.stampFrameSize, v.stampShape)
  const empty = `${frame ? '' : `border:min(0.3cqw,calc(var(--size)*.1)) dashed ${v.titleColor}55;`}${shape}`
  const done = `background:${v.stampImg ? `${IMG[v.stampImg]},` : ''}${v.stampColor};color:#1a1030;${shape}`
  const mark = v.stampImg ? '' : '★'
  const look = stampsLook(st)
  const stamps = Array.from({ length: slots }, (_, i) => {
    if (look) {
      const number = lookHtml(look, 'empty', `<span>${i + 1}</span>`)
      const latest = i === stamped - 1 && !rep
      return `<i>${i >= stamped ? number : `${latest ? `<span class="te-cell" data-empty>${number}</span>` : ''}<span class="te-cell"${latest ? ' data-latest' : ''}>${lookHtml(look, 'stamp')}</span>`}</i>`
    }
    if (i >= stamped) return `<i style="${empty}">${i + 1}${frame}</i>`
    if (i < stamped - 1 || rep) return `<i style="${done}">${mark}${frame}</i>`
    // The slot as it was, which frame.js shows until the stamp lands.
    return `<i><span class="te-cell" data-empty style="${empty}">${i + 1}</span><span class="te-cell" data-latest style="${done};box-shadow:0 0 0 0.5cqw #ffffffcc">${mark}</span>${frame}</i>`
  }).join('')
  return (
    `<div class="te-fill" style="display:flex;flex-direction:column;gap:${cq(14)};padding:${cq(28)};border-radius:${cq(v.radius!)};background:${background};font-family:${fontCss(v.font)}">` +
    `<div style="display:flex;align-items:center;gap:${cq(12)}">${on('avatarOn') ? avatarHtml(st, 'avatar', '#3a3f6b', `width:${cq(v.avatarSize!)};height:${cq(v.avatarSize!)};font-size:${cq(v.avatarSize! * 0.46)}`, '魚') : ''}` +
    `<div class="te-who"><b data-part="title" style="color:${v.titleColor};font-size:${cq(v.titleSize!)}">${title}</b>${on('descOn') ? `<small data-part="desc" style="color:${v.descColor};font-size:${cq(15)}">${desc}</small>` : ''}</div>` +
    `<span data-part="plus"${full ? ' data-full' : rep ? '' : ' data-after'} style="color:${rep ? '#94a3b8' : v.plusColor};font-size:${cq(rep ? 16 : 28)};font-weight:800;flex:none">${rep ? esc(t('templateEditor.card.checkedIn')) : full ? esc(t('templateEditor.card.full')) : '+1'}</span></div>` +
    `<div class="te-stamps" data-part="stamps" style="${look ? `${lookVars(look, st.vals)};--stamp:${v.stampColor};` : ''}--size:${cq(size)};grid-template-columns:repeat(${cols},var(--size));gap:${cq(gap)}">${stamps}</div></div>`
  )
}

const pctBox = (st: Draft, p: { x: number; y: number; w: number; h?: number }) => {
  const k = KINDS[st.kind]
  return `left:${(p.x / k.w) * 100}%;top:${(p.y / k.h) * 100}%;width:${(p.w / k.w) * 100}%` + (p.h == null ? '' : `;height:${(p.h / k.h) * 100}%`)
}

// Custom layers sit above the template; later in the list is further front.
function layerHtml(st: Draft, l: Layer, i: number) {
  const cq = (px: number) => `${((px / KINDS[st.kind].w) * 100).toFixed(3)}cqw`
  const base = `class="lyr" data-layer="${l.id}" style="${pctBox(st, l.type === 'text' ? { ...l, h: undefined } : l)};z-index:${10 + i}`
  if (l.type === 'image') return `<div ${base};opacity:${l.opacity! / 100};border-radius:${cq(l.radius!)};background:${IMG[l.file!] ?? '#64748b'} center / cover"></div>`
  return `<div ${base};font-family:${fontCss(l.font)};font-size:${cq(l.size!)};color:${l.color};text-shadow:${EFFECT[l.stroke!]};font-weight:700;line-height:1.3">${esc(l.text!)}</div>`
}

/** The declarations the Host would write into layout.css for the advanced fields. */
function advDecl(st: Draft, a: Adv) {
  const cq = (px: unknown) => `${((Number(px ?? 0) / KINDS[st.kind].w) * 100).toFixed(3)}cqw`
  const d: string[] = []
  if (a.padY != null || a.padX != null) d.push(`padding: ${cq(a.padY)} ${cq(a.padX)}`)
  if (Number(a.bw ?? 0) > 0) d.push(`border: ${cq(a.bw)} ${a.bs || 'solid'} ${a.bc || '#ffffff'}`)
  if (a.sx || a.sy || a.sb) d.push(`box-shadow: ${cq(a.sx)} ${cq(a.sy)} ${cq(a.sb)} ${a.sc || '#000000'}`)
  if (a.ls != null) d.push(`letter-spacing: ${cq(a.ls)}`)
  if (a.lh != null) d.push(`line-height: ${a.lh}`)
  if (a.ta) d.push(`text-align: ${a.ta}`)
  if (a.rot) d.push(`rotate: ${a.rot}deg`)
  if (a.op != null) d.push(`opacity: ${Number(a.op) / 100}`)
  return d.join('; ')
}

// Stand-in for the rules the Host writes into layout.css from the role looks: one rule per role with only its fields,
// lowest priority first; background and opacity go through custom properties.
function roleCss(st: Draft) {
  const q = (r: string, part: string) => `:is([data-roles~="${r}"][data-part="${part}"], [data-roles~="${r}"] [data-part="${part}"])`
  const bg: string[] = []
  const rules = ROLE_ORDER.map((r) => {
    const x = st.variants[`role:${r}`]?.vars
    if (!x) return ''
    const d = [x.msgBg && `--role-msg-bg: ${x.msgBg}`, x.msgAlpha != null && `--role-msg-alpha: ${x.msgAlpha}`].filter(Boolean)
    if (d.length) bg.push(r)
    return (
      (x.nameColor ? `${q(r, 'name')} { color: ${x.nameColor}; }\n` : '') +
      (x.textColor ? `${q(r, 'text')} { color: ${x.textColor}; }\n` : '') +
      (d.length ? `${q(r, 'msg')} { ${d.join('; ')}; }\n` : '')
    )
  }).join('')
  return rules + (bg.length ? `:is(${bg.map((r) => q(r, 'msg')).join(', ')}) { background: color-mix(in srgb, var(--role-msg-bg, ${st.vals.msgBg}) calc(var(--role-msg-alpha, ${st.vals.msgAlpha}) * 1%), transparent); }` : '')
}


/** Every effect in use, in the order frame.js plays them, as Element.animate() takes them. */
const effectList = (st: Draft) =>
  MOMENTS.flatMap((moment) =>
    Object.entries(st.effects).flatMap(([key, on]) => {
      const fx = on[moment]
      const e = fx && effectOf(fx.use)
      if (!e) return []
      const query = key === WHOLE ? '.te-all' : selQuery({ t: key[0] as Sel['t'], id: key.slice(2) })
      return {
        key,
        moment,
        query: moment === 'stamp' ? `${query} [data-latest]` : query,
        // A new message moves in alone.
        last: st.kind === 'chat',
        frames: webFrames(e),
        timing: { duration: fx.ms, delay: fx.delay, easing: e.ease, direction: moment === 'leave' ? 'reverse' : 'normal' },
      }
    }),
  )

/** What frame.js draws, as plain data for postMessage. */
export function scene(st: Draft) {
  const k = KINDS[st.kind]
  const cq = (px: number) => `${((px / k.w) * 100).toFixed(3)}cqw`
  return {
    width: k.w,
    height: k.h,
    // One element around the template and its layers, so an effect on the whole moves them together.
    html: `<div class="te-all">${body(st)}${st.layers.map((l, i) => (l.visible ? layerHtml(st, l, i) : '')).join('')}</div>`,
    css: [st.kind === 'chat' ? roleCss(st) : '', st.css && !tooBig(st.css) ? st.css : ''].filter(Boolean),
    parts: k.parts.map((p) => {
      const o = p.nudge ? (st.off[p.id] ?? { x: 0, y: 0 }) : undefined
      return {
        id: p.id,
        nudge: !!p.nudge,
        off: st.off[p.id] && { x: st.off[p.id]!.x, y: st.off[p.id]!.y },
        translate: o && `${cq(o.x)} ${cq(o.y)}`,
        hidden: !p.show && !!st.hide[p.id],
      }
    }),
    effects: effectList(st),
    advanced: Object.entries(st.style).map(([key, a]) => ({ query: selQuery({ t: key[0] as Sel['t'], id: key.slice(2) }), decl: advDecl(st, a) })),
  }
}

/** One element frame.js reported, in the frame's pixels. */
export interface Node {
  sel: Sel
  kind?: string
  handle: boolean
  box: boolean
  hidden: boolean
  off?: { x: number; y: number }
  rect: { x: number; y: number; w: number; h: number }
  hits: { x: number; y: number; w: number; h: number }[]
}
export interface Measured {
  width: number
  height: number
  nodes: Node[]
}
export const nodeOf = (m: Measured, s: Sel) => m.nodes.find((n) => !n.handle && n.sel.t === s.t && n.sel.id === s.id)
