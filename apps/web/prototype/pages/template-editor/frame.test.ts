// @vitest-environment jsdom
import { afterEach, beforeAll, expect, it, vi } from 'vitest'

interface Played {
  id: string
  delay: number
}
let played: Played[] = []
const send = (data: object) => window.dispatchEvent(new MessageEvent('message', { data, source: window }))
const effect = (id: string, moment: string, timing: object) => ({ key: `p:${id}`, moment, query: `[data-part="${id}"]`, frames: [], timing: { delay: 0, duration: 100, ...timing } })

beforeAll(async () => {
  document.body.innerHTML = '<div id="f"></div>'
  vi.stubGlobal('matchMedia', () => ({ matches: false }))
  Object.assign(document, { fonts: new EventTarget() })
  Element.prototype.animate = function (this: HTMLElement, _frames: unknown, timing: { delay?: number }) {
    played.push({ id: this.dataset.part ?? '', delay: timing.delay ?? 0 })
    return { cancel() {}, play() {} }
  } as never
  await import('./frame.js?raw').then(({ default: code }) => new Function(code)())
})
afterEach(() => void (played = []))

it('does not wait for the effects of what is hidden or not there', () => {
  const effects = [
    effect('gone', 'enter', { delay: 5000 }),
    effect('hidden', 'enter', { delay: 5000 }),
    effect('title', 'enter', { delay: 200 }),
    effect('stamps', 'stamp', {}),
  ]
  const parts = [{ id: 'hidden', hidden: true }]
  send({ type: 'te:paint', scene: { width: 800, height: 400, html: '<b data-part="title"></b><i data-part="hidden"></i><i data-part="stamps"></i>', css: [], parts, effects, advanced: [] } })
  send({ type: 'te:replay' })
  expect(played.filter((p) => p.id === 'title')).toEqual([{ id: 'title', delay: 200 }])
  expect(played.some((p) => p.id === 'hidden')).toBe(false)
  // Lands when the title is in, not after the hidden part's five seconds.
  expect(played.find((p) => p.id === 'stamps')!.delay).toBe(300)
})
