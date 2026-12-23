// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest'
import { effectScope, nextTick, ref, watch } from 'vue'
import type { RouteLocationNormalized } from 'vue-router'
import { focusReturnTarget, keepFocus, keepFocusWhile, nextRow, openerSelector, rememberOpener } from './page'

const route = (path: string) => ({ path, matched: [{}] }) as unknown as RouteLocationNormalized
const home = route('/')
const settings = route('/settings')

function homeDom(tiles: boolean) {
  document.body.innerHTML = `
    <button data-page-opener="settings">⚙</button>
    ${tiles ? '<button data-drawer-tile="obs">obs</button><button data-drawer-tile="chat">chat</button>' : ''}
    <button data-drawer-arrange>arrange</button>`
}
const q = (selector: string) => document.querySelector<HTMLElement>(selector)!

afterEach(() => (document.body.innerHTML = ''))

describe('openerSelector', () => {
  it('finds tiles, page openers and "Arrange tiles" again', () => {
    homeDom(true)
    expect(openerSelector(q('[data-drawer-tile="chat"]'))).toBe('[data-drawer-tile="chat"]')
    expect(openerSelector(q('[data-page-opener]'))).toBe('[data-page-opener="settings"]')
    expect(openerSelector(q('[data-drawer-arrange]'))).toBe('[data-drawer-arrange=""]')
    expect(openerSelector(document.body)).toBeNull()
    expect(openerSelector(null)).toBeNull()
  })

  it('escapes quotes in attribute values', () => {
    const el = document.createElement('button')
    el.setAttribute('data-drawer-tile', 'a"b')
    document.body.append(el)
    expect(document.querySelector(openerSelector(el)!)).toBe(el)
  })
})

describe('returning to home', () => {
  // Home re-renders after the page, so every check builds a fresh DOM before focusReturnTarget.
  it('focuses the re-rendered opener', async () => {
    homeDom(true)
    rememberOpener(settings, home, q('[data-page-opener]'))
    homeDom(true)
    await focusReturnTarget()
    expect(document.activeElement).toBe(q('[data-page-opener]'))
  })

  it("prefers ⚙ beside an open drawer over the tile the drawer's close focused", async () => {
    homeDom(true)
    const cog = q('[data-page-opener]')
    q('[data-drawer-tile="chat"]').focus()
    rememberOpener(settings, home, cog)
    homeDom(true)
    await focusReturnTarget()
    expect(document.activeElement).toBe(q('[data-page-opener]'))
  })

  it('takes the tile for a drawer\'s "Open full page" link', async () => {
    homeDom(true)
    const link = document.createElement('a')
    q('[data-drawer-tile="chat"]').focus() // closing the drawer focused its tile
    rememberOpener(settings, home, link)
    homeDom(true)
    await focusReturnTarget()
    expect(document.activeElement).toBe(q('[data-drawer-tile="chat"]'))
  })

  it('falls back to the first tile, then "Arrange tiles"', async () => {
    homeDom(false)
    rememberOpener(settings, home, q('[data-drawer-arrange]'))
    homeDom(true) // a module was turned on, so "Arrange tiles" is gone
    q('[data-drawer-arrange]').remove()
    await focusReturnTarget()
    expect(document.activeElement).toBe(q('[data-drawer-tile="obs"]'))

    homeDom(false)
    rememberOpener(settings, home, null)
    homeDom(false)
    await focusReturnTarget()
    expect(document.activeElement).toBe(q('[data-drawer-arrange]'))
  })

  it('moves focus only when home was left for a page', async () => {
    homeDom(true)
    rememberOpener(home, settings, q('[data-page-opener]')) // page to home
    rememberOpener(home, { path: '/', matched: [] } as unknown as RouteLocationNormalized, null) // app start
    await focusReturnTarget()
    expect(document.activeElement).toBe(document.body)
  })
})

describe('keepFocus', () => {
  afterEach(() => (document.body.innerHTML = ''))

  it('moves focus on only when the focused control went away', async () => {
    document.body.innerHTML = '<button id="gone">x</button><button id="kept">y</button><input id="target">'
    const target = () => document.getElementById('target')
    document.getElementById('kept')!.focus()
    await keepFocus(target)
    expect(document.activeElement?.id).toBe('kept')

    document.getElementById('gone')!.focus()
    document.getElementById('gone')!.remove()
    await keepFocus(target)
    expect(document.activeElement?.id).toBe('target')
  })

  it('moves focus on from a control that is greyed but still there', async () => {
    document.body.innerHTML = '<button id="greyed">x</button><input id="target">'
    const greyed = document.getElementById('greyed') as HTMLButtonElement
    greyed.focus()
    greyed.disabled = true
    expect(document.activeElement).toBe(greyed)
    await keepFocus(() => document.getElementById('target'))
    expect(document.activeElement?.id).toBe('target')
  })
})

