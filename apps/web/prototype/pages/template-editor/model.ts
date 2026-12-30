// The overlay templates of prototype/ui-v2.html: what each kind of overlay lets the streamer change, and the demo library.
import { amount, many, name } from '../../many'
import { type Effects, WHOLE, used } from './effects'
import { t } from './i18n'

export type Kind = 'chat' | 'alerts' | 'checkin'
export type WordKind = 'chat' | 'alerts'
export type Val = string | number | boolean
export type Opt = [string, string]

export interface Var {
  k: string
  type: 'color' | 'range' | 'toggle' | 'text' | 'image' | 'font' | 'select'
  label: string
  min?: number
  max?: number
  unit?: string
  opts?: Opt[]
  none?: string
  same?: string
  /** Whether it changes anything as the others are set; left out, it always does. */
  when?: (vals: Record<string, Val>) => boolean
}
export interface Part {
  id: string
  label: string
  icon: string
  vars: Var[]
  move?: boolean
  nudge?: boolean
  size?: string
  show?: string
  sample?: string
  words?: boolean
  /** The variable that names the pack's look it is drawn with; '' is the template's own. */
  look?: string
}
export interface Box {
  x: number
  y: number
  w: number
  h?: number
}
export interface Point {
  x: number
  y: number
}
export interface Layer extends Box {
  id: string
  type: 'image' | 'text'
  visible: boolean
  file?: string
  opacity?: number
  radius?: number
  text?: string
  font?: string
  size?: number
  color?: string
  stroke?: string
}
export interface Variant {
  vars: Record<string, Val>
  icon?: string
}
export type Adv = Record<string, string | number>

export interface KindDef {
  name: string
  from: string
  w: number
  h: number
  ratio: string
  full?: boolean
  files: string[]
  samples: Opt[]
  whole: Var[]
  parts: Part[]
  defaults: Record<string, Val>
  effects?: Effects
  pos?: Record<string, Box>
}

export interface Entry {
  name: string
  builtin?: boolean
  /** Never had a version for OBS: it could not be applied from the start (`whyNot`). */
  fresh?: boolean
  /** When its first version was made. */
  at?: string
  errors?: boolean
  v?: Record<string, Val>
  pos?: Record<string, Box>
  off?: Record<string, Point>
  hide?: Record<string, boolean>
  layers?: Layer[]
  lbase?: Record<string, Box>
  files?: string[]
  fonts?: string[]
  style?: Record<string, Adv>
  variants?: Record<string, Variant>
  effects?: Effects
  css?: string
  /** A text layer reached past the canvas when it was drawn last. */
  tall?: boolean
}

export const MAX_CSS_BYTES = 64 * 1024
export const tooBig = (css: string) => new Blob([css]).size > MAX_CSS_BYTES
/** Why a template cannot be applied as it is now, as a key of `templateEditor.status`; '' when it can. */
export const whyNot = (s: Pick<Entry, 'errors' | 'css' | 'tall'>) => (s.errors ? 'broken' : tooBig(s.css ?? '') ? 'cssTooBig' : s.tall ? 'tall' : '')

