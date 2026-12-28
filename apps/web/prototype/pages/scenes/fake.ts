// OBS as the single-file prototype drew it: scenes and their items, audio inputs, source settings and the overlays'
// browser sources. Memory only.
import type { components } from '../../../src/api/schema'
import { Fail, type Handlers } from '../../contract'
import { publish } from '../../world'
import { at, grow, name } from '../../many'

type Schemas = components['schemas']
type Transform = Schemas['ItemTransform']

interface Item {
  id: number
  source: string
  kind: string
  enabled: boolean
  locked: boolean
  x: number
  y: number
  w: number
  h: number
  align: Schemas['Align']
  transform: Transform
  children?: Item[]
}
// [name, kind, shown, locked, x, y, w, h], or [name, 'group', shown, locked, items]
type Row = [string, string, boolean, boolean, ...unknown[]]

const BROWSER = 'browser_source'
const TEXT = 'text_gdiplus_v3'
const IMAGE = 'image_source'
const SPOUT = 'Spout2 擷取'

const BASE: Row[] = [
  ['特效 Overlay', BROWSER, true, true, 0, 0, 1920, 1080],
  ['點歌清單', BROWSER, true, false, 1480, 720, 400, 280],
  ['打卡 Overlay', BROWSER, true, false, 60, 700, 600, 200],
  ['打卡 Overlay 2', BROWSER, true, false, 60, 700, 600, 200],
  ['警語 Overlay', BROWSER, true, true, 0, 0, 1920, 1080],
  ['聊天室 Overlay', BROWSER, true, true, 1480, 80, 400, 620],
  ['目標進度條', BROWSER, true, false, 560, 24, 800, 56],
  ['訂閱倒數', BROWSER, true, false, 1500, 24, 360, 48],
  ['左側資訊', 'group', true, false, [
    ['計數器', BROWSER, true, false, 40, 40, 320, 90],
    ['背景音樂資訊', BROWSER, true, false, 40, 150, 420, 80],
    ['最新訂閱', TEXT, true, false, 40, 250, 420, 48],
    ['最新贊助', TEXT, true, false, 40, 310, 420, 48],
  ]],
  ['打卡排行', BROWSER, false, false, 40, 380, 420, 300],
  ['表情特效', BROWSER, true, false, 0, 0, 1920, 1080],
  ['虛擬形象', SPOUT, true, false, 1360, 560, 560, 520],
  ['攝影機組', 'group', true, false, [
    ['攝影機', 'dshow_input', true, false, 40, 760, 480, 270],
    ['攝影機邊框', IMAGE, true, false, 30, 750, 500, 290],
  ]],
  ['贊助跑馬燈', TEXT, false, false, 0, 1020, 1920, 60],
  ['休息中卡片', BROWSER, false, false, 560, 300, 800, 480],
  ['遊戲音訊', 'wasapi_process_output_capture', true, true, 0, 0, 0, 0],
  ['遊戲擷取', 'game_capture', true, true, 0, 0, 1920, 1080],
  ['畫面框', IMAGE, true, true, 0, 0, 1920, 1080],
  ['背景', IMAGE, true, true, 0, 0, 1920, 1080],
]

const SCENES = ['開場', '遊戲畫面', '遊戲畫面（小窗）', '聊天', '唱歌', '唱歌（無鏡頭）', '畫畫', '合作連線', '比賽畫面', '休息中', '技術問題', '結尾', '結尾名單', '測試用']
SCENES.push(...grow<string>([], 100, (i) => name(i + 30)))
BASE.push(...grow<Row>([], 200, (i) => [name(i), at([BROWSER, TEXT, IMAGE], i), i % 3 > 0, i % 5 === 0, 40 + i * 20, 40 + i * 15, 320, 120]))
const flat = () => ({ rotation: 0, flip_h: false, flip_v: false, crop: { top: 0, right: 0, bottom: 0, left: 0 }, bounds: 'none' }) satisfies Transform

let nextId = 0
const make = ([source, kind, enabled, locked, x, y, w, h]: Row): Item => ({
  id: ++nextId,
  source,
  kind,
  enabled,
  locked,
  x: kind === 'group' ? 0 : (x as number),
  y: (y as number) ?? 0,
  w: (w as number) ?? 0,
  h: (h as number) ?? 0,
  align: 'top_left',
  transform: flat(),
  children: kind === 'group' ? (x as Row[]).map(make) : undefined,
})
const scenes = new Map(SCENES.map((name) => [name, BASE.map(make)]))