describe('keepFocusWhile', () => {
  it('gives a control its focus back once its change is over, unless the focus moved on', async () => {
    homeDom(true)
    const busy = ref(false)
    const scope = effectScope()
    scope.run(() => keepFocusWhile(() => busy.value))
    const control = q('[data-drawer-tile="obs"]')
    const run = async (meanwhile?: HTMLElement) => {
      control.focus()
      busy.value = true
      await nextTick()
      // jsdom keeps the focus on a disabled control; a browser drops it.
      control.blur()
      meanwhile?.focus()
      busy.value = false
      await nextTick()
      await nextTick()
    }

    await run()
    expect(document.activeElement).toBe(control)
    await run(q('[data-drawer-arrange]'))
    expect(document.activeElement).toBe(q('[data-drawer-arrange]'))
    scope.stop()
  })

  it('finds a control drawn anew by its name, where it was', async () => {
    const row = '<li><input role="switch" aria-label="開場"></li>'
    document.body.innerHTML = `<input aria-label="開場" id="elsewhere"><section><ul>${row}</ul></section>`
    const busy = ref(false)
    const scope = effectScope()
    scope.run(() => keepFocusWhile(() => busy.value))
    q('li input').focus()
    busy.value = true
    await nextTick()
    q('section').innerHTML = `<ul>${row}</ul>`
    busy.value = false
    await nextTick()
    await nextTick()
    expect(document.activeElement).toBe(q('li input'))
    scope.stop()
  })

  it('looks for no control drawn anew whose name others there share', async () => {
    const rows = '<li><button aria-label="加入待唱"></button></li>'.repeat(3)
    document.body.innerHTML = `<section><ul>${rows}</ul></section>`
    const busy = ref(false)
    const scope = effectScope()
    scope.run(() => keepFocusWhile(() => busy.value))
    q('li:nth-child(2) button').focus()
    busy.value = true
    await nextTick()
    q('li:nth-child(2)').remove()
    busy.value = false
    await nextTick()
    await nextTick()
    expect(document.activeElement).toBe(document.body)
    scope.stop()
  })

  it('keeps where a control was when another change starts at once', async () => {
    const row = '<li><input role="switch" aria-label="開場"></li>'
    document.body.innerHTML = `<section><ul>${row}</ul></section><button id="other">x</button>`
    const busy = ref(false)
    const scope = effectScope()
    scope.run(() => {
      keepFocusWhile(() => busy.value)
      watch(busy, (on) => {
        if (on) return
        q('#other').focus()
        busy.value = true
      })
    })
    q('li input').focus()
    busy.value = true
    await nextTick()
    q('section').innerHTML = `<ul>${row}</ul>`
    busy.value = false
    const done = nextTick()
    // Disabled for its own change, the other one drops the focus.
    void Promise.resolve().then(() => q('#other').blur())
    await done
    await nextTick()
    expect(document.activeElement).toBe(q('li input'))
    scope.stop()
  })

  it('with two changes at once, gives the focus back to the control pressed last', async () => {
    homeDom(true)
    const busy = ref(0)
    const scope = effectScope()
    scope.run(() => keepFocusWhile(() => busy.value))
    const press = async (tile: string) => {
      q(`[data-drawer-tile="${tile}"]`).focus()
      busy.value++
      await nextTick()
      q(`[data-drawer-tile="${tile}"]`).blur()
    }
    const end = async () => {
      busy.value--
      await nextTick()
      await nextTick()
    }
    await press('obs')
    await press('chat')
    await end()
    expect(document.activeElement).toBe(document.body)
    await end()
    expect(document.activeElement).toBe(q('[data-drawer-tile="chat"]'))
    scope.stop()
  })
})

describe('nextRow', () => {
  it('gives the row that took the place of the one that went, else the last, else none', () => {
    document.body.innerHTML = '<ul><li id="a"></li><li id="b"></li><li id="c"></li></ul>'
    const goes = (id: string) => {
      const next = nextRow('li', document.getElementById(id))
      document.getElementById(id)?.remove()
      return next()?.id
    }
    expect(goes('b')).toBe('c')
    expect(goes('c')).toBe('a')
    expect(goes('not there')).toBeUndefined()
    expect(goes('a')).toBeUndefined()
  })

  it('counts and looks only in the list it is given', () => {
    document.body.innerHTML = '<ul><li></li><li></li></ul><ul id="second"><li id="a"></li><li id="b"></li><li id="c"></li></ul>'
    const next = nextRow('li', q('#a'), q('#second'))
    q('#a').remove()
    expect(next()?.id).toBe('b')
  })
})