export const FONT_OPTS: Opt[] = [['noto', 'Noto Sans TC'], ['round', 'jf open 粉圓'], ['serif', 'Noto Serif TC']]
const FONT_CSS: Record<string, string> = { noto: "'Noto Sans TC', sans-serif", round: "'jf-openhuninn', 'Noto Sans TC', sans-serif", serif: "'Noto Serif TC', serif" }
// An uploaded font file; the preview fakes it with a stand-in.
export const fontCss = (f = '') => FONT_CSS[f] ?? "'Klee One', 'Noto Serif TC', serif"
export const STROKES: Opt[] = ['none', 'stroke', 'shadow'].map((k) => [k, t(`templateEditor.strokes.${k}`)])
/** The sample images with a see-through middle. The app would look at the picture's own pixels when it is added. */
export const SEE_THROUGH = new Set(['cat-frame.png', 'petals.png'])
// Sample images: the preview draws gradients in place of real files.
export const IMG: Record<string, string> = {
  'night.png': 'linear-gradient(160deg,#0b1026,#2a1b4a)',
  'paper.jpg': 'repeating-linear-gradient(0deg,#0000000a 0 2px,transparent 2px 6px),linear-gradient(#f5efe1,#f5efe1)',
  'cat.gif': 'radial-gradient(circle at 50% 45%,#fde68a 0 22%,transparent 23%),linear-gradient(135deg,#f472b6,#a78bfa)',
  'paw.png': 'radial-gradient(circle,#fff 0 30%,transparent 31%)',
  'sticker.png': 'radial-gradient(circle at 35% 35%,#fff8 0 12%,transparent 13%),radial-gradient(circle,#fb7185 0 60%,transparent 61%)',
  'petals.png': 'radial-gradient(circle at 20% 30%,#f9a8d4 0 4%,transparent 5%),radial-gradient(circle at 70% 20%,#fbcfe8 0 3%,transparent 4%),radial-gradient(circle at 85% 70%,#f9a8d4 0 4%,transparent 5%),radial-gradient(circle at 40% 80%,#fbcfe8 0 3%,transparent 4%)',
  'logo.png': 'linear-gradient(135deg,#38bdf8,#818cf8)',
  // An avatar frame: see-through in the middle, and wider than the avatar.
  'cat-frame.png': `url(data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 130 130"><path d="M17 43 16 8 43 17ZM113 43 114 8 87 17Z" fill="#f9a8d4" stroke="#fff" stroke-width="3" stroke-linejoin="round"/><circle cx="65" cy="65" r="53" fill="none" stroke="#fff" stroke-width="12"/><circle cx="65" cy="65" r="53" fill="none" stroke="#f472b6" stroke-width="7"/><circle cx="65" cy="119" r="8" fill="#fde047" stroke="#fff" stroke-width="3"/></svg>')})`,
  'maple.png': `url(data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><path d="M50,4 L58,22 L68,16 L65,40 L78,27 L82,36 L95,33 L88,48 L95,53 L73,69 L77,77 L53,73 L54,96 L46,96 L47,73 L23,77 L27,69 L5,53 L12,48 L5,33 L18,36 L22,27 L35,40 L32,16 L42,22 Z" fill="#fff"/></svg>')})`,
}
export const POOL = ['sticker.png', 'logo.png', 'cat.gif', 'petals.png']
export const FONT_POOL = ['HanaMin.woff2', 'Cubic11.ttf']

export const V = (k: string, type: Var['type'], label: string, o: Partial<Var> = {}): Var => ({ k, type, label, ...o })
export const size = (k: string, label: string, min: number, max: number) => V(k, 'range', label, { min, max, unit: 'px' })
export const pct = (k: string, label: string) => V(k, 'range', label, { min: 0, max: 100, unit: '%' })

/** The slots of the bar design are one thin line: no room for a frame, and always one row. */
export const slotted = (vals: Record<string, Val>) => vals.design !== 'bar'
/** The stamp's own shape and pictures count only without a look; its color does either way. */
const plain = (vals: Record<string, Val>) => !slotted(vals) || !vals.stampsLook
const SHAPES: Opt[] = ['circle', 'rounded', 'square'].map((shape) => [shape, t(`templateEditor.opts.${shape}`)])
/** What every avatar can change besides its size: its shape, and an image around it with a see-through middle. */
const avatarVars = () => [
  V('avatarShape', 'select', t('templateEditor.vars.shape'), { opts: SHAPES, when: (vals) => !vals.avatarLook }),
  V('avatarFrame', 'image', t('templateEditor.vars.frame'), { none: t('templateEditor.vars.none'), when: (vals) => !vals.avatarLook }),
  V('avatarFrameSize', 'range', t('templateEditor.vars.frameSize'), { min: 100, max: 200, unit: '%', when: (vals) => !vals.avatarLook && !!vals.avatarFrame }),
]
const AVATAR = { avatarLook: '', avatarShape: 'circle', avatarFrame: '', avatarFrameSize: 130 }

