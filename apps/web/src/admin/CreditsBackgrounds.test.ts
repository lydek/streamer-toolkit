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
const second = { name: '0190a1b2-0000-7000-8000-000000000002.png', url: '/media/credits/0190a1b2-0000-7000-8000-000000000002.png' }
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

  await w.get(`button[aria-label="${t('credits.removeBackground')}"]`).trigger('click')
  expect(del).not.toHaveBeenCalled()
  // Pressed twice: asked once, so no error for the one already gone.
  const confirm = w.findAll<HTMLElement>('.thumbs button').find((b) => b.text() === t('deleteButton.confirm'))!.element
  for (let i = 0; i < 2; i++) confirm.click()
  await flushPromises()
  expect(del).toHaveBeenCalledTimes(1)
  expect(del).toHaveBeenCalledWith('/api/admin/credits/backgrounds/{name}', { params: { path: { name: stored.name } } })
  expect(w.find('.thumbs').exists()).toBe(false)
})

it('leaves the picture that takes a deleted one’s place alone, and puts the keyboard on the add button', async () => {
  vi.spyOn(client, 'GET').mockResolvedValue(ok([stored, second]))
  const del = vi.spyOn(client, 'DELETE').mockResolvedValue(ok(undefined, 204))
  const w = mount(CreditsBackgrounds, { attachTo: document.body, global: { plugins: [i18n, OpenVue] } })
  await flushPromises()
  // What is first in the list is where the pointer stays.
  const press = async (at: number) => {
    w.findAll<HTMLElement>('.thumbs li')[0]!.findAll<HTMLElement>('button')[at]!.element.click()
    await flushPromises()
  }
  await press(0)
  // Enter pressed twice asks and takes it back.
  expect(document.activeElement?.textContent).toBe(t('deleteButton.cancel'))
  await press(0)
  expect(w.findAll('.thumbs img').map((i) => i.attributes('src'))).toEqual([second.url])
  expect(document.activeElement?.textContent).toBe(t('credits.addBackgrounds'))
  await press(0)
  expect(del).toHaveBeenCalledTimes(1)
  // 取消 brings the trash can back.
  await press(1)
  expect(w.findAll('.thumbs button').map((b) => b.attributes('aria-label'))).toEqual([t('credits.removeBackground')])
  expect(del).toHaveBeenCalledTimes(1)
})

it('takes the question back on Escape without closing what is around it, and sends one delete at a time', async () => {
  vi.spyOn(client, 'GET').mockResolvedValue(ok([stored]))
  let answer!: (r: never) => void
  const del = vi.spyOn(client, 'DELETE').mockReturnValue(new Promise((resolve) => (answer = resolve)) as never)
  const w = mount(CreditsBackgrounds, { attachTo: document.body, global: { plugins: [i18n, OpenVue] } })
  await flushPromises()
  const buttons = () => w.findAll<HTMLElement>('.thumbs button')
  const outside = vi.fn()
  document.addEventListener('keydown', outside)
  const escape = async () => {
    const e = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
    document.activeElement!.dispatchEvent(e)
    await flushPromises()
    return e.defaultPrevented
  }
  await buttons()[0]!.trigger('click')
  await flushPromises()
  expect(await escape()).toBe(true)
  expect(outside).not.toHaveBeenCalled()
  expect(document.activeElement).toBe(buttons()[0]!.element)
  // With nothing asked, Escape is not its own.
  expect(await escape()).toBe(false)
  expect(outside).toHaveBeenCalledTimes(1)
  document.removeEventListener('keydown', outside)

  // Asked and confirmed again while the first is on its way.
  for (let i = 0; i < 2; i++) {
    await buttons()[0]!.trigger('click')
    await buttons()[0]!.trigger('click')
  }
  expect(del).toHaveBeenCalledTimes(1)
  expect(buttons()[0]!.attributes('disabled')).toBeDefined()
  answer(refused('internal', 500))
  await flushPromises()
  // It failed: it can be tried again.
  await buttons()[0]!.trigger('click')
  await buttons()[0]!.trigger('click')
  expect(del).toHaveBeenCalledTimes(2)
})
