// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import CreditsBackgrounds from './CreditsBackgrounds.vue'
import FilePick from './FilePick.vue'
import limits from '../api/limits.json'
import { mb } from '../errorLimits'

const t = i18n.global.t
const ok = (data: unknown, status = 200) => ({ data, response: new Response(null, { status }) }) as never
const refused = (code: string, status: number) => ({ error: { code }, response: new Response(null, { status }) }) as never
const stored = { name: '0190a1b2-0000-7000-8000-000000000001.png', url: '/media/credits/0190a1b2-0000-7000-8000-000000000001.png' }

enableAutoUnmount(afterEach)
afterEach(() => vi.restoreAllMocks())

it('imports pictures, says why one is refused, and removes them', async () => {
  vi.spyOn(client, 'GET').mockResolvedValue(ok([]))
  const post = vi.spyOn(client, 'POST').mockResolvedValueOnce(refused('credits.unsupported_image', 400)).mockResolvedValueOnce(ok(stored))
  const del = vi.spyOn(client, 'DELETE').mockResolvedValue(ok(undefined, 204))
  const w = mount(CreditsBackgrounds, { global: { plugins: [i18n, OpenVue] } })
  await flushPromises()
  expect(w.get('.none').text()).toBe(t('credits.noBackgrounds'))
  expect(w.text()).toContain(`${mb(limits.credits.backgroundMaxBytes)} MB`)

  const big = new File(['x'], 'big.png')
  Object.defineProperty(big, 'size', { value: 10 * 1024 * 1024 + 1 })
  const edge = new File(['x'], 'b.png')
  Object.defineProperty(edge, 'size', { value: 10 * 1024 * 1024 })
  w.findComponent(FilePick).vm.$emit('pick', [big, new File(['x'], 'a.svg'), edge])
  await flushPromises()
  expect(post).toHaveBeenCalledTimes(2)
  expect(w.findAll('[role="alert"]').map((p) => p.text())).toEqual([
    t('credits.importFailed', { file: 'big.png', reason: errorMessage('credits.image_too_large') }),
    t('credits.importFailed', { file: 'a.svg', reason: t('errors.credits.unsupported_image') }),
  ])
  expect(w.get('.thumbs img').attributes('src')).toBe(stored.url)

  // Pressed twice: asked once, so no error for the one already gone.
  const trash = w.get<HTMLElement>(`[aria-label="${t('credits.removeBackground')}"]`).element
  for (let i = 0; i < 2; i++) trash.click()
  await flushPromises()
  expect(del).toHaveBeenCalledTimes(1)
  expect(del).toHaveBeenCalledWith('/api/admin/credits/backgrounds/{name}', { params: { path: { name: stored.name } } })
  expect(w.find('.thumbs').exists()).toBe(false)
})