// Wording lives in the alerts and chat settings, shared by every template of that overlay.
const LABEL: Record<string, string> = Object.fromEntries(['user', 'tier', 'months', 'count', 'viewers', 'reward', 'level'].map((k) => [k, t(`templateEditor.fields.${k}`)]))
export const FIELD: Record<string, string> = Object.fromEntries(Object.entries(LABEL).map(([k, l]) => [l, k]))
export const fieldLabel = (f: string) => LABEL[f] ?? f

export interface Words {
  label: string
  text: string
  fields: string[]
  sample: Record<string, string | number>
}
const w = (of: WordKind, event: string, sample: Words['sample'], fields = Object.keys(sample)): Words => ({
  label: t(`templateEditor.events.${of}.${event}.label`),
  text: t(`templateEditor.events.${of}.${event}.text`),
  fields,
  sample,
})
export const WORDS: Record<WordKind, Record<string, Words>> = {
  alerts: {
    follow: w('alerts', 'follow', { user: '小雨' }),
    subscribe: w('alerts', 'subscribe', { user: '阿凱', tier: 'Tier 1' }),
    resubscribe: w('alerts', 'resubscribe', { user: '莓莓', months: 6 }),
    gift: w('alerts', 'gift', { user: '小魚', count: 5 }),
    cheer: w('alerts', 'cheer', { user: '莓莓', count: 500 }),
    raid: w('alerts', 'raid', { user: 'nightowl_tw', viewers: 12 }),
    hypetrain: w('alerts', 'hypetrain', { level: 3 }),
  },
  chat: {
    follow: w('chat', 'follow', { user: '小雨' }),
    sub: w('chat', 'sub', { user: '阿凱', tier: 'Tier 1', months: 6 }),
    raid: w('chat', 'raid', { user: 'nightowl_tw', viewers: 12 }),
    redeem: w('chat', 'redeem', { user: '橘子', reward: '喝水提醒' }),
  },
}

const nameInTitle = (of: 'nameInTitle' | 'nameInEvent'): Part => ({
  id: 'title-name', label: t(`templateEditor.parts.${of}`), icon: 'pi-user',
  vars: [V('tnColor', 'color', t('templateEditor.vars.color'), { same: 'tnSame' }), V('tnBold', 'toggle', t('templateEditor.vars.bold'))],
})

