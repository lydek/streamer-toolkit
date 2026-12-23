// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, h, nextTick, ref } from 'vue'
import { i18n } from '../i18n'
import AppDrawer from './AppDrawer.vue'
import { drawerId, focusTarget, onDrawerSubmit, settingQueue, useDrawer, useDrawerSetting } from './drawer'
import { testRouter } from './testRouter'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

const drawer = useDrawer()
let cleanups: (() => void)[] = []

function submit(fn: () => Promise<boolean>) {
  cleanups.push(onDrawerSubmit(fn))
}

beforeEach(() => {
  document.body.innerHTML = `
    <button id="opener">opener</button>
    <button data-drawer-tile="obs">obs</button>
    <button data-drawer-tile="chat">chat</button>
    <button data-drawer-arrange>arrange</button>`
})

afterEach(async () => {
  cleanups.forEach((c) => c())
  cleanups = []
  await drawer.close()
})

const byId = (id: string) => document.getElementById(id)!
const tile = (id: string) => document.querySelector<HTMLElement>(`[data-drawer-tile="${id}"]`)!

describe('focusTarget', () => {
  it('prefers the opener', () => {
    expect(focusTarget(document, 'chat', byId('opener'))).toBe(byId('opener'))
  })

  it('falls back to the tile, the first tile, then "Arrange tiles"', () => {
    const removed = document.createElement('button')
    expect(focusTarget(document, 'chat', removed)).toBe(tile('chat'))
    expect(focusTarget(document, 'chat', null)).toBe(tile('chat'))
    tile('chat').remove()
    expect(focusTarget(document, 'chat', null)).toBe(tile('obs'))
    tile('obs').setAttribute('disabled', '')
    expect(focusTarget(document, 'chat', null)).toBe(document.querySelector('[data-drawer-arrange]'))
  })

  it('counts a tile that opens in place, or the 收合 of its block, as a tile', () => {
    tile('chat').remove()
    tile('obs').remove()
    const queue = document.createElement('button')
    queue.dataset.expand = 'queue'
    document.body.prepend(queue)
    expect(focusTarget(document, 'chat', null)).toBe(queue)
  })
})

describe('useDrawer', () => {
  it('submits changed settings before closing, then returns focus to the opener', async () => {
    const seen: string[] = []
    submit(async () => (seen.push(`a:${drawer.current.value}`), true))
    submit(async () => (seen.push(`b:${drawer.current.value}`), true))
    await drawer.open('chat', byId('opener'))

    expect(await drawer.close()).toBe(true)
    expect(seen).toEqual(['a:chat', 'b:chat'])
    expect(drawer.current.value).toBeNull()
    expect(document.activeElement).toBe(byId('opener'))
  })

  it('stays open when a submit fails, after trying every submit', async () => {
    const later = vi.fn(async () => true)
    submit(async () => false)
    submit(later)
    await drawer.open('chat')

    expect(await drawer.close()).toBe(false)
    expect(later).toHaveBeenCalled()
    expect(drawer.current.value).toBe('chat')
  })

  it('submits before switching to another drawer', async () => {
    let ok = false
    submit(async () => ok)
    await drawer.open('chat')

    expect(await drawer.open('obs')).toBe(false)
    expect(drawer.current.value).toBe('chat')
    ok = true
    expect(await drawer.open('obs')).toBe(true)
    expect(drawer.current.value).toBe('obs')
  })

  it('keeps the drawer when a second close comes in while a failing one is pending', async () => {
    submit(async () => false)
    await drawer.open('chat')
    expect(await Promise.all([drawer.close(), drawer.close()])).toEqual([false, false])
    expect(drawer.current.value).toBe('chat')
  })

  it("with no drawer open, submits a full page's settings and fails when one fails", async () => {
    let ok = false
    const save = vi.fn(async () => ok)
    submit(save)

    expect(await drawer.close()).toBe(false)
    expect(save).toHaveBeenCalledTimes(1)
    ok = true
    expect(await drawer.close()).toBe(true)
    expect(drawer.current.value).toBeNull()
  })

  it('shares a pending close instead of submitting twice', async () => {
    let release!: () => void
    const save = vi.fn(() => new Promise<boolean>((r) => (release = () => r(true))))
    submit(save)
    await drawer.open('chat')

    const first = drawer.close()
    const second = drawer.close()
    await vi.waitFor(() => expect(save).toHaveBeenCalledTimes(1))
    release()
    expect(await first).toBe(true)
    expect(await second).toBe(true)
    expect(save).toHaveBeenCalledTimes(1)
  })
})

