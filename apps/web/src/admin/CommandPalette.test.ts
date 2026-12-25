// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import CommandPalette from './CommandPalette.vue'
import { navOpened } from './page'
import { SOON_PAGES } from './tabs'
import { testRouter } from './testRouter'

const t = i18n.global.t
enableAutoUnmount(afterEach)

beforeEach(() => {
  // jsdom has no modal dialogs.
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
  // Nor layout.
  Element.prototype.scrollIntoView = () => {}
  document.body.innerHTML = ''
})

async function setup(hidden = new Set<string>()) {
  const router = testRouter()
  await router.push('/checkin')
  const wrapper = mount(CommandPalette, { props: { hidden }, global: { plugins: [router, i18n] }, attachTo: document.body })
  const dialog = wrapper.get<HTMLDialogElement>('dialog').element
  const input = wrapper.get('input')
  return { wrapper, router, dialog, input, names: () => wrapper.findAll('[role="option"]').map((o) => o.findAll('span')[0]!.text()) }
}
const ctrlK = (init: KeyboardEventInit = {}) => {
  const event = new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true, cancelable: true, ...init })
  document.activeElement!.dispatchEvent(event)
  return event
}

describe('CommandPalette', () => {
  it('lists pages by name first, then by where they are; none not built or turned off', async () => {
    const { wrapper, input, names } = await setup(new Set(['/checkin-rules']))
    ctrlK()
    await flushPromises()
    expect(names()).toContain(t('settings.title'))
    expect(names()).not.toContain(t('pages.checkinRules.name'))
    for (const p of SOON_PAGES) expect(names()).not.toContain(t(p.label))

    // 聊天紀錄 has it in its name; the commands page only sits in that group.
    await input.setValue(t('nav.groups.chat'))
    const all = names()
    expect(all.indexOf(t('pages.chatLog.name'))).toBeLessThan(all.indexOf(t('pages.commands.name')))
    expect(wrapper.findAll('[role="option"]')[all.indexOf(t('pages.commands.name'))]!.get('.crumb').text()).toBe(
      `${t('nav.groups.chat')} › ${t('nav.categories.bot')}`,
    )

    const status = wrapper.get('[role="status"]')
    expect(status.text()).toBe('')
    await input.setValue('zzz')
    expect(status.text()).toBe(t('shownList.none'))
  })

  it('opens the page picked with the arrows and Enter, but not while an IME picks a character', async () => {
    const { router, dialog, input, names } = await setup()
    const push = vi.spyOn(router, 'push')
    ctrlK()
    await input.setValue(t('nav.categories.points'))
    expect(names().length).toBeGreaterThan(1)
    await input.trigger('keydown', { key: 'ArrowDown' })
    await input.trigger('keydown', { key: 'Enter', isComposing: true })
    await input.trigger('keydown', { key: 'Escape', isComposing: true })
    expect(dialog.open).toBe(true)
    await input.trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(dialog.open).toBe(false)
    expect(push).toHaveBeenCalledOnce()
    // FullPage then leaves the focus where it is, or puts it on the page's tab.
    expect(navOpened.path).toBe(push.mock.calls[0]![0])
  })

  it('Ctrl+K closes it again; closed without a page, the focus goes back', async () => {
    const field = document.body.appendChild(document.createElement('input'))
    const { dialog, input } = await setup()
    field.focus()
    expect(ctrlK().defaultPrevented).toBe(true)
    await flushPromises()
    expect(document.activeElement).toBe(input.element)
    ctrlK()
    await flushPromises()
    expect(dialog.open).toBe(false)
    expect(document.activeElement).toBe(field)
  })

  it('stays shut over another dialog, which may be recording keys, and while an IME is composing', async () => {
    const { dialog } = await setup()
    const other = document.body.appendChild(document.createElement('dialog'))
    other.showModal()
    // Left to that dialog.
    expect(ctrlK().defaultPrevented).toBe(false)
    expect(dialog.open).toBe(false)
    other.close()
    ctrlK({ isComposing: true })
    ctrlK({ shiftKey: true })
    expect(dialog.open).toBe(false)
  })

  it('says so when home opens with the focus lost: the button used was on the old page', async () => {
    const { wrapper, router, input } = await setup()
    const old = document.body.appendChild(document.createElement('button'))
    old.focus()
    ctrlK()
    await input.setValue(t('nav.groups.home'))
    router.afterEach(() => old.remove())
    await input.trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(wrapper.emitted('home')).toHaveLength(1)

    const kept = document.body.appendChild(document.createElement('button'))
    await router.push('/checkin')
    kept.focus()
    ctrlK()
    await input.setValue(t('nav.groups.home'))
    await input.trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(document.activeElement).toBe(kept)
    expect(wrapper.emitted('home')).toHaveLength(1)
  })
})