// full: a 1920×1080 overlay whose card moves on the canvas; otherwise the overlay is the component, and OBS places it.
// parts: move = the box moves and resizes; nudge = shifts by an offset inside the layout; size = the variable the corner
// handle changes; show = the variable the eye toggles.
export const KINDS: Record<Kind, KindDef> = {
  chat: {
    name: t('templateEditor.kinds.chat'), from: '/chat', w: 400, h: 600, ratio: '2 / 3', files: ['night.png', 'cat-frame.png'],
    samples: [['3', t('templateEditor.samples.three')], ['8', t('templateEditor.samples.eight')], ['long', t('templateEditor.samples.long')], ['mix', t('templateEditor.samples.mix')]],
    whole: [V('font', 'font', t('templateEditor.vars.font')), V('bgColor', 'color', t('templateEditor.vars.background')), pct('bgAlpha', t('templateEditor.vars.backgroundAlpha')), V('bgImg', 'image', t('templateEditor.vars.backgroundImage'), { none: t('templateEditor.vars.none') }), size('gap', t('templateEditor.vars.gap'), 0, 24), V('flow', 'select', t('templateEditor.vars.flow'), { opts: [['bottom', t('templateEditor.opts.bottom')], ['top', t('templateEditor.opts.top')]] })],
    parts: [
      { id: 'msg', label: t('templateEditor.parts.msg'), icon: 'pi-comment', vars: [V('msgBg', 'color', t('templateEditor.vars.msgBg')), pct('msgAlpha', t('templateEditor.vars.opacity')), size('radius', t('templateEditor.vars.radius'), 0, 24)] },
      { id: 'avatar', label: t('templateEditor.parts.avatar'), icon: 'pi-user', look: 'avatarLook', show: 'avatarOn', vars: [V('avatarOn', 'toggle', t('templateEditor.vars.show')), V('avatarSide', 'select', t('templateEditor.vars.position'), { opts: [['left', t('templateEditor.opts.left')], ['right', t('templateEditor.opts.right')]] }), ...avatarVars()] },
      { id: 'badge', label: t('templateEditor.parts.badge'), icon: 'pi-shield', show: 'badgeOn', vars: [V('badgeOn', 'toggle', t('templateEditor.vars.show'))] },
      { id: 'name', label: t('templateEditor.parts.name'), icon: 'pi-id-card', vars: [V('nameTwitch', 'toggle', t('templateEditor.vars.twitchColor')), V('nameColor', 'color', t('templateEditor.vars.defaultColor')), size('nameSize', t('templateEditor.vars.fontSize'), 12, 40), V('nameBold', 'toggle', t('templateEditor.vars.bold'))] },
      { id: 'role-tag', label: t('templateEditor.parts.roleTag'), icon: 'pi-tags', show: 'roleOn', vars: [V('roleOn', 'toggle', t('templateEditor.vars.show'))] },
      { id: 'text', label: t('templateEditor.parts.text'), icon: 'pi-align-left', vars: [V('textColor', 'color', t('templateEditor.vars.color')), size('textSize', t('templateEditor.vars.fontSize'), 12, 40), V('stroke', 'select', t('templateEditor.vars.effect'), { opts: STROKES })] },
      { id: 'event', label: t('templateEditor.parts.event'), icon: 'pi-bell', sample: 'mix', vars: [V('evBg', 'color', t('templateEditor.vars.msgBg')), pct('evAlpha', t('templateEditor.vars.opacity'))] },
      { id: 'event-icon', label: t('templateEditor.parts.eventIcon'), icon: 'pi-star', show: 'evIconOn', sample: 'mix', vars: [V('evIconOn', 'toggle', t('templateEditor.vars.show')), V('evIconColor', 'color', t('templateEditor.vars.color'))] },
      { id: 'event-title', label: t('templateEditor.parts.eventTitle'), icon: 'pi-pencil', sample: 'mix', words: true, vars: [V('evColor', 'color', t('templateEditor.vars.color')), size('evSize', t('templateEditor.vars.fontSize'), 12, 40)] },
      { ...nameInTitle('nameInEvent'), sample: 'mix' },
    ],
    defaults: {
      font: 'noto', bgColor: '#000000', bgAlpha: 0, bgImg: '', gap: 6, flow: 'bottom', msgBg: '#000000', msgAlpha: 63, radius: 4, avatarOn: false, avatarSide: 'left', ...AVATAR, badgeOn: true, nameTwitch: true, nameColor: '#ffffff', nameSize: 22, nameBold: true, roleOn: true, textColor: '#ffffff', textSize: 22, stroke: 'none',
      evBg: '#000000', evAlpha: 40, evIconOn: true, evIconColor: '#f472b6', evColor: '#e2e8f0', evSize: 18, tnSame: true, tnColor: '#ffffff', tnBold: true,
    },
  },
  alerts: {
    name: t('templateEditor.kinds.alerts'), from: '/alerts', w: 1920, h: 1080, ratio: '16 / 9', full: true, files: ['cat.gif'],
    samples: Object.entries(WORDS.alerts).map(([k, v]) => [k, v.label]),
    whole: [V('font', 'font', t('templateEditor.vars.font')), V('stroke', 'select', t('templateEditor.vars.textEffect'), { opts: STROKES })],
    parts: [
      { id: 'card', label: t('templateEditor.parts.card'), icon: 'pi-stop', move: true, vars: [V('cardBg', 'color', t('templateEditor.vars.msgBg')), pct('cardAlpha', t('templateEditor.vars.opacity')), size('radius', t('templateEditor.vars.radius'), 0, 80), V('layout', 'select', t('templateEditor.vars.layout'), { opts: [['col', t('templateEditor.opts.col')], ['row', t('templateEditor.opts.row')]] })] },
      { id: 'icon', label: t('templateEditor.parts.icon'), icon: 'pi-star', nudge: true, size: 'iconSize', show: 'iconOn', vars: [V('iconOn', 'toggle', t('templateEditor.vars.show')), V('iconImg', 'image', t('templateEditor.vars.image'), { none: t('templateEditor.vars.builtinIcon') }), V('iconColor', 'color', t('templateEditor.vars.color')), size('iconSize', t('templateEditor.vars.size'), 24, 240)] },
      { id: 'title', label: t('templateEditor.parts.title'), icon: 'pi-pencil', nudge: true, size: 'titleSize', words: true, vars: [V('titleColor', 'color', t('templateEditor.vars.color')), size('titleSize', t('templateEditor.vars.fontSize'), 24, 160)] },
      nameInTitle('nameInTitle'),
      { id: 'message', label: t('templateEditor.parts.message'), icon: 'pi-comment', nudge: true, size: 'msgSize', show: 'msgOn', sample: 'cheer', vars: [V('msgOn', 'toggle', t('templateEditor.vars.show')), V('msgColor', 'color', t('templateEditor.vars.color')), size('msgSize', t('templateEditor.vars.fontSize'), 16, 96)] },
    ],
    defaults: { font: 'noto', stroke: 'none', cardBg: '#14162a', cardAlpha: 85, radius: 24, layout: 'col', iconOn: true, iconImg: '', iconColor: '#fbbf24', iconSize: 70, titleColor: '#ffffff', titleSize: 64, tnSame: true, tnColor: '#fde68a', tnBold: true, msgOn: true, msgColor: '#cbd5e1', msgSize: 36 },
    effects: { 'p:card': { enter: used('pop') } },
    pos: { card: { x: 560, y: 340, w: 800, h: 400 } },
  },
  checkin: {
    name: t('templateEditor.kinds.checkin'), from: '/card-style', w: 800, h: 400, ratio: '2 / 1', files: ['night.png', 'paper.jpg', 'paw.png', 'cat-frame.png'],
    samples: [['new', t('templateEditor.samples.new')], ['rep', t('templateEditor.samples.repeat')], ['full', t('templateEditor.samples.full')]],
    whole: [V('cardBg', 'color', t('templateEditor.vars.background')), pct('cardAlpha', t('templateEditor.vars.backgroundAlpha')), V('bgImg', 'image', t('templateEditor.vars.backgroundImage'), { none: t('templateEditor.vars.none') }), size('radius', t('templateEditor.vars.radius'), 0, 48), V('font', 'font', t('templateEditor.vars.font'))],
    parts: [
      { id: 'avatar', label: t('templateEditor.parts.avatar'), icon: 'pi-user', look: 'avatarLook', nudge: true, size: 'avatarSize', show: 'avatarOn', vars: [V('avatarOn', 'toggle', t('templateEditor.vars.show')), size('avatarSize', t('templateEditor.vars.size'), 24, 200), ...avatarVars()] },
      { id: 'title', label: t('templateEditor.parts.title'), icon: 'pi-pencil', nudge: true, size: 'titleSize', words: true, vars: [V('titleColor', 'color', t('templateEditor.vars.color')), size('titleSize', t('templateEditor.vars.fontSize'), 14, 48)] },
      { id: 'desc', label: t('templateEditor.parts.desc'), icon: 'pi-align-left', nudge: true, show: 'descOn', words: true, vars: [V('descOn', 'toggle', t('templateEditor.vars.show')), V('descColor', 'color', t('templateEditor.vars.color'))] },
      { id: 'stamps', label: t('templateEditor.parts.stamps'), icon: 'pi-th-large', look: 'stampsLook', vars: [V('stampColor', 'color', t('templateEditor.vars.color')), V('stampImg', 'image', t('templateEditor.vars.pattern'), { none: t('templateEditor.vars.star'), when: plain }), V('stampShape', 'select', t('templateEditor.vars.shape'), { opts: SHAPES, when: plain }), V('stampFrame', 'image', t('templateEditor.vars.frame'), { none: t('templateEditor.vars.none'), when: (vals) => slotted(vals) && plain(vals) }), V('stampFrameSize', 'range', t('templateEditor.vars.frameSize'), { min: 100, max: 200, unit: '%', when: (vals) => slotted(vals) && plain(vals) && !!vals.stampFrame })] },
      { id: 'plus', label: t('templateEditor.parts.plus'), icon: 'pi-plus', nudge: true, vars: [V('plusColor', 'color', t('templateEditor.vars.color'))] },
    ],
    // `design` (cards.ts) is what the template is, not a setting: no part lists it, and a copy keeps it.
    defaults: { design: '', cardBg: '#1e1b3a', cardAlpha: 100, bgImg: '', radius: 16, font: 'noto', avatarOn: true, avatarSize: 48, ...AVATAR, titleColor: '#ffffff', titleSize: 22, descOn: true, descColor: '#cbd5e1', stampColor: '#d8b7ff', stampImg: '', stampShape: 'circle', stampFrame: '', stampFrameSize: 115, stampsLook: '', plusColor: '#d8b7ff' },
    effects: { [WHOLE]: { enter: used('slide') }, 'p:stamps': { stamp: used('stamp') } },
  },
}

