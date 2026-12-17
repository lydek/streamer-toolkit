// The overlay templates of prototype/ui-v2.html: what each kind of overlay lets the streamer change, and the demo library.
// shortcut: labels are written here instead of zh-TW.json, move them to i18n keys when the editor goes into the app.
import { amount, many, name } from '../../many'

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
  pos?: Record<string, Box>
}

export interface Entry {
  name: string
  builtin?: boolean
  fresh?: boolean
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
  css?: string
}

export const FONT_OPTS: Opt[] = [['noto', 'Noto Sans TC'], ['round', 'jf open 粉圓'], ['serif', 'Noto Serif TC']]
const FONT_CSS: Record<string, string> = { noto: "'Noto Sans TC', sans-serif", round: "'jf-openhuninn', 'Noto Sans TC', sans-serif", serif: "'Noto Serif TC', serif" }
// An uploaded font file; the preview fakes it with a stand-in.
export const fontCss = (f = '') => FONT_CSS[f] ?? "'Klee One', 'Noto Serif TC', serif"
export const ANIMS: Opt[] = [['slide', '滑入'], ['fade', '淡入'], ['pop', '彈出'], ['none', '沒有動畫']]
export const STROKES: Opt[] = [['none', '無'], ['stroke', '描邊'], ['shadow', '陰影']]
// Sample images: the preview draws gradients in place of real files.
export const IMG: Record<string, string> = {
  'night.png': 'linear-gradient(160deg,#0b1026,#2a1b4a)',
  'paper.jpg': 'repeating-linear-gradient(0deg,#0000000a 0 2px,transparent 2px 6px),linear-gradient(#f5efe1,#f5efe1)',
  'cat.gif': 'radial-gradient(circle at 50% 45%,#fde68a 0 22%,transparent 23%),linear-gradient(135deg,#f472b6,#a78bfa)',
  'paw.png': 'radial-gradient(circle,#fff 0 30%,transparent 31%)',
  'sticker.png': 'radial-gradient(circle at 35% 35%,#fff8 0 12%,transparent 13%),radial-gradient(circle,#fb7185 0 60%,transparent 61%)',
  'petals.png': 'radial-gradient(circle at 20% 30%,#f9a8d4 0 4%,transparent 5%),radial-gradient(circle at 70% 20%,#fbcfe8 0 3%,transparent 4%),radial-gradient(circle at 85% 70%,#f9a8d4 0 4%,transparent 5%),radial-gradient(circle at 40% 80%,#fbcfe8 0 3%,transparent 4%)',
  'logo.png': 'linear-gradient(135deg,#38bdf8,#818cf8)',
}
export const POOL = ['sticker.png', 'logo.png', 'cat.gif', 'petals.png']
export const FONT_POOL = ['HanaMin.woff2', 'Cubic11.ttf']

export const V = (k: string, type: Var['type'], label: string, o: Partial<Var> = {}): Var => ({ k, type, label, ...o })
export const size = (k: string, label: string, min: number, max: number) => V(k, 'range', label, { min, max, unit: 'px' })
export const pct = (k: string, label: string) => V(k, 'range', label, { min: 0, max: 100, unit: '%' })

// Wording lives in the alerts and chat settings, shared by every template of that overlay.
const LABEL: Record<string, string> = { user: '觀眾', tier: '方案', months: '月數', count: '數量', viewers: '人數', reward: '獎勵', level: '等級', channel: '頻道', amount: '金額' }
export const FIELD: Record<string, string> = Object.fromEntries(Object.entries(LABEL).map(([k, l]) => [l, k]))
export const fieldLabel = (f: string) => LABEL[f] ?? f