const obs = { live: '遊戲畫面', preview: '聊天', studio: false, transition: '淡入淡出 300 ms' }

const SOUNDING = (name: string, list: string[]) => ({ name, global: false, scenes: list })
// `kind` is the prototype's own: OBS names no kind for a global device, nor for a source no scene item shows.
const inputs: (Schemas['Input'] & { kind?: string })[] = [
  { name: '麥克風', kind: '麥克風', global: true, scenes: SCENES, volumeDb: -3, muted: false, monitor: 'off' },
  { name: '桌面音訊', kind: '桌面音訊', global: true, scenes: SCENES, volumeDb: -12, muted: false, monitor: 'off' },
  { ...SOUNDING('遊戲音訊', ['遊戲畫面', '遊戲畫面（小窗）', '比賽畫面', '測試用']), volumeDb: -18, muted: false, monitor: 'off' },
  { ...SOUNDING('背景音樂', ['開場', '聊天', '畫畫', '休息中', '技術問題', '結尾', '結尾名單']), volumeDb: -22, muted: false, monitor: 'off', kind: '瀏覽器' },
  { ...SOUNDING('特效 Overlay', SCENES), volumeDb: -6, muted: false, monitor: 'monitor_and_output' },
  { ...SOUNDING('音效', SCENES), kind: '瀏覽器', volumeDb: -8, muted: false, monitor: 'monitor_and_output' },
  { ...SOUNDING('Discord', ['合作連線', '比賽畫面']), kind: '應用程式音訊', volumeDb: -10, muted: true, monitor: 'monitor_only' },
]
inputs.push(...grow<(typeof inputs)[number]>([], 100, (i) => ({ ...SOUNDING(name(i + 8), SCENES), kind: '應用程式音訊', volumeDb: -6 - i, muted: i % 4 === 1, monitor: 'off' })))
const LEVELS = [-14, -16, -10, -8, -30, -40, -18]

const itemOf = (i: Item): Schemas['SceneItem'] => ({
  id: i.id,
  source: i.source,
  kind: i.kind,
  enabled: i.enabled,
  locked: i.locked,
  ...(i.children ? { children: i.children.map(itemOf) } : {}),
})
const state = (): Schemas['StreamingState'] => ({
  scene: obs.live,
  preview: obs.studio ? obs.preview : null,
  studioMode: obs.studio,
  transition: obs.transition,
  transitions: ['淡入淡出 300 ms', '切換', '滑動 500 ms'],
  streaming: true,
  recording: true,
  scenes: [...scenes].map(([name, items]) => ({ name, items: items.map(itemOf) })),
  inputs: inputs.map((i) => ({ ...i })),
})
const changed = () => publish('obs.state', state())

/** The item with this ID, the list it is in and the group around it. IDs are unique across all scenes. */
function find(id: number) {
  for (const list of scenes.values()) {
    for (const item of list) {
      if (item.id === id) return { item, list, parent: undefined as Item | undefined, top: list }
      const child = item.children?.find((c) => c.id === id)
      if (child) return { item: child, list: item.children!, parent: item as Item | undefined, top: list }
    }
  }
}
/** A group's box is the box around its items that have a size. */
function box(i: Item) {
  if (!i.children) return { x: i.x, y: i.y, width: i.w, height: i.h }
  const sized = i.children.filter((c) => c.w)
  if (!sized.length) return { x: 0, y: 0, width: 0, height: 0 }
  const x = Math.min(...sized.map((c) => c.x))
  const y = Math.min(...sized.map((c) => c.y))
  return { x, y, width: Math.max(...sized.map((c) => c.x + c.w)) - x, height: Math.max(...sized.map((c) => c.y + c.h)) - y }
}
/** How far the align point is from the box's left and top, as a share of its size. */
const share = (a: Schemas['Align']) => [
  a.endsWith('left') ? 0 : a.endsWith('right') ? 1 : 0.5,
  a.startsWith('top') ? 0 : a.startsWith('bottom') ? 1 : 0.5,
]
/** Where OBS says the item is: its align point (boxes are kept by their top left here). */
function placement(i: Item): Schemas['Placement'] & Schemas['ItemSize'] {
  const { x, y, width, height } = box(i)
  const [sx, sy] = share(i.align)
  return { x: x + sx * width, y: y + sy * height, align: i.align, width, height }
}
/** Moving or resizing a group moves or scales what is in it. */
function setBox(i: Item, next: { x: number; y: number; width: number; height: number }) {
  if (!i.children) return void Object.assign(i, { x: next.x, y: next.y, w: next.width, h: next.height })
  const now = box(i)
  if (!now.width) return
  const sx = next.width / now.width
  const sy = next.height / now.height
  for (const c of i.children.filter((c) => c.w)) {
    Object.assign(c, {
      x: Math.round(next.x + (c.x - now.x) * sx),
      y: Math.round(next.y + (c.y - now.y) * sy),
      w: Math.max(1, Math.round(c.w * sx)),
      h: Math.max(1, Math.round(c.h * sy)),
    })
  }
}