export const TEMPLATES: Record<string, Entry> = {
  'chat:default': { name: t('templateEditor.builtin.default'), builtin: true },
  'chat:compact': { name: t('templateEditor.builtin.compact'), builtin: true, v: { msgAlpha: 0, gap: 0, nameSize: 18, textSize: 18, stroke: 'stroke' } },
  'chat:bubble': { name: t('templateEditor.builtin.bubble'), builtin: true, v: { msgBg: '#ffffff', msgAlpha: 90, radius: 14, textColor: '#1a1a2a' } },
  'chat:big': { name: '大泡泡（直播用）', v: { msgBg: '#fdf4ff', msgAlpha: 92, radius: 18, textColor: '#1a1a2a', nameTwitch: false, nameColor: '#4c1d95', nameSize: 26, textSize: 26, avatarOn: true, evBg: '#fdf4ff', evAlpha: 80, evColor: '#4c1d95' } },
  'chat:neon': { name: '霓虹', errors: true, v: { msgAlpha: 0, textColor: '#e0f2fe', stroke: 'shadow' } },
  'alerts:default': { name: t('templateEditor.builtin.default'), builtin: true },
  'alerts:banner': { name: t('templateEditor.builtin.banner'), builtin: true, v: { layout: 'row', radius: 0, titleSize: 48, iconSize: 54, msgOn: false }, effects: { 'p:card': { enter: used('slide') } }, pos: { card: { x: 0, y: 0, w: 1920, h: 160 } } },
  'alerts:text': { name: t('templateEditor.builtin.text'), builtin: true, v: { cardAlpha: 0, iconOn: false, stroke: 'stroke' } },
  'alerts:flash': { name: '大字閃光', v: { titleColor: '#fde047', titleSize: 96, iconSize: 106, cardAlpha: 0, stroke: 'shadow' } },
  'checkin:clean': { name: t('templateEditor.builtin.clean'), builtin: true, v: { design: 'clean', cardBg: '#1b2330', radius: 28, avatarSize: 144, titleColor: '#f3f6fa', titleSize: 32, descColor: '#b5c0cf', stampColor: '#ffc94d', stampShape: 'rounded', plusColor: '#ffc94d' } },
  'checkin:cafe': { name: t('templateEditor.builtin.cafe'), builtin: true, v: { design: 'cafe', cardBg: '#f6ead3', radius: 16, font: 'serif', avatarSize: 76, titleColor: '#4a3427', titleSize: 32, descColor: '#6b5140', stampColor: '#b3352c', plusColor: '#4a3427' }, effects: { [WHOLE]: { enter: used('fade') }, 'p:stamps': { stamp: used('stamp') } } },
  'checkin:sticker': { name: t('templateEditor.builtin.sticker'), builtin: true, v: { design: 'sticker', cardBg: '#fff4f8', radius: 40, font: 'round', avatarSize: 180, titleColor: '#5b3a55', titleSize: 30, descColor: '#7d5a75', stampColor: '#ff6f91', plusColor: '#7d5a75' }, effects: { [WHOLE]: { enter: used('pop') }, 'p:stamps': { stamp: used('pop') } } },
  'checkin:bar': { name: t('templateEditor.builtin.bar'), builtin: true, v: { design: 'bar', cardBg: '#0d1411', cardAlpha: 91, radius: 60, avatarSize: 84, titleSize: 28, descOn: false, descColor: '#b7c7bf', stampColor: '#7ff0c0', plusColor: '#7ff0c0' }, effects: { [WHOLE]: { enter: used('slide') }, 'p:stamps': { stamp: used('pop') } } },
  'checkin:night': { name: '夜空', v: { bgImg: 'night.png', stampColor: '#fde68a', plusColor: '#fde68a' }, effects: { [WHOLE]: { enter: used('pop') }, 'p:stamps': { stamp: used('stamp') } } },
  'checkin:sakura': {
    name: '櫻花飄落', files: ['petals.png'], fonts: ['Sakura.woff2'],
    v: { cardBg: '#fde2ea', font: 'Sakura.woff2', titleColor: '#3b2a1a', descColor: '#6b5a48', stampColor: '#e11d74', plusColor: '#e11d74' },
    layers: [{ id: 'img1', type: 'image', file: 'petals.png', x: 520, y: 0, w: 280, h: 160, opacity: 80, radius: 0, visible: true }],
  },
}

