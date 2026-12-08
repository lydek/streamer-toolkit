import { flushPromises } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import { effectScope } from 'vue'
import { setServicesDown, setTwitchOverview } from './status'
import { useReloadOnTwitchReady } from './useReloadOnTwitchReady'

const overview = (eventsub_connected: boolean) => ({
  client_id: 'cid',
  eventsub_connected,
  irc_connected: false,
  scopes: [],
  status: { state: 'signed_in' as const, user_id: '1', login: 'me' },
})

afterEach(() => {
  setTwitchOverview(undefined)
  setServicesDown({ twitch: false, obs: false })
})

it('never applies an answer that arrives after the page is gone', async () => {
  let answer!: (v: string) => void
  const read = vi.fn(() => new Promise<string>((r) => (answer = r)))
  const apply = vi.fn()
  const scope = effectScope()
  scope.run(() => useReloadOnTwitchReady(read, apply))
  scope.stop()
  answer('late')
  await flushPromises()
  expect(apply).not.toHaveBeenCalled()
})

it('ignores a failure that answers after a newer read has worked', async () => {
  let failFirst!: (e: unknown) => void
  const read = vi
    .fn<() => Promise<string>>()
    .mockImplementationOnce(() => new Promise((_, reject) => (failFirst = reject)))
    .mockResolvedValue('new')
  const apply = vi.fn()
  const scope = effectScope()
  const { failed } = scope.run(() => useReloadOnTwitchReady(read, apply))!
  setTwitchOverview(overview(true))
  await flushPromises()
  failFirst(new Error('old'))
  await flushPromises()
  expect(apply).toHaveBeenCalledExactlyOnceWith('new')
  expect(failed.value).toBe('')
  scope.stop()
})

it('reads again when Twitch comes back up while still signed in', async () => {
  const read = vi.fn<() => Promise<string>>().mockRejectedValueOnce(new Error('down')).mockResolvedValue('ok')
  const apply = vi.fn()
  setServicesDown({ twitch: true, obs: false })
  const scope = effectScope()
  const { failed } = scope.run(() => useReloadOnTwitchReady(read, apply))!
  await flushPromises()
  expect(failed.value).toBe('Error: down')
  setServicesDown({ twitch: false, obs: false })
  await flushPromises()
  expect(apply).toHaveBeenCalledExactlyOnceWith('ok')
  expect(failed.value).toBe('')
  scope.stop()
})

it('reads again when EventSub reconnects while the sign-in never changed', async () => {
  setTwitchOverview(overview(false))
  const read = vi.fn<() => Promise<string>>().mockRejectedValueOnce(new Error('down')).mockResolvedValue('ok')
  const apply = vi.fn()
  const scope = effectScope()
  const { failed } = scope.run(() => useReloadOnTwitchReady(read, apply))!
  await flushPromises()
  expect(failed.value).toBe('Error: down')
  setTwitchOverview(overview(true))
  await flushPromises()
  expect(apply).toHaveBeenCalledExactlyOnceWith('ok')
  expect(failed.value).toBe('')
  scope.stop()
})

it('never applies a read sent before the page wrote the value itself', async () => {
  let answer!: (v: string) => void
  const read = vi.fn<() => Promise<string>>().mockImplementationOnce(() => new Promise((resolve) => (answer = resolve)))
  const apply = vi.fn()
  const scope = effectScope()
  const { invalidate } = scope.run(() => useReloadOnTwitchReady(read, apply))!
  // A save lands while the first read is still on its way, then the old answer arrives.
  invalidate()
  answer('before the save')
  await flushPromises()
  expect(apply).not.toHaveBeenCalled()
  scope.stop()
})

it('drops an earlier failure once the page wrote the value itself', async () => {
  const read = vi.fn<() => Promise<string>>().mockRejectedValue(new Error('down'))
  const scope = effectScope()
  const { failed, invalidate } = scope.run(() => useReloadOnTwitchReady(read, vi.fn()))!
  await flushPromises()
  expect(failed.value).toBe('Error: down')
  invalidate()
  expect(failed.value).toBe('')
  scope.stop()
})