export interface Words {
  label: string
  text: string
  fields: string[]
  sample: Record<string, string | number>
}
const w = (label: string, text: string, sample: Words['sample'], fields = Object.keys(sample)): Words => ({ label, text, fields, sample })
export const WORDS: Record<WordKind, Record<string, Words>> = {
  alerts: {
    follow: w('追隨', '{觀眾} 追隨了！', { user: '小雨' }),
    subscribe: w('新訂閱', '{觀眾} 訂閱了 {方案}', { user: '阿凱', tier: 'Tier 1' }),
    resubscribe: w('續訂', '{觀眾} 續訂了 {月數} 個月！', { user: '莓莓', months: 6 }),
    gift: w('送禮訂閱', '{觀眾} 送了 {數量} 份訂閱！', { user: '小魚', count: 5 }),
    cheer: w('小奇點', '{觀眾} 送出 {數量} 小奇點', { user: '莓莓', count: 500 }),
    raid: w('揪團', '{觀眾} 帶著 {人數} 人揪團', { user: 'nightowl_tw', viewers: 12 }),
    hypetrain: w('熱力列車', '熱力列車第 {等級} 級！', { level: 3 }),
    shared: w('共享聊天', '和 {頻道} 開始共享聊天', { channel: 'pianocat' }),
    charity: w('慈善捐款', '{觀眾} 捐了 {金額}', { user: '橘子', amount: 'NT$100' }),
  },
  chat: {
    follow: w('追隨', '{觀眾} 追隨了', { user: '小雨' }),
    sub: w('訂閱', '{觀眾} 訂閱了', { user: '阿凱', tier: 'Tier 1', months: 6 }),
    raid: w('揪團', '{觀眾} 帶 {人數} 人來了', { user: 'nightowl_tw', viewers: 12 }),
    redeem: w('點數兌換', '{觀眾} 兌換了「{獎勵}」', { user: '橘子', reward: '喝水提醒' }),
  },
}

const nameInTitle = (of: string): Part => ({
  id: 'title-name', label: of === '標題' ? '標題裡的名字' : '事件裡的名字', icon: 'pi-user',
  vars: [V('tnColor', 'color', '顏色', { same: 'tnSame' }), V('tnBold', 'toggle', '粗體')],
})

