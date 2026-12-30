// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it } from 'vitest'
import { defineComponent, nextTick, ref } from 'vue'
import AppDialog from './AppDialog.vue'

const Host = defineComponent({
  components: { AppDialog },
  emits: ['closed'],
  setup(_, { emit }) {
    const dlg = ref<InstanceType<typeof AppDialog>>()
    return { dlg, emit }
  },
  template: `<button id="opener" @click="dlg.open()">open</button>
    <AppDialog ref="dlg" class="sheet" aria-labelledby="t" @close="emit('closed')">
      <h2 id="t">title</h2><input id="inside" />
    </AppDialog>`,
})

beforeEach(() => {
  // jsdom has no modal dialogs; the real behavior is checked by hand (docs/dev.md).
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement, value?: string) {
    if (value !== undefined) this.returnValue = value
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
})

function setup() {
  const wrapper = mount(Host, { attachTo: document.body })
  const dialog = wrapper.get('dialog').element
  const opener = wrapper.get<HTMLButtonElement>('#opener').element
  opener.focus()
  return { wrapper, dialog, opener }
}

describe('AppDialog', () => {
  it('still gives focus back to the first opener after open() is called again while open', async () => {
    const { wrapper, dialog, opener } = setup()
    const dlg = wrapper.findComponent(AppDialog).vm as unknown as InstanceType<typeof AppDialog>
    dlg.open()
    await nextTick()
    wrapper.get<HTMLInputElement>('#inside').element.focus()
    dlg.open()
    dlg.close()
    expect(dialog.open).toBe(false)
    expect(document.activeElement).toBe(opener)
    wrapper.unmount()
  })

  it('passes attributes on and opens with an empty return value', async () => {
    const { wrapper, dialog } = setup()
    expect(dialog.getAttribute('aria-labelledby')).toBe('t')
    expect(dialog.classList.contains('sheet')).toBe(true)
    dialog.returnValue = 'old'
    await wrapper.get('#opener').trigger('click')
    expect((dialog as HTMLDialogElement).open).toBe(true)
    expect((dialog as HTMLDialogElement).returnValue).toBe('')
    wrapper.unmount()
  })

  it('closes with a return value and emits close once', async () => {
    const { wrapper, dialog } = setup()
    await wrapper.get('#opener').trigger('click')
    ;(wrapper.vm.dlg as InstanceType<typeof AppDialog>).close('ok')
    expect((dialog as HTMLDialogElement).open).toBe(false)
    expect((wrapper.vm.dlg as InstanceType<typeof AppDialog>).returnValue).toBe('ok')
    expect(wrapper.emitted('closed')).toHaveLength(1)
    wrapper.unmount()
  })

  it('closes on Esc', async () => {
    const { wrapper, dialog } = setup()
    await wrapper.get('#opener').trigger('click')
    const cancel = new Event('cancel', { cancelable: true })
    dialog.dispatchEvent(cancel)
    expect(cancel.defaultPrevented).toBe(true)
    expect((dialog as HTMLDialogElement).open).toBe(false)
    expect(wrapper.emitted('closed')).toHaveLength(1)
    wrapper.unmount()
  })

  it('stays open when a file picker inside it is cancelled', async () => {
    const { wrapper, dialog } = setup()
    await wrapper.get('#opener').trigger('click')
    wrapper.get('#inside').element.dispatchEvent(new Event('cancel', { bubbles: true, cancelable: true }))
    expect((dialog as HTMLDialogElement).open).toBe(true)
    wrapper.unmount()
  })

  it('tells what finishes later whether the dialog is still on the same opening', async () => {
    const { wrapper } = setup()
    const dlg = wrapper.vm.dlg as InstanceType<typeof AppDialog>
    await wrapper.get('#opener').trigger('click')
    const same = dlg.session()
    expect(same()).toBe(true)
    dlg.close()
    expect(same()).toBe(false)
    await wrapper.get('#opener').trigger('click')
    expect(same()).toBe(false)
    wrapper.unmount()
  })

  it('stays open on a click on the backdrop, as the prototype', async () => {
    const { wrapper, dialog } = setup()
    await wrapper.get('#opener').trigger('click')
    dialog.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, clientX: 500, clientY: 500 }))
    dialog.dispatchEvent(new MouseEvent('click', { bubbles: true, clientX: 500, clientY: 500 }))
    expect((dialog as HTMLDialogElement).open).toBe(true)
    expect(wrapper.emitted('closed')).toBeUndefined()
    wrapper.unmount()
  })

  it('gives focus back to the opener, and not to one that is gone', async () => {
    const { wrapper, dialog, opener } = setup()
    await wrapper.get('#opener').trigger('click')
    wrapper.get<HTMLInputElement>('#inside').element.focus()
    ;(dialog as HTMLDialogElement).close()
    expect(document.activeElement).toBe(opener)

    await wrapper.get('#opener').trigger('click')
    opener.remove()
    ;(dialog as HTMLDialogElement).close()
    expect(document.activeElement).not.toBe(opener)
    wrapper.unmount()
  })

  it('takes the focus when it opens, on its autofocus element first', async () => {
    const { wrapper } = setup()
    await wrapper.get('#opener').trigger('click')
    await nextTick()
    expect(document.activeElement?.id).toBe('inside')
    ;(wrapper.vm.dlg as InstanceType<typeof AppDialog>).close()
    wrapper.get('dialog').element.insertAdjacentHTML('beforeend', '<button id="safe" autofocus></button>')
    await wrapper.get('#opener').trigger('click')
    await nextTick()
    expect(document.activeElement?.id).toBe('safe')
    wrapper.unmount()
  })

  it('keeps the focus when the focused control is removed while it is open', async () => {
    const { wrapper, dialog } = setup()
    await wrapper.get('#opener').trigger('click')
    const inside = wrapper.get<HTMLInputElement>('#inside').element
    inside.focus()
    inside.dispatchEvent(new FocusEvent('focusout', { bubbles: true }))
    inside.remove()
    await nextTick()
    expect(document.activeElement).toBe(dialog)
    wrapper.unmount()
  })

  it('gives the focus to the page heading when the opener goes with the close, unless it was opened again', async () => {
    const page = document.createElement('main')
    page.innerHTML = '<h1>page</h1>'
    document.body.append(page)
    const { wrapper, opener } = setup()
    const dlg = wrapper.vm.dlg as InstanceType<typeof AppDialog>
    await wrapper.get('#opener').trigger('click')
    dlg.close()
    dlg.open()
    await nextTick()
    expect(document.activeElement).not.toBe(page.firstElementChild)
    dlg.close()
    opener.remove()
    await nextTick()
    expect(document.activeElement).toBe(page.firstElementChild)
    wrapper.unmount()
    page.remove()
  })
})
