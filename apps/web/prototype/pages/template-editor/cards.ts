// The built-in check-in cards: each design's own markup and rules, drawn in TemplateCanvas.vue's sandboxed frame.
// A template names its design in the `design` value; one without (the streamer's own, a blank one) is drawn by render.ts.
import { t } from './i18n'
import { IMG, SEE_THROUGH, slotted } from './model'
import { lookHtml, lookOfPack, lookVars } from './packs'
import { type Draft, cardContent } from './store'

/** The numbers of the sample card: a new check-in is the stamp picked in the preview, or about two thirds of the way; a
 *  full one has every slot. */
export function cardNumbers({ sample, stampAt }: Pick<Draft, 'sample' | 'stampAt'>) {
  const { slots } = cardContent
  const picked = sample === 'new' ? stampAt : undefined
  const stamped = sample === 'full' ? slots : Math.min(slots, picked ?? Math.ceil(slots * 0.7))
  return { slots, stamped, total: slots * 4 + stamped, full: stamped === slots && sample !== 'rep' }
}

/** A number a new stamp adds one to, with the one before it: frame.js shows that until the stamp is down. */
export const counted = (now: number, sample: string) =>
  sample === 'rep' ? String(now) : `<span class="te-count"><span data-before>${now - 1}</span><span data-after>${now}</span></span>`

export const RADIUS: Record<string, string> = { circle: '50%', rounded: '22%', square: '0' }
/** How far a picture's ring reaches in over the edge it goes around, in percent: no gap shows, and it shows at any size. */
const RING_IN = 3
/** The frame image over an avatar or a slot, centered on it and `size` percent as wide; '' with none picked. One with a
 *  see-through middle lies over it as it is. Any other would hide what it frames, so only a ring of it is drawn, in and
 *  outside in the shape of what it goes around. */
export function frameHtml(file: unknown, size: unknown, shape: unknown) {
  const image = IMG[String(file)]
  if (!image) return ''
  const out = (Number(size) - 100) / 2
  const at = `inset:${-out}%;background-image:${image}`
  if (SEE_THROUGH.has(String(file))) return `<span class="av-frame" style="${at}"></span>`
  const round = shape === 'rounded' ? `${(((parseFloat(RADIUS.rounded!) + out) / (100 + 2 * out)) * 100).toFixed(2)}%` : RADIUS[String(shape)]
  return `<span class="av-frame ring" style="${at};padding:${out + RING_IN}%;border-radius:${round}"></span>`
}
/** An avatar drawn by its look, or in its shape. A look or a frame takes the place of the design's own ring. */
export function avatarHtml({ vals: v }: Pick<Draft, 'vals'>, cls: string, color: string, css: string, initial: string) {
  const look = lookOfPack(v.avatarLook)
  if (look) return `<span class="${cls} framed" data-part="avatar" style="${css};border-radius:0;${lookVars(look, v)}">${lookHtml(look, 'avatar', `<span style="background:${color}">${initial}</span>`)}</span>`
  const frame = frameHtml(v.avatarFrame, v.avatarFrameSize, v.avatarShape)
  return `<span class="${cls}${frame ? ' framed' : ''}" data-part="avatar" style="background:${color};${css};border-radius:${RADIUS[String(v.avatarShape)]}">${initial}${frame}</span>`
}

/** The look the stamps are drawn with, if any. */
export const stampsLook = ({ vals }: Pick<Draft, 'vals'>) => (slotted(vals) ? lookOfPack(vals.stampsLook) : undefined)

/** Dark or white, whichever reads better on a `#rrggbb` color. */
export function inkOn(hex: string) {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
  })
  return 0.2126 * r! + 0.7152 * g! + 0.0722 * b! > 0.179 ? '#17202b' : '#ffffff'
}

