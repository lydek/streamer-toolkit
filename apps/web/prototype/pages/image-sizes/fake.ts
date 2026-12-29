// 圖片尺寸: the Host resizes; the fake answers with sample artwork at each size, whatever picture was picked.
import type { Handlers } from '../../contract'
import { zipOf } from './zip'

// A real PNG (a star on a disc), so the single-size download saves a picture.
function art(px: number): string {
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = px
  const x = canvas.getContext('2d')
  if (!x) return ''
  x.fillStyle = '#9146ff'
  x.beginPath()
  x.arc(px / 2, px / 2, px * 0.48, 0, Math.PI * 2)
  x.fill()
  x.fillStyle = '#fff'
  x.font = `bold ${px * 0.6}px sans-serif`
  x.textAlign = 'center'
  x.textBaseline = 'middle'
  x.fillText('★', px / 2, px * 0.53)
  return canvas.toDataURL('image/png')
}

const pngBytes = (dataUrl: string) => Uint8Array.from(atob(dataUrl.slice(dataUrl.indexOf(',') + 1)), (c) => c.charCodeAt(0))

export default {
  '/api/admin/image-sizes': {
    post: (_id, _body, query) => {
      const kind = query.get('kind')
      const images = (kind === 'points' ? [112, 56, 28] : [72, 36, 18]).map((px, i) => ({
        px, data_url: art(px), bytes: [2765, 1331, 614][i]!, too_large: false,
      }))
      // The contract types the answer as JSON; with `zip` the Host sends the file.
      if (query.get('zip') === 'true') return zipOf(images.map((c) => ({ name: `${kind}-${c.px}px.png`, bytes: pngBytes(c.data_url) }))) as never
      return { images }
    },
  },
} satisfies Handlers