// full: a 1920×1080 overlay whose card moves on the canvas; otherwise the overlay is the component, and OBS places it.
// parts: move = the box moves and resizes; nudge = shifts by an offset inside the layout; size = the variable the corner
// handle changes; show = the variable the eye toggles.
export const KINDS: Record<Kind, KindDef> = {
  chat: {
    name: '聊天室', from: '/chat', w: 400, h: 600, ratio: '2 / 3', files: ['night.png'],
    samples: [['3', '3 則訊息'], ['8', '8 則訊息'], ['long', '長名字和表情'], ['mix', '身分和事件']],
    whole: [V('font', 'font', '字型'), V('bgColor', 'color', '背景'), pct('bgAlpha', '背景不透明度'), V('bgImg', 'image', '背景圖', { none: '不用' }), size('gap', '訊息間距', 0, 24), V('flow', 'select', '新訊息', { opts: [['bottom', '在下面'], ['top', '在上面']] })],
    parts: [
      { id: 'msg', label: '訊息框', icon: 'pi-comment', vars: [V('msgBg', 'color', '底色'), pct('msgAlpha', '不透明度'), size('radius', '圓角', 0, 24)] },
      { id: 'avatar', label: '頭像', icon: 'pi-user', show: 'avatarOn', vars: [V('avatarOn', 'toggle', '顯示'), V('avatarSide', 'select', '位置', { opts: [['left', '左邊'], ['right', '右邊']] })] },
      { id: 'badge', label: '徽章', icon: 'pi-shield', show: 'badgeOn', vars: [V('badgeOn', 'toggle', '顯示')] },
      { id: 'name', label: '名稱', icon: 'pi-id-card', vars: [V('nameTwitch', 'toggle', '用觀眾的 Twitch 顏色'), V('nameColor', 'color', '預設顏色'), size('nameSize', '字級', 12, 40), V('nameBold', 'toggle', '粗體')] },
      { id: 'role-tag', label: '身分組標籤', icon: 'pi-tags', show: 'roleOn', vars: [V('roleOn', 'toggle', '顯示')] },
      { id: 'text', label: '內文', icon: 'pi-align-left', vars: [V('textColor', 'color', '顏色'), size('textSize', '字級', 12, 40), V('stroke', 'select', '效果', { opts: STROKES })] },
      { id: 'event', label: '事件框', icon: 'pi-bell', sample: 'mix', vars: [V('evBg', 'color', '底色'), pct('evAlpha', '不透明度')] },
      { id: 'event-icon', label: '事件圖示', icon: 'pi-star', show: 'evIconOn', sample: 'mix', vars: [V('evIconOn', 'toggle', '顯示'), V('evIconColor', 'color', '顏色')] },
      { id: 'event-title', label: '事件文字', icon: 'pi-pencil', sample: 'mix', words: true, vars: [V('evColor', 'color', '顏色'), size('evSize', '字級', 12, 40)] },
      { ...nameInTitle('事件文字'), sample: 'mix' },
    ],
    defaults: {
      font: 'noto', bgColor: '#000000', bgAlpha: 0, bgImg: '', gap: 6, flow: 'bottom', msgBg: '#000000', msgAlpha: 63, radius: 4, avatarOn: false, avatarSide: 'left', badgeOn: true, nameTwitch: true, nameColor: '#ffffff', nameSize: 22, nameBold: true, roleOn: true, textColor: '#ffffff', textSize: 22, stroke: 'none',
      evBg: '#000000', evAlpha: 40, evIconOn: true, evIconColor: '#f472b6', evColor: '#e2e8f0', evSize: 18, tnSame: true, tnColor: '#ffffff', tnBold: true,
    },
  },
  alerts: {
    name: '特效', from: '/alerts', w: 1920, h: 1080, ratio: '16 / 9', full: true, files: ['cat.gif'],
    samples: Object.entries(WORDS.alerts).map(([k, v]) => [k, v.label]),
    whole: [V('font', 'font', '字型'), V('stroke', 'select', '文字效果', { opts: STROKES }), V('anim', 'select', '進場動畫', { opts: ANIMS })],
    parts: [
      { id: 'card', label: '外框', icon: 'pi-stop', move: true, vars: [V('cardBg', 'color', '底色'), pct('cardAlpha', '不透明度'), size('radius', '圓角', 0, 80), V('layout', 'select', '排列', { opts: [['col', '直的'], ['row', '橫的']] })] },
      { id: 'icon', label: '圖示', icon: 'pi-star', nudge: true, size: 'iconSize', show: 'iconOn', vars: [V('iconOn', 'toggle', '顯示'), V('iconImg', 'image', '圖片', { none: '內建圖示' }), V('iconColor', 'color', '顏色'), size('iconSize', '大小', 24, 240)] },
      { id: 'title', label: '標題', icon: 'pi-pencil', nudge: true, size: 'titleSize', words: true, vars: [V('titleColor', 'color', '顏色'), size('titleSize', '字級', 24, 160)] },
      nameInTitle('標題'),
      { id: 'message', label: '留言', icon: 'pi-comment', nudge: true, size: 'msgSize', show: 'msgOn', sample: 'cheer', vars: [V('msgOn', 'toggle', '顯示'), V('msgColor', 'color', '顏色'), size('msgSize', '字級', 16, 96)] },
    ],
    defaults: { font: 'noto', stroke: 'none', anim: 'pop', cardBg: '#14162a', cardAlpha: 85, radius: 24, layout: 'col', iconOn: true, iconImg: '', iconColor: '#fbbf24', iconSize: 70, titleColor: '#ffffff', titleSize: 64, tnSame: true, tnColor: '#fde68a', tnBold: true, msgOn: true, msgColor: '#cbd5e1', msgSize: 36 },
    pos: { card: { x: 560, y: 340, w: 800, h: 400 } },
  },
  checkin: {
    name: '打卡卡片', from: '/card-style', w: 800, h: 400, ratio: '2 / 1', files: ['night.png', 'paper.jpg', 'paw.png'],
    samples: [['new', '打卡成功 +1'], ['rep', '今天已打過'], ['full', '剛好集滿']],
    whole: [V('cardBg', 'color', '背景'), pct('cardAlpha', '背景不透明度'), V('bgImg', 'image', '背景圖', { none: '不用' }), size('radius', '圓角', 0, 48), V('font', 'font', '字型'), V('anim', 'select', '進場動畫', { opts: ANIMS })],
    parts: [
      { id: 'avatar', label: '頭像', icon: 'pi-user', nudge: true, size: 'avatarSize', show: 'avatarOn', vars: [V('avatarOn', 'toggle', '顯示'), size('avatarSize', '大小', 24, 96)] },
      { id: 'title', label: '標題', icon: 'pi-pencil', nudge: true, size: 'titleSize', vars: [V('titleColor', 'color', '顏色'), size('titleSize', '字級', 14, 48)] },
      { id: 'desc', label: '說明', icon: 'pi-align-left', nudge: true, show: 'descOn', vars: [V('descOn', 'toggle', '顯示'), V('descColor', 'color', '顏色')] },
      { id: 'stamps', label: '印章', icon: 'pi-th-large', vars: [V('stampColor', 'color', '顏色'), V('stampImg', 'image', '圖案', { none: '星星' }), V('stampShape', 'select', '形狀', { opts: [['circle', '圓形'], ['square', '方形']] })] },
      { id: 'plus', label: '+1 標記', icon: 'pi-plus', nudge: true, vars: [V('plusColor', 'color', '顏色')] },
    ],
    defaults: { cardBg: '#1e1b3a', cardAlpha: 100, bgImg: '', radius: 16, font: 'noto', anim: 'slide', avatarOn: true, avatarSize: 48, titleColor: '#ffffff', titleSize: 22, descOn: true, descColor: '#cbd5e1', stampColor: '#d8b7ff', stampImg: '', stampShape: 'circle', plusColor: '#d8b7ff' },
  },
}

