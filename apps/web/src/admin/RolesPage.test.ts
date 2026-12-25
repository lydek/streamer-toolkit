// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { type Schemas, client } from './api'
import RolesPage from './RolesPage.vue'
import { testRouter } from './testRouter'

const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const t = i18n.global.t
const answer = (status: number, data?: unknown) =>
  Promise.resolve(status < 400 ? { data, response: new Response(null, { status }) } : { error: data, response: new Response(null, { status }) })
const artist: Schemas['ViewerGroup'] = { id: 'g1', name: '繪師', color: '#f472b6', show_in_chat: true, members: 2 }
let groups: Schemas['ViewerGroup'][]
let post: ReturnType<typeof vi.fn>, put: ReturnType<typeof vi.fn>, del: ReturnType<typeof vi.fn>

async function page() {
  const w = mount(RolesPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return w
}
const button = (w: Awaited<ReturnType<typeof page>>, label: string) => w.findAll('button').find((b) => b.text() === label)!
const body = (call: ReturnType<typeof vi.fn>) => (call.mock.lastCall as unknown as [string, { body: unknown }])[1].body

beforeEach(() => {
  HTMLDialogElement.prototype.showModal = function () {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (value?: string) {
    if (value !== undefined) this.returnValue = value
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
  groups = [artist]
  post = vi.fn(() => answer(201, artist))
  put = vi.fn(() => answer(204))
  del = vi.fn(() => answer(204))
  vi.spyOn(client, 'GET').mockImplementation((() => answer(200, structuredClone(groups))) as never)
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  vi.spyOn(client, 'DELETE').mockImplementation(del as never)
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  toastAdd.mockReset()
})
enableAutoUnmount(afterEach)
afterEach(() => vi.restoreAllMocks())

describe('自訂身分組', () => {
  it('lists each group with its members and chat switch', async () => {
    const w = await page()
    expect(w.findAll('tbody tr')).toHaveLength(1)
    expect(w.get('tbody tr').text()).toContain('繪師')
    expect(w.get('tbody td.num').text()).toBe('2')
    await w.get('tbody input').setValue(false)
    await flushPromises()
    expect(body(put)).toEqual({ name: '繪師', color: '#f472b6', show_in_chat: false })
  })

  it('puts the chat switch back to what is stored when the save fails', async () => {
    put.mockImplementation(() => answer(500, { code: 'internal' }))
    const w = await page()
    const input = w.get<HTMLInputElement>('tbody input')
    expect(input.element.checked).toBe(true)
    await input.setValue(false)
    await flushPromises()
    expect(input.element.checked).toBe(true)
    expect(input.attributes('aria-checked')).toBe('true')
  })

  it('draws the first ten of a long list, and a group just added past them', async () => {
    groups = Array.from({ length: 80 }, (_, i) => ({ ...artist, id: `g${i + 1}`, name: `組${i + 1}` }))
    const w = await page()
    expect(w.findAll('tbody tr')).toHaveLength(10)
    post.mockImplementation(() => {
      const made = { ...artist, id: 'g81', name: '新組' }
      groups.push(made)
      return answer(201, made)
    })
    await button(w, t('viewers.groups.add')).trigger('click')
    await w.get('#gr-name').setValue('新組')
    await w.get('form').trigger('submit')
    await flushPromises()
    expect(w.findAll('tbody tr')).toHaveLength(1)
    expect(w.find('[data-edit="g81"]').exists()).toBe(true)
    expect(document.activeElement).toBe(w.get('[data-edit="g81"]').element)
  })

  it('says there are none yet', async () => {
    groups = []
    const w = await page()
    expect(w.get('.empty').text()).toBe(t('viewers.groups.empty'))
  })

  it('keeps the dialog open with the Host’s reason when a name is refused', async () => {
    post.mockImplementation(() => answer(409, { code: 'viewers.group_name_taken' }))
    const w = await page()
    await button(w, t('viewers.groups.add')).trigger('click')
    await w.get('#gr-name').setValue(' 繪師 ')
    await w.get('form').trigger('submit')
    await flushPromises()
    expect(body(post)).toEqual({ name: '繪師', color: '#a78bfa' })
    expect(w.get('.group-dialog [role=alert]').text()).toBe(t('errors.viewers.group_name_taken'))
    expect((w.get('.group-dialog').element as HTMLDialogElement).open).toBe(true)
  })

  it('keeps the chat switch changed after the dialog was opened from the old list', async () => {
    let release!: (v: unknown) => void
    put.mockImplementationOnce(() => new Promise((r) => (release = r)))
    const w = await page()
    await w.get('tbody input').setValue(false)
    await w.get('[data-edit="g1"]').trigger('click')
    await w.get('#gr-name').setValue('畫師')
    await w.get('form').trigger('submit')
    await flushPromises()
    expect(body(put)).toEqual({ name: '畫師', color: '#f472b6', show_in_chat: false })
    release(await answer(204))
    await flushPromises()
  })

  it('leaves a group opened meanwhile alone when an earlier save ends', async () => {
    const answers: ((v: unknown) => void)[] = []
    put.mockImplementation(() => new Promise((r) => answers.push(r)))
    const w = await page()
    const dialog = () => w.get('.group-dialog').element as HTMLDialogElement
    for (const [status, data] of [[204, undefined], [409, { code: 'viewers.group_name_taken' }]] as const) {
      await w.get('[data-edit="g1"]').trigger('click')
      await w.get('form').trigger('submit')
      dialog().close()
      await button(w, t('viewers.groups.add')).trigger('click')
      answers.pop()!(await answer(status, data))
      await flushPromises()
      expect(dialog().open).toBe(true)
      expect(w.find('.group-dialog [role=alert]').exists()).toBe(false)
      dialog().close()
    }
    expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ summary: t('errors.viewers.group_name_taken') }))
  })

  it('deletes only once confirmed, saying how many are in it', async () => {
    const w = await page()
    await w.get('tbody button[data-edit]').trigger('click')
    await button(w, t('viewers.groups.delete')).trigger('click')
    await flushPromises()
    expect(w.text()).toContain(t('viewers.groups.deleteText', { n: 2 }))
    expect(del).not.toHaveBeenCalled()
    // A stray Enter confirms nothing.
    expect(document.activeElement?.textContent).toBe(t('features.cancel'))
    const ok = w.findAll('.confirm button').find((b) => b.text() === t('viewers.groups.delete'))!
    await ok.trigger('click')
    await flushPromises()
    expect(del).toHaveBeenCalledOnce()
  })

  describe('while the delete runs', () => {
    /** Confirms the deletion of 繪師 and leaves it on its way. */
    async function deleting() {
      let answered!: (v: unknown) => void
      del.mockImplementation(() => new Promise((r) => (answered = r)))
      const w = await page()
      const pencil = w.get<HTMLElement>('tbody button[data-edit]')
      pencil.element.focus()
      await pencil.trigger('click')
      const remove = button(w, t('viewers.groups.delete'))
      ;(remove.element as HTMLElement).focus()
      await remove.trigger('click')
      await w.findAll('.confirm button').find((b) => b.text() === t('viewers.groups.delete'))!.trigger('click')
      await flushPromises()
      const finish = async (status: number, data?: unknown) => {
        if (status === 204) groups = []
        answered(await answer(status, data))
        await flushPromises()
      }
      return { w, finish }
    }

    it('takes neither a second delete nor a save', async () => {
      const { w, finish } = await deleting()
      expect(button(w, t('viewers.groups.delete')).attributes('disabled')).toBeDefined()
      expect(button(w, t('viewers.groups.save')).attributes('disabled')).toBeDefined()
      await w.get('form').trigger('submit')
      expect(put).not.toHaveBeenCalled()
      await finish(204)
      expect(del).toHaveBeenCalledOnce()
      expect(document.activeElement).toBe(button(w, t('viewers.groups.add')).element)
    })

    it('leaves the focus where the user went meanwhile', async () => {
      const { w, finish } = await deleting()
      ;(w.get('.group-dialog').element as HTMLDialogElement).close()
      const elsewhere = document.body.appendChild(document.createElement('input'))
      elsewhere.focus()
      await finish(204)
      expect(document.activeElement).toBe(elsewhere)
      elsewhere.remove()
    })

    it('can be tried again after a refusal', async () => {
      const { w, finish } = await deleting()
      await finish(500, { code: 'internal' })
      expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ severity: 'error' }))
      expect((w.get('.group-dialog').element as HTMLDialogElement).open).toBe(true)
      expect(button(w, t('viewers.groups.delete')).attributes('disabled')).toBeUndefined()
      expect(document.activeElement).toBe(button(w, t('viewers.groups.delete')).element)
    })
  })
})
