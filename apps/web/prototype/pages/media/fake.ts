// 影片與 GIF: the two files 兌換時播放 picks from (its rules are faked by pages/reward-playback).
import type { components } from '../../../src/api/schema'
import { Fail, type Handlers } from '../../contract'
import { at, grow, name } from '../../many'
// Made with ffmpeg's own test sources (assets/CREDITS.md).
import GIF from './sample.gif?no-inline'
import VIDEO from './sample.webm?no-inline'

type Media = components['schemas']['MediaItem']

const item = (id: string, title: string, format: string, duration_ms: number): Media => ({
  id, title, format, duration_ms, missing: false, url: format === 'gif' ? GIF : VIDEO,
})
let items = [item('cat-dance', '貓咪跳舞（cat-dance.gif）', 'gif', 5000), item('jumpscare', '驚嚇（jumpscare.webm）', 'webm', 3000)]
items = grow(items, Infinity, (i) => item(`media-${i}`, `${name(i)}.${at(['gif', 'webm', 'mp4'], i)}`, at(['gif', 'webm', 'mp4'], i), 2000 + i * 300))
let nextId = 0

export default {
  '/api/admin/screen-tools/media': {
    get: () => items,
    // The file's name does not reach the fake.
    post: () => {
      const added = item(`m${++nextId}`, `匯入的檔案 ${nextId}`, 'mp4', 4000)
      items = [...items, added]
      return added
    },
  },
  '/api/admin/screen-tools/media/{id}': {
    put: (id, body) => {
      const found = items.find((m) => m.id === id)
      if (!found) return new Fail('media.not_found', 404)
      const next = { ...found, title: body.title, duration_ms: body.duration_ms ?? found.duration_ms }
      items = items.map((m) => (m.id === id ? next : m))
      return next
    },
    delete: (id) => void (items = items.filter((m) => m.id !== id)),
  },
} satisfies Handlers