function updateItem(body: Schemas['ItemBody']) {
  const found = find(body.item)
  if (!found) return new Fail('obs.not_found', 404)
  const { item, list } = found
  if (body.enabled !== undefined && body.enabled !== null) item.enabled = body.enabled
  if (body.locked !== undefined && body.locked !== null) item.locked = body.locked
  if (body.placement || body.size) {
    // The align point stays where it is while the size changes.
    const { x, y, align, width, height } = { ...placement(item), ...body.placement, ...body.size }
    const [sx, sy] = share(align)
    item.align = align
    setBox(item, { x: x - sx * width, y: y - sy * height, width, height })
  }
  if (body.transform) Object.assign(item.transform, Object.fromEntries(Object.entries(body.transform).filter(([, v]) => v !== null)))
  if (body.position !== undefined && body.position !== null) {
    list.splice(list.indexOf(item), 1)
    list.splice(body.position, 0, item)
  }
  changed()
}

// ---- source settings ----
const OV = (path: string) => `http://127.0.0.1:47800/overlay/${path}/`
const browser = (path: string, width: number, height: number, css = '', shutdown = false) =>
  ({ family: 'browser', fields: { url: OV(path), width, height, css, shutdown } }) as const
const text = (value: string, face: string, size: number, color: number) =>
  ({ family: 'text', fields: { text: value, font: { face, size }, color } }) as const
const image = (file: string) => ({ family: 'image', fields: { file } }) as const

const SOURCES: Record<string, { family: Schemas['SourceFamily']; fields: Record<string, unknown> }> = {
  '特效 Overlay': browser('alerts', 1920, 1080, 'body { background: transparent; }'),
  '點歌清單': browser('song', 400, 280),
  '打卡 Overlay': browser('checkin', 600, 200),
  '打卡 Overlay 2': browser('checkin', 600, 200),
  '警語 Overlay': browser('warning', 1920, 1080, '', true),
  '聊天室 Overlay': browser('chat', 400, 620, '.msg { font-size: 22px; }'),
  '目標進度條': browser('goal', 800, 56),
  '訂閱倒數': browser('marathon', 360, 48),
  '計數器': browser('counter', 320, 90),
  '背景音樂資訊': browser('bgm', 420, 80),
  '打卡排行': browser('leaderboard', 420, 300, '', true),
  '表情特效': browser('emotes', 1920, 1080),
  '休息中卡片': browser('brb', 800, 480, '', true),
  '最新訂閱': text('最新訂閱：小魚', 'Noto Sans TC', 36, 0xffffff),
  '最新贊助': text('最新贊助：阿萌 $100', 'Noto Sans TC', 36, 0x66d1ff),
  '贊助跑馬燈': text('感謝 阿萌、小魚、橘子 的贊助！', 'jf open 粉圓', 40, 0xffffff),
  '攝影機': { family: 'video_capture', fields: { video_device_id: 'Logitech C920', resolution: '1920 × 1080 · 30 fps' } },
  '攝影機邊框': image('D:/Stream/frames/cam-frame.png'),
  '畫面框': image('D:/Stream/frames/game-frame.png'),
  '背景': image('D:/Stream/bg/night-city.png'),
  '遊戲音訊': { family: 'app_audio', fields: { window: 'game.exe' } },
  '遊戲擷取': { family: 'game', fields: { capture_mode: 'window', window: '[game.exe]: My Game' } },
  '虛擬形象': { family: 'other', fields: { spout_sender: 'VSeeFace', alpha_mode: 'premultiplied', composite_mode: 'default' } },
}
const named = (...names: string[]) => names.map((name) => ({ name, value: name as unknown as Record<string, never> }))
const OPTIONS: Record<string, Schemas['SourceOption'][]> = {
  'video_capture/video_device_id': named('Logitech C920', 'Elgato Facecam', 'OBS Virtual Camera'),
  'video_capture/resolution': named('1920 × 1080 · 30 fps', '1280 × 720 · 60 fps', '640 × 480 · 30 fps'),
  'app_audio/window': named('game.exe', 'Spotify.exe', 'Discord.exe', 'chrome.exe'),
  'game/window': named('[game.exe]: My Game', '[Minecraft.exe]: Minecraft', '[chrome.exe]: YouTube'),
  'game/capture_mode': [
    ['任何全螢幕程式', 'any_fullscreen'],
    ['指定視窗', 'window'],
    ['按快速鍵抓前景視窗', 'hotkey'],
  ].map(([name, value]) => ({ name, value: value as unknown as Record<string, never> })),
}

