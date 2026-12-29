// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, nextTick, ref } from 'vue'
import type { Schemas } from './api'
import { ago, consoleUrl, parsePort, secondsLeft, spacedCode, useConsoleSettings } from './consoleSettings'

describe('console settings', () => {
  it('points OBS at 127.0.0.1 and the port it listens on, or will', () => {
    expect(consoleUrl({ enabled: true, port: 47820, devices_unread: false, revocation_unsaved: false, status: { state: 'listening', port: 47821 } })).toBe('http://127.0.0.1:47821/')
    expect(consoleUrl({ enabled: false, port: 47830, devices_unread: false, revocation_unsaved: false, status: { state: 'off' } })).toBe('http://127.0.0.1:47830/')
  })

  it('takes only whole ports a broadcaster may pick', () => {
    expect(parsePort(' 47830 ')).toBe(47830)
    for (const bad of ['', '80', '1023', '65536', '4782.5', '47a20', '-1']) expect(parsePort(bad), bad).toBeUndefined()
  })

  it('shows the code in two halves and counts down to zero', () => {
    expect(spacedCode('48291736')).toBe('4829 1736')
    const now = Date.parse('2026-11-30T10:00:00.000Z')
    expect(secondsLeft('2026-11-30T10:04:52.000Z', now)).toBe(292)
    expect(secondsLeft('2026-11-30T09:59:00.000Z', now)).toBe(0)
  })

  it('says how long ago a device was used', () => {
    const now = Date.parse('2026-11-30T10:00:00.000Z')
    expect(ago('2026-11-30T09:59:30.000Z', now)).toEqual(['justNow', 0])
    expect(ago('2026-11-30T09:15:00.000Z', now)).toEqual(['minutesAgo', 45])
    expect(ago('2026-11-30T05:00:00.000Z', now)).toEqual(['hoursAgo', 5])
    expect(ago('2026-11-27T09:00:00.000Z', now)).toEqual(['daysAgo', 3])
  })
})

const { client } = vi.hoisted(() => ({ client: { GET: vi.fn(), PUT: vi.fn(), POST: vi.fn(), DELETE: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))

const answer = (data?: unknown) => ({ data, response: new Response(null, { status: data === undefined ? 204 : 200 }) })
const code = (n: string) => answer({ code: n, expiresAt: new Date(Date.now() + 300_000).toISOString() })
const device = (id: string) => ({ id, name: id, createdAt: '2026-11-30T10:00:00.000Z', lastUsedAt: '2026-11-30T10:00:00.000Z' })

/** The composable inside a component, with the devices the live stream gives it. */
function setup(devices = ref<Schemas['Device'][] | undefined>()) {
  const paired: string[] = []
  let con!: ReturnType<typeof useConsoleSettings>
  mount(
    defineComponent({
      setup() {
        con = useConsoleSettings(devices, (d) => paired.push(d.name))
        return () => null
      },
    }),
  )
  return { con, devices, paired }
}

describe('pairing in settings', () => {
  beforeEach(() => {
    client.POST.mockReset()
    client.DELETE.mockReset().mockResolvedValue(answer())
  })

  it('takes the first list after the code as what was there, then a new device as the pairing', async () => {
    client.POST.mockResolvedValue(code('48291736'))
    const { con, devices, paired } = setup()
    await con.newCode()
    devices.value = [device('old')]
    await nextTick()
    expect(con.code.value?.code).toBe('48291736')
    devices.value = [device('old'), device('new')]
    await nextTick()
    expect(paired).toEqual(['new'])
    expect(con.code.value).toBeUndefined()
  })

  it('voids a code that arrives after the dialog closed', async () => {
    let arrive!: (v: unknown) => void
    client.POST.mockReturnValue(new Promise((resolve) => (arrive = resolve)))
    const { con } = setup(ref([]))
    const asking = con.newCode()
    await con.dropCode()
    arrive(code('11112222'))
    await asking
    expect(con.code.value).toBeUndefined()
    expect(client.DELETE).toHaveBeenCalledWith('/api/admin/console/pairing')
  })
})
