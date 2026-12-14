import { beforeEach, expect, it, vi } from 'vitest'

const { client } = vi.hoisted(() => ({ client: { POST: vi.fn(async () => ({})), GET: vi.fn() } }))
vi.mock('./api', () => ({
  api: (p: Promise<unknown>) => p,
  client,
  ApiError: class extends Error {
    constructor(public code: string) {
      super(code)
    }
  },
}))

import { CARD_IMAGE_MAX_BYTES, CARD_PACK_MAX_BYTES, importCardImage, uploadCardPack } from './cardStyle'
import { IMAGE_SIZES_MAX_BYTES, makeSizes } from './imageSizes'
import { MEDIA_MAX_BYTES, importMedia } from './media'
import { MUSIC_MAX_BYTES, importMusic } from './music'
import { SCRIPT_MAX_BYTES, runScript } from './rehearsal'
import { SOUND_MAX_BYTES, importSound } from './sounds'

beforeEach(() => client.POST.mockClear())

const sized = (bytes: number) => {
  const file = new File([], 'f.bin')
  Object.defineProperty(file, 'size', { value: bytes })
  return file
}

it.each([
  ['card image', CARD_IMAGE_MAX_BYTES, importCardImage, 'checkin.image_too_large'],
  ['card pack', CARD_PACK_MAX_BYTES, uploadCardPack, 'card_pack.too_large'],
  ['media', MEDIA_MAX_BYTES, importMedia, 'media.too_large'],
  ['sound', SOUND_MAX_BYTES, importSound, 'sound.too_large'],
  ['music', MUSIC_MAX_BYTES, importMusic, 'music.too_large'],
  ['image sizes', IMAGE_SIZES_MAX_BYTES, (f: File) => makeSizes(f, 'badge' as never, 'pad' as never), 'image_sizes.too_large'],
] as const)('%s: sends a file of exactly the limit, refuses one byte more unsent', async (_, max, upload, code) => {
  await upload(sized(max))
  expect(client.POST).toHaveBeenCalledTimes(1)

  await expect(upload(sized(max + 1))).rejects.toMatchObject({ code })
  expect(client.POST).toHaveBeenCalledTimes(1)
})

it('rehearsal: counts a script in UTF-8 bytes, not characters', async () => {
  // 字 is 3 bytes: 87381 of them and one ASCII byte are exactly 256 KiB.
  const exact = '字'.repeat((SCRIPT_MAX_BYTES - 1) / 3) + 'a'
  await runScript(exact, 1 as never, 'x')
  expect(client.POST).toHaveBeenCalledTimes(1)

  await expect(runScript(`${exact}a`, 1 as never, 'x')).rejects.toMatchObject({ code: 'rehearsal.too_large' })
  // Far fewer characters than bytes, still refused.
  await expect(runScript('字'.repeat(87382), 1 as never, 'x')).rejects.toMatchObject({ code: 'rehearsal.too_large' })
  expect(client.POST).toHaveBeenCalledTimes(1)
})