/** What the sample zip of each overlay holds: importing is faked, the template in it is drawn like any other. */
export const IMPORTED: Record<Kind, Omit<Entry, 'name'>> = {
  chat: {
    files: ['petals.png'],
    v: { font: 'round', bgImg: 'petals.png', gap: 10, msgBg: '#fff0f5', msgAlpha: 95, radius: 20, avatarOn: true, nameTwitch: false, nameColor: '#c2255c', textColor: '#5b2a3c', evBg: '#ffd6e4', evAlpha: 95, evIconColor: '#e11d74', evColor: '#9d174d' },
    effects: { 'p:msg': { enter: used('pop') } },
  },
  alerts: {
    v: { cardBg: '#101820', cardAlpha: 100, radius: 0, iconColor: '#ffd84a', titleColor: '#7cff6b', msgColor: '#c8facc' },
    css: '[data-part="card"] { border: 0.5cqw solid #7cff6b; box-shadow: 0.7cqw 0.7cqw 0 #1f7a3a; }\n[data-part="title"], [data-part="message"] { font-family: monospace; }',
  },
  checkin: {
    files: ['maple.png'],
    v: { cardBg: '#3b1d14', radius: 24, font: 'serif', titleColor: '#ffedd5', descColor: '#fdba74', stampColor: '#ea580c', stampImg: 'maple.png', plusColor: '#fdba74' },
  },
}

// `?many`: a long library for each overlay, and every layer a template may have (MAX_LAYERS) on the one the editor opens.
if (many) {
  for (const kind of ['chat', 'alerts', 'checkin'] as const) {
    for (let i = 0; i < Math.min(amount!, 300); i++) TEMPLATES[`${kind}:many${i}`] = { name: name(i) }
  }
  TEMPLATES['chat:default']!.layers = Array.from({ length: Math.min(amount!, 20) }, (_, i) => ({ id: `txt${i + 1}`, type: 'text', text: name(i), x: 20, y: 20 + i * 30, w: 280, h: 28, size: 18, visible: i % 4 !== 3 }))
}

// A blank template starts with everything optional switched off.
export const BLANK: Record<Kind, Record<string, Val>> = {
  chat: { msgAlpha: 0, avatarOn: false, badgeOn: false, roleOn: false, evAlpha: 0, evIconOn: false },
  alerts: { cardAlpha: 0, iconOn: false, msgOn: false },
  checkin: { cardAlpha: 0, avatarOn: false, descOn: false },
}