const svg = (inner: string) => `<svg viewBox="0 0 100 100" fill="currentColor" aria-hidden="true">${inner}</svg>`
const STAR = svg('<path stroke="currentColor" stroke-width="8" stroke-linejoin="round" d="M50 12 61 38 89 40 67 58 75 86 50 70 25 86 33 58 11 40 39 38Z"/>')
// The two rings are .tc-ring's borders: they follow the stamp's shape.
const INK = '<span class="tc-ring"></span>' + svg('<path d="M50 22 57.5 41 78 42 62 55 67.5 75 50 64 32.5 75 38 55 22 42 42.5 41Z"/>')
const PAW = svg('<ellipse cx="18" cy="46" rx="10" ry="13"/><ellipse cx="38" cy="25" rx="11" ry="14"/><ellipse cx="62" cy="25" rx="11" ry="14"/><ellipse cx="82" cy="46" rx="10" ry="13"/><path d="M50 45c14 0 27 17 27 29 0 9-7 12-13 11-6-1-8-2-14-2s-8 1-14 2c-6 1-13-2-13-11 0-12 13-29 27-29Z"/>')

/** The stamps' size and gap that fit the room, in px: with many rows the gap shrinks too, or it would leave nothing. */
export function stampFit(slots: number, cols: number, room: { w: number; h: number; gap: number; max: number }) {
  const rows = Math.ceil(slots / cols)
  const cell = Math.min(room.w / cols, room.h / rows)
  const gap = Math.min(room.gap, cell / 4)
  return { gap, size: Math.min(room.max, (room.w - (cols - 1) * gap) / cols, (room.h - (rows - 1) * gap) / rows) }
}

interface Design {
  glyph: string
  /** The room for the stamps on the 800 × 400 card, their gap and largest size, in px: beside or under an avatar of
   *  that size (0 without one), and under a title and description `name` high with two lines of title. */
  room: (avatar: number, name: number) => { w: number; h: number; gap: number; max: number }
  /** How far a stamp may lean, in degrees. */
  lean: number
}
export const DESIGNS: Record<string, Design> = {
  clean: { glyph: STAR, room: (avatar, name) => ({ w: avatar ? 508 : 728, h: Math.min(226, 333 - name), gap: 12, max: 90 }), lean: 12 },
  cafe: { glyph: INK, room: (avatar, name) => ({ w: 704, h: Math.min(214, 314 - avatar, 321 - name), gap: 16, max: 100 }), lean: 16 },
  sticker: { glyph: PAW, room: (avatar, name) => ({ w: avatar ? 534 - Math.max(0, avatar - 180) : 680, h: Math.min(206, 308 - name), gap: 12, max: 92 }), lean: 14 },
  bar: { glyph: '', room: () => ({ w: 0, h: 0, gap: 0, max: 0 }), lean: 0 },
}

/** Values already escaped or built in: `title` and `desc` are the only typed ones. */
export interface CardParts {
  title: string
  desc: string
  /** The card's background, `bgImg` over `cardBg`. */
  background: string
  stampImage: string
  font: string
}

