// @vitest-environment jsdom
import { invoke } from '@tauri-apps/api/core'
import { flushPromises, mount } from '@vue/test-utils'
import { expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import PortPage from './PortPage.vue'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

it('says why a port was refused and lets another be tried', async () => {
  const page = mount(PortPage, { global: { plugins: [i18n] } })
  const button = () => page.get('button').element as HTMLButtonElement
  let refuse: (code: string) => void = () => {}
  vi.mocked(invoke).mockReturnValueOnce(new Promise((_, reject) => (refuse = reject)))
  await page.get('input').setValue(47900)
  await page.get('form').trigger('submit')
  expect(invoke).toHaveBeenLastCalledWith('retry_with_port', { port: 47900 })
  expect(button().disabled).toBe(true)

  refuse('port.in_use')
  await flushPromises()
  expect(page.get('[role="alert"]').text()).toBe(errorMessage('port.in_use'))
  expect(errorMessage('port.in_use')).not.toContain('port.')
  expect(button().disabled).toBe(false)

  vi.mocked(invoke).mockResolvedValueOnce(undefined)
  await page.get('form').trigger('submit')
  await flushPromises()
  expect(page.find('[role="alert"]').exists()).toBe(false)
})