export const TEMPLATES: Record<string, Entry> = {
  'chat:default': { name: '預設', builtin: true },
  'chat:compact': { name: '精簡單行', builtin: true, v: { msgAlpha: 0, gap: 0, nameSize: 18, textSize: 18, stroke: 'stroke' } },
  'chat:bubble': { name: '泡泡', builtin: true, v: { msgBg: '#ffffff', msgAlpha: 90, radius: 14, textColor: '#1a1a2a' } },
  'chat:big': { name: '大泡泡（直播用）', v: { msgBg: '#fdf4ff', msgAlpha: 92, radius: 18, textColor: '#1a1a2a', nameTwitch: false, nameColor: '#4c1d95', nameSize: 26, textSize: 26, avatarOn: true, evBg: '#fdf4ff', evAlpha: 80, evColor: '#4c1d95' } },
  'chat:neon': { name: '霓虹', errors: true, v: { msgAlpha: 0, textColor: '#e0f2fe', stroke: 'shadow' } },
  'alerts:default': { name: '預設', builtin: true },
  'alerts:banner': { name: '橫幅', builtin: true, v: { layout: 'row', radius: 0, anim: 'slide', titleSize: 48, iconSize: 54, msgOn: false }, pos: { card: { x: 0, y: 0, w: 1920, h: 160 } } },
  'alerts:text': { name: '純文字', builtin: true, v: { cardAlpha: 0, iconOn: false, stroke: 'stroke' } },
  'alerts:flash': { name: '大字閃光', v: { titleColor: '#fde047', titleSize: 96, iconSize: 106, cardAlpha: 0, stroke: 'shadow' } },
  'checkin:simple': { name: '簡約', builtin: true },
  'checkin:journal': { name: '手帳', builtin: true, v: { cardBg: '#f5efe1', bgImg: 'paper.jpg', titleColor: '#3b2a1a', descColor: '#6b5a48', stampColor: '#b45309', plusColor: '#b45309', anim: 'fade' } },
  'checkin:night': { name: '夜空', v: { bgImg: 'night.png', stampColor: '#fde68a', plusColor: '#fde68a', anim: 'pop' } },
  'checkin:sakura': {
    name: '櫻花飄落', files: ['petals.png'], fonts: ['Sakura.woff2'],
    v: { cardBg: '#fde2ea', font: 'Sakura.woff2', titleColor: '#3b2a1a', descColor: '#6b5a48', stampColor: '#e11d74', plusColor: '#e11d74' },
    layers: [{ id: 'img1', type: 'image', file: 'petals.png', x: 520, y: 0, w: 280, h: 160, opacity: 80, radius: 0, visible: true }],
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