// ---- the overlays' browser sources (OBS 來源) ----
interface Placed {
  name: string
  overlay: string
  scenes: string[]
}
const most = ['遊戲畫面', '遊戲畫面（小窗）', '聊天', '唱歌', '唱歌（無鏡頭）', '畫畫', '合作連線']
const placed: Placed[] = [
  { name: '聊天室 Overlay', overlay: '/overlay/chat/', scenes: ['遊戲畫面', '遊戲畫面（小窗）', '聊天', '唱歌', '畫畫'] },
  { name: '特效 Overlay', overlay: '/overlay/alerts/', scenes: [...most] },
  { name: '打卡 Overlay', overlay: '/overlay/checkin/', scenes: ['遊戲畫面', '聊天'] },
  { name: '打卡 Overlay 2', overlay: '/overlay/checkin/', scenes: ['遊戲畫面'] },
  { name: '背景音樂', overlay: '/overlay/bgm/', scenes: ['聊天', '休息中'] },
  { name: '休息卡片', overlay: '/overlay/break/', scenes: ['開場', '休息中', '技術問題'] },
  { name: '警語 Overlay', overlay: '/overlay/warnings/', scenes: [...most, '比賽畫面'] },
  { name: '排行榜', overlay: '/overlay/leaderboard/?board=bits&period=stream', scenes: ['遊戲畫面', '聊天'] },
]

placed.push(...grow<Placed>([], 100, (i) => ({ name: name(i), overlay: at(placed, i).overlay, scenes: SCENES.slice(i % 20, (i % 20) + 6) })))

let metering = false

export function snapshot() {
  // The mixer asks for levels over its own socket; every open socket gets them, others ignore the type.
  if (!metering) {
    metering = true
    // Like the Host, outside the event sequence: seq 0.
    setInterval(
      () => publish('obs.meters', inputs.map((i, n) => ({ name: i.name, peakDb: LEVELS[n % LEVELS.length] })) satisfies Schemas['InputMeter'][], { seq: 0 }),
      500,
    )
  }
  return { 'obs.state': [{ payload: state() }] }
}

let mic: string | null = '麥克風'