export function designHtml(st: Draft, p: CardParts): string {
  const id = String(st.vals.design)
  const { glyph, room, lean } = DESIGNS[id]!
  const v = st.vals as Record<string, string> & Record<string, number>
  const cq = (px: number) => `${(px / 8).toFixed(3)}cqw`
  const { slots, stamped, full } = cardNumbers(st)
  const cols = Math.min(cardContent.cols, slots)
  const { size, gap } = stampFit(slots, cols, room(st.vals.avatarOn ? v.avatarSize! : 0, 2 * 1.25 * v.titleSize! + (st.vals.descOn ? 27 : 0)))
  const repeat = st.sample === 'rep'
  const look = stampsLook(st)
  const frame = look || id === 'bar' ? '' : frameHtml(v.stampFrame, v.stampFrameSize, v.stampShape)

  const list = Array.from({ length: slots }, (_, i) => {
    const number = look ? lookHtml(look, 'empty', `<span>${i + 1}</span>`) : id === 'bar' ? '' : i + 1
    if (i >= stamped) return `<i>${number}${frame}</i>`
    // Fixed for each slot, so a stamp keeps its angle from one check-in to the next.
    const angle = lean && ((i * 47) % (2 * lean + 1)) - lean
    // Only the image: some designs paint the stamp's color under it.
    const face = p.stampImage && !look ? `background-image:${p.stampImage}` : ''
    const latest = i === stamped - 1 && !repeat
    // The slot as it was, which frame.js shows until the stamp lands.
    const empty = latest ? `<span class="tc-empty" data-empty>${number}</span>` : ''
    return `<i class="on">${empty}<span class="tc-stamp"${latest ? ' data-latest' : ''} style="rotate:${angle}deg;${face}">${look ? lookHtml(look, 'stamp') : p.stampImage ? '' : glyph}</span>${frame}</i>`
  }).join('')
  const stamps = `<div class="tc-slots${frame ? ' framed' : look ? ' look' : ''}" data-part="stamps" style="${look ? `${lookVars(look, st.vals)};` : ''}--stamp:${v.stampColor};--on-stamp:${inkOn(v.stampColor!)};--size:${cq(size)};--round:${id === 'bar' && v.stampShape === 'circle' ? '99cqw' : RADIUS[v.stampShape!]};--gap:${cq(gap)};--cols:${id === 'bar' ? slots : cols}">${list}</div>`

  const avatar = st.vals.avatarOn
    ? avatarHtml(st, 'avatar', '#3a3f6b', `width:${cq(v.avatarSize!)};height:${cq(v.avatarSize!)};font-size:${cq(v.avatarSize! * 0.46)}`, '魚')
    : ''
  const who =
    `<div class="tc-who"><b data-part="title" style="color:${v.titleColor};font-size:${cq(v.titleSize!)}">${p.title}</b>` +
    (st.vals.descOn ? `<small data-part="desc" style="color:${v.descColor}">${p.desc}</small>` : '') +
    '</div>'
  const state = repeat ? t('templateEditor.card.checkedIn') : full ? t('templateEditor.card.full') : ''
  // These two put 集滿 on the card itself, over the stamps or the edge; it is no part, so it stays when the count is
  // moved. `data-full` and `data-full-edge` wait in frame.js until the last stamp is down.
  const seal = full && (id === 'cafe' || id === 'sticker') ? `<span class="tc-seal" data-full>${state}</span>` : ''
  const count = `<span class="tc-count" data-part="plus" style="color:${v.plusColor}"><span><b>${counted(stamped, st.sample)}</b> / ${slots}</span>${state && !seal ? `<em${full ? ' data-full' : ''}>${state}</em>` : ''}</span>`

  const inside =
    id === 'clean'
      ? `${avatar && `<div class="tc-side" style="background:${v.stampColor}">${avatar}</div>`}<div class="tc-main"><div class="tc-top">${who}${count}</div>${stamps}</div>`
      : id === 'bar'
        ? `${avatar}<div class="tc-main">${who}${stamps}</div>${count}`
        : `<div class="tc-top">${id === 'cafe' ? avatar : ''}${who}${count}</div>${stamps}${id === 'sticker' ? avatar : ''}${seal}`
  return (
    `<div class="te-fill tc tc-${id}${full ? ' full' : ''}${avatar ? '' : ' no-avatar'}" style="font-family:${p.font}">` +
    `<div class="tc-card"${full && !seal ? ' data-full-edge' : ''} style="--avatar:${cq(v.avatarSize!)};--stamp:${v.stampColor};--on-stamp:${inkOn(v.stampColor!)};border-radius:${cq(v.radius!)};background:${p.background}">${inside}</div></div>`
  )
}