describe('useDrawerSetting', () => {
  function setting(save: (v: string) => Promise<unknown>) {
    const saved = ref('old')
    const scope = effectScope()
    const s = scope.run(() => useDrawerSetting(saved, save))!
    cleanups.push(() => scope.stop())
    return { saved, ...s }
  }

  it('saves only a changed value, once even when committed twice at once', async () => {
    const save = vi.fn(async () => {})
    const s = setting(save)
    expect(await s.commit()).toBe(true)
    expect(save).not.toHaveBeenCalled()

    s.value.value = 'new'
    const [a, b] = await Promise.all([s.commit(), s.commit()])
    expect([a, b]).toEqual([true, true])
    expect(save).toHaveBeenCalledTimes(1)
    expect(s.saved.value).toBe('new')
  })

  it('keeps a change made while the previous one is saving, and saves it too', async () => {
    let release = () => {}
    const save = vi.fn<(v: string) => Promise<void>>(() => new Promise<void>((r) => (release = r)))
    const s = setting(save)
    s.value.value = 'new'
    const first = s.commit()
    await vi.waitFor(() => expect(save).toHaveBeenCalledTimes(1))
    // Back to what was saved before, as a switch clicked twice.
    s.value.value = 'old'
    const second = s.commit()
    release()
    await first
    expect(s.value.value).toBe('old')
    await vi.waitFor(() => expect(save).toHaveBeenCalledTimes(2))
    release()
    await second
    expect(save).toHaveBeenLastCalledWith('old')
    expect(s.saved.value).toBe('old')
  })

  it('takes what the Host made of the value', async () => {
    const saved = ref('old')
    const scope = effectScope()
    const s = scope.run(() =>
      useDrawerSetting(saved, async (v) => {
        saved.value = v.trim()
      }),
    )!
    s.value.value = ' new '
    expect(await s.commit()).toBe(true)
    expect([saved.value, s.value.value]).toEqual(['new', 'new'])
    scope.stop()
  })

  it('keeps a change made while a save that fails is in flight', async () => {
    let fail = () => {}
    const s = setting(() => new Promise((_, reject) => (fail = () => reject(new Error('boom')))))
    s.value.value = 'new'
    const first = s.commit()
    await vi.waitFor(() => expect(fail.toString()).toContain('boom'))
    s.value.value = 'newer'
    fail()
    expect(await first).toBe(false)
    expect(s.value.value).toBe('newer')
  })

  it('resets to the value on its way, not to the one it replaces', async () => {
    let release = () => {}
    const save = vi.fn<(v: string) => Promise<void>>(() => new Promise<void>((r) => (release = r)))
    const s = setting(save)
    s.value.value = 'typed'
    s.reset()
    expect(s.value.value).toBe('old')

    s.value.value = 'new'
    const first = s.commit()
    await vi.waitFor(() => expect(save).toHaveBeenCalledTimes(1))
    s.value.value = 'newer'
    s.reset()
    expect(s.value.value).toBe('new')
    // The field going away commits once more: nothing is left to send.
    const second = s.commit()
    release()
    expect(await Promise.all([first, second])).toEqual([true, true])
    expect(save).toHaveBeenCalledTimes(1)
    expect(s.saved.value).toBe('new')
  })

  it('restores the saved value and shows the error when the save fails', async () => {
    const s = setting(async () => {
      throw new Error('boom')
    })
    s.value.value = 'new'
    expect(await s.commit()).toBe(false)
    expect(s.value.value).toBe('old')
    expect(drawer.error.value).toContain('boom')
  })

  it('keeps the drawer open when a blur commit failed just before ✕', async () => {
    const s = setting(async () => {
      throw new Error('boom')
    })
    await drawer.open('chat')
    s.value.value = 'new'
    void s.commit() // blur on the way to the close button; nobody awaits it

    expect(await drawer.close()).toBe(false)
    expect(drawer.current.value).toBe('chat')
    expect(drawer.error.value).toContain('boom')
    expect(await drawer.close()).toBe(true) // the user saw the error and closes again
  })

  it("keeps one setting's error when another one saves", async () => {
    const failing = setting(async () => {
      throw new Error('boom')
    })
    const fine = setting(async () => {})
    failing.value.value = 'new'
    await failing.commit()
    fine.value.value = 'new'
    await fine.commit()
    expect(drawer.error.value).toContain('boom')
  })

  it('builds the next PUT after the previous one saved when settings share a queue', async () => {
    // One PUT carries both fields, so the second save must see the first one's saved value.
    const title = ref('old')
    const end = ref('old')
    const sent: string[][] = []
    let release = () => {}
    const put = async (patch: { title?: string; end?: string }) => {
      sent.push([patch.title ?? title.value, patch.end ?? end.value])
      if (sent.length === 1) await new Promise<void>((r) => (release = r))
    }
    const scope = effectScope()
    const [a, b] = scope.run(() => {
      const queue = settingQueue()
      return [
        useDrawerSetting(title, (v) => put({ title: v }), queue),
        useDrawerSetting(end, (v) => put({ end: v }), queue),
      ]
    })!
    cleanups.push(() => scope.stop())
    a.value.value = 'new title'
    const first = a.commit()
    b.value.value = 'new end'
    const second = b.commit()
    await nextTick()
    release()
    expect(await Promise.all([first, second])).toEqual([true, true])
    expect(sent).toEqual([
      ['new title', 'old'],
      ['new title', 'new end'],
    ])
  })
})

describe('AppDrawer (side by side)', () => {
  beforeEach(() => {
    vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  })

  it('focuses its close button on open and closes on Esc back to the opener', async () => {
    const wrapper = mount(AppDrawer, {
      props: { id: 'chat', title: 'Chat' },
      slots: { now: () => h('p', 'now') },
      global: { plugins: [testRouter(), i18n, OpenVue] },
      attachTo: document.body,
    })
    const aside = wrapper.get('aside').element as HTMLElement
    expect(aside.hidden).toBe(true)

    await drawer.open('chat', byId('opener'))
    await nextTick()
    expect(aside.hidden).toBe(false)
    expect(aside.querySelector(`#${drawerId('chat')}`), 'aria-controls target').not.toBeNull()
    expect(document.activeElement).toBe(aside.querySelector('[data-drawer-close]'))

    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    await vi.waitFor(() => expect(drawer.current.value).toBeNull())
    expect(document.activeElement).toBe(byId('opener'))
    wrapper.unmount()
  })
})