export default {
  '/api/admin/obs/scene': {
    put: (_, body) => {
      obs.live = body.scene
      changed()
    },
  },
  '/api/admin/obs/preview': {
    put: (_, body) => {
      obs.preview = body.scene
      changed()
    },
  },
  '/api/admin/obs/studio': {
    put: (_, body) => {
      obs.studio = body.enabled
      if (obs.studio && obs.preview === obs.live) obs.preview = SCENES.find((n) => n !== obs.live)!
      changed()
    },
  },
  '/api/admin/obs/transition': {
    post: (_, body) => {
      obs.transition = body.transition ?? obs.transition
      ;[obs.live, obs.preview] = [obs.preview, obs.live]
      changed()
    },
  },
  '/api/admin/obs/item': { put: (_, body) => updateItem(body) },
  '/api/admin/obs/input': {
    put: (_, body) => {
      const input = inputs.find((i) => i.name === body.input)
      if (!input) return new Fail('obs.not_found', 404)
      if (body.volume_db !== undefined && body.volume_db !== null) input.volumeDb = body.volume_db
      if (body.muted !== undefined && body.muted !== null) input.muted = body.muted
      if (body.monitor) input.monitor = body.monitor
      changed()
    },
  },
  // Item IDs are unique, so one answer covers every scene and group.
  '/api/admin/obs/placements': {
    get: () => {
      const all = [...scenes.values()].flat().flatMap((i) => [i, ...(i.children ?? [])])
      return { canvas: { width: 1920, height: 1080 }, items: all.map((i) => ({ item: i.id, ...placement(i) })) }
    },
  },
  '/api/admin/obs/transform': {
    get: (_id, _body, query) => find(Number(query.get('item')))?.item.transform ?? flat(),
  },
  '/api/admin/obs/source': {
    get: (_id, _body, query) => {
      const source = SOURCES[query.get('input') ?? ''] ?? { family: 'other' as const, fields: {} }
      return { family: source.family, fields: structuredClone(source.fields) as Record<string, never>, url_hidden: false }
    },
    put: (_, body) => {
      const source = SOURCES[body.input]
      if (!source) return new Fail('obs.not_found', 404)
      Object.assign(source.fields, body.fields)
    },
  },
  '/api/admin/obs/source/options': {
    get: (_id, _body, query) =>
      OPTIONS[`${SOURCES[query.get('input') ?? '']?.family}/${query.get('property')}`] ?? [],
  },
  '/api/admin/obs/source/refresh': { post: () => undefined },
  '/api/admin/obs/sources': {
    get: () => ({
      connected: true,
      live_scene: obs.live,
      local: true,
      scenes: SCENES,
      sources: placed.filter((s) => s.scenes.length).map((s) => ({ ...s, scenes: [...s.scenes], indirect: [] })),
    }),
    post: (_, body) => {
      const shown = placed.filter((s) => s.overlay === body.overlay)
      const known = shown.find((s) => s.scenes.length) ?? shown[0]
      // Nothing is added to a scene that already holds it.
      if (shown.some((s) => s.scenes.includes(body.scene))) return
      if (known) known.scenes.push(body.scene)
      else placed.push({ name: body.name, overlay: body.overlay, scenes: [body.scene] })
    },
    // As the Host: takes the overlay out of that scene (every source showing it there); 404 when it is not there.
    delete: (_id, _body, query) => {
      const scene = query.get('scene')
      const holders = placed.filter((s) => s.overlay === query.get('overlay') && s.scenes.includes(scene ?? ''))
      if (!holders.length) return new Fail('obs.not_found', 404)
      for (const s of holders) s.scenes = s.scenes.filter((n) => n !== scene)
    },
  },
  // As the Host: one source stays (one on air, else the one in the most scenes), and takes the others' place where it was
  // not.
  '/api/admin/obs/sources/extra': {
    get: (_id, _body, query) => {
      const shown = placed.filter((s) => s.overlay === query.get('overlay') && s.scenes.length)
      const onAir = (s: (typeof shown)[number]) => Number(s.scenes.includes(obs.live))
      const kept = [...shown].sort((a, b) => onAir(b) - onAir(a) || b.scenes.length - a.scenes.length)[0]
      if (!kept) return new Fail('obs.not_found', 404)
      return { kept: kept.name, removed: shown.filter((s) => s !== kept).map((s) => s.name) }
    },
    delete: (_id, body) => {
      const named = [body.keep, ...body.remove]
      const shown = placed.filter((s) => s.overlay === body.overlay && named.includes(s.name) && s.scenes.length)
      const kept = shown.find((s) => s.name === body.keep)
      if (!kept) return new Fail('obs.not_found', 404)
      kept.scenes = SCENES.filter((name) => shown.some((s) => s.scenes.includes(name)))
      for (const s of shown) if (s !== kept) s.scenes = []
    },
  },
  '/api/admin/mixer/mic': {
    get: () => ({ input: mic }),
    put: (_, body) => {
      mic = body.input ?? null
    },
  },
} satisfies Handlers
