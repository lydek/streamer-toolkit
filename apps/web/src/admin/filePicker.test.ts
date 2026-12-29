// @vitest-environment jsdom
import { invoke } from '@tauri-apps/api/core'
import { afterEach, expect, it, vi } from 'vitest'
import { useFilePicker } from './filePicker'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
afterEach(() => vi.mocked(invoke).mockReset())

it('opens one window however often it is pressed, and another once the first is closed', async () => {
  let close!: (path: string | null) => void
  vi.mocked(invoke).mockImplementation(() => new Promise((done) => (close = done as never)))
  const { pick } = useFilePicker('pick_image_file')
  const first = pick()
  expect(await pick()).toBeNull()
  expect(invoke).toHaveBeenCalledTimes(1)
  close('D:\\a.png')
  expect(await first).toBe('D:\\a.png')
  vi.mocked(invoke).mockRejectedValueOnce('refused')
  expect(await pick()).toBeNull()
  expect(invoke).toHaveBeenCalledTimes(2)
})
