// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import CheckinImport from './CheckinImport.vue'
import FilePick from './FilePick.vue'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
const { client } = vi.hoisted(() => ({ client: { POST: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))

enableAutoUnmount(afterEach)
beforeEach(() => toastAdd.mockReset())

/** Up to the import on its way; `answer` ends it. */
async function importing() {
  const onImported = vi.fn()
  const w = mount(CheckinImport, { props: { onImported }, global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  client.POST.mockResolvedValue({ data: { added: 2, updated: 1, skipped: [] }, response: new Response(null, { status: 200 }) })
  w.getComponent(FilePick).vm.$emit('pick', [new File(['{}'], 'a.json')])
  await vi.waitFor(() => expect(w.text()).toContain(t('checkin.import.confirm')))
  let answer!: (r: unknown) => void
  client.POST.mockImplementation(() => new Promise((done) => (answer = done)))
  await w.findAll('button').find((b) => b.text() === t('checkin.import.confirm'))!.trigger('click')
  return { w, onImported, answer: (r: unknown) => (answer(r), flushPromises()) }
}

it('has the list read again and says what was imported, though its dialog was closed meanwhile', async () => {
  const { w, onImported, answer } = await importing()
  w.unmount()
  await answer({ data: { added: 2, updated: 1 }, response: new Response(null, { status: 200 }) })
  expect(onImported).toHaveBeenCalledWith(false)
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('checkin.import.done', { added: 2, updated: 1 }) }))
})

it('says why an import failed in its dialog, or in a toast once that is closed', async () => {
  const refused = { error: { code: 'settings.save_failed' }, response: new Response(null, { status: 500 }) }
  const shown = await importing()
  await shown.answer(refused)
  expect(shown.w.get('[role="alert"]').text()).toBe(errorMessage('settings.save_failed'))
  expect(toastAdd).not.toHaveBeenCalled()

  const closed = await importing()
  closed.w.unmount()
  await closed.answer(refused)
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: errorMessage('settings.save_failed') }))
})