/** `--u` is one pixel of the 800 × 400 card. */
export const CARD_CSS = `
.tc{--u:.125cqw;display:grid;line-height:1.25}
.tc-card{position:relative;box-sizing:border-box;min-width:0;min-height:0}
.tc-top{display:flex;min-height:calc(84*var(--u));align-items:center;gap:calc(18*var(--u))}
.tc-who{display:grid;gap:calc(2*var(--u));min-width:0;margin-right:auto}
:is(.tc-who,.te-who) b{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2;overflow:hidden;overflow-wrap:anywhere}
:is(.tc-who,.te-who) small{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.tc-who small{font-size:calc(20*var(--u))}
.tc-count{flex:none;display:grid;justify-items:end;font-size:calc(24*var(--u));font-weight:600;line-height:1.1;white-space:nowrap;font-variant-numeric:tabular-nums}
.tc-count b{font-size:calc(52*var(--u));font-weight:800}
.tc-count em{font-size:calc(20*var(--u));font-style:normal;font-weight:800}
.tc-slots{display:grid;grid-template-columns:repeat(var(--cols),var(--size));gap:var(--gap)}
.tc-slots i{position:relative;box-sizing:border-box;display:grid;place-items:center;height:var(--size);border-radius:var(--round);font-style:normal;font-weight:700;font-size:calc(var(--size)*.36);font-variant-numeric:tabular-nums}
.tc-empty{position:absolute;inset:0;display:grid;place-items:center;border-radius:var(--round)}
.tc-stamp{position:absolute;inset:0;display:grid;place-items:center;border-radius:var(--round);color:var(--stamp)}
.tc-stamp svg{display:block;width:100%;height:100%}

.tc-clean .tc-card{display:flex;overflow:hidden}
.tc-clean .tc-side{flex:none;display:grid;place-items:center;width:calc(220*var(--u))}
.tc-clean .avatar{box-shadow:0 0 0 calc(7*var(--u)) #fff}
.tc-clean .tc-main{flex:1;min-width:0;display:grid;align-content:center;gap:calc(24*var(--u));padding:calc(24*var(--u)) calc(36*var(--u))}
.tc-clean .tc-slots i{background:color-mix(in srgb,currentColor 14%,transparent);color:#9fb0c4}
.tc-clean .tc-stamp{inset:0;rotate:none!important;background-color:var(--stamp);color:var(--on-stamp)}
.tc-clean .tc-stamp svg{width:68%;height:68%}
.tc-clean i:nth-child(3n+1) svg{rotate:-12deg}.tc-clean i:nth-child(3n) svg{rotate:9deg}
.tc-clean.full .tc-card{box-shadow:inset 0 0 0 calc(7*var(--u)) var(--stamp)}

.tc-cafe .tc-card{display:grid;align-content:center;justify-items:center;gap:calc(22*var(--u));padding:calc(32*var(--u)) calc(48*var(--u))}
.tc-cafe .tc-card::before{content:'';position:absolute;inset:calc(13*var(--u));border:calc(2*var(--u)) solid #4a342755;border-radius:calc(8*var(--u))}
.tc-cafe .tc-top{width:100%}
.tc-cafe .avatar{box-shadow:0 0 0 calc(3*var(--u)) #4a3427}
.tc-cafe .tc-slots{column-gap:calc((100% - var(--cols)*var(--size))/max(1,var(--cols) - 1));width:100%}
.tc-cafe .tc-slots i,.tc-cafe .tc-empty{border:min(calc(2*var(--u)),calc(var(--size)*.1)) dashed #4a342799;color:#6b5140}
.tc-cafe .tc-empty{inset:calc(-1*min(calc(2*var(--u)),calc(var(--size)*.1)))}
.tc-cafe .tc-slots i.on{border-color:transparent}
.tc-cafe .tc-stamp{inset:calc(var(--size)*-.05);opacity:.9}
.tc-ring,.tc-ring:after{position:absolute;inset:2%;box-sizing:border-box;border:calc(var(--size)*.065) solid;border-radius:var(--round)}
.tc-ring:after{content:'';inset:calc(var(--size)*.05);border-width:calc(var(--size)*.028)}
.tc-cafe .tc-seal{position:absolute;right:calc(38*var(--u));bottom:calc(34*var(--u));z-index:1;padding:calc(6*var(--u)) calc(26*var(--u));border:calc(6*var(--u)) solid var(--stamp);border-radius:calc(9*var(--u));background:#f6ead3;color:var(--stamp);font-size:calc(46*var(--u));font-weight:800;line-height:1.3;rotate:-9deg}

.tc-sticker .tc-card{display:grid;align-content:center;gap:calc(18*var(--u));margin:calc(28*var(--u)) calc(14*var(--u)) calc(14*var(--u)) calc(46*var(--u));padding:calc(20*var(--u)) calc(34*var(--u)) calc(20*var(--u)) max(calc(174*var(--u)),calc(var(--avatar) - 6*var(--u)));border:calc(8*var(--u)) solid #fff;box-shadow:0 calc(4*var(--u)) calc(12*var(--u)) #0005}
.tc-sticker.no-avatar .tc-card{margin-left:calc(14*var(--u));padding-left:calc(34*var(--u))}
.tc-sticker .avatar{position:absolute;left:calc(-40*var(--u));top:50%;margin-top:calc(var(--avatar)/-2 - 10*var(--u));border:calc(10*var(--u)) solid #fff;box-shadow:0 calc(4*var(--u)) calc(12*var(--u)) #0004;rotate:-5deg}
.tc-sticker .tc-count>span{padding:calc(4*var(--u)) calc(20*var(--u));border-radius:99cqw;background:var(--stamp);color:var(--on-stamp)}
.tc-sticker .tc-count b{font-size:1.15em}
.tc-sticker .tc-slots i{background:#fff;border:min(calc(4*var(--u)),calc(var(--size)*.1)) solid #ffc2d4;color:#8c5f7b}
.tc-sticker .tc-slots i:nth-child(3n+2){border-color:#b9defa}.tc-sticker .tc-slots i:nth-child(3n){border-color:#ffe08a}
.tc-sticker .tc-slots i:nth-child(3n+2) .tc-stamp{color:#4ba9e8}.tc-sticker .tc-slots i:nth-child(3n) .tc-stamp{color:#eda61c}
.tc-sticker .tc-stamp{inset:9%}
.tc-sticker .tc-seal{position:absolute;right:calc(28*var(--u));top:calc(-30*var(--u));padding:calc(5*var(--u)) calc(26*var(--u));border:calc(6*var(--u)) solid #fff;border-radius:99cqw;background:#ffd84d;color:#5b3a55;font-size:calc(26*var(--u));font-weight:800;rotate:3deg}

.tc .tc-slots.framed :is(i,.tc-empty){border:0}
.tc .tc-slots.framed .tc-empty{inset:0}
.tc-cafe .tc-slots.framed .tc-stamp{inset:12%}
.tc .tc-slots.look :is(i,.tc-empty,.tc-stamp){border:0;background:none}
.tc .tc-slots.look :is(.tc-empty,.tc-stamp){inset:0;opacity:1}
.tc .avatar.framed{border:0;box-shadow:none}
.tc-sticker .avatar.framed{margin-top:calc(var(--avatar)/-2)}

.tc-bar{align-items:center}
.tc-bar .tc-card{display:flex;align-items:center;gap:calc(22*var(--u));margin:0 calc(8*var(--u));padding:calc(12*var(--u)) calc(36*var(--u)) calc(12*var(--u)) calc(12*var(--u))}
.tc-bar.no-avatar .tc-card{padding-left:calc(36*var(--u))}
.tc-bar .tc-main{flex:1;min-width:0;display:grid;gap:calc(10*var(--u))}
.tc-bar .tc-who{display:flex;align-items:baseline;gap:calc(14*var(--u))}
.tc-bar .tc-who b{-webkit-line-clamp:1}
.tc-bar .tc-slots{grid-template-columns:repeat(var(--cols),minmax(0,1fr));gap:min(calc(6*var(--u)),calc(120*var(--u)/var(--cols)))}
.tc-bar .tc-slots i{height:calc(14*var(--u));border-radius:var(--round);background:#ffffff38}
.tc-bar .tc-stamp{border-radius:inherit;background-color:var(--stamp)}
.tc-bar.full .tc-card{box-shadow:inset 0 0 0 calc(5*var(--u)) var(--stamp)}
`
