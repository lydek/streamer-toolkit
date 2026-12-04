// @vitest-environment jsdom
import { flushPromises } from '@vue/test-utils'
import { describe, expect, it, vi } from 'vitest'
import { effectScope, nextTick, ref } from 'vue'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => 'token') }))
import { FOLLOW_LIVE, FOLLOW_PREVIEW, dbToPos, meterFill, mixScene, mixSections, parseDb, posToDb, useMeters } from './mixer'

const input = (name: string, scenes: string[] = [], global = false) => ({ name, muted: false, scenes, global })
const state = {
  scene: 'Game',
  preview: 'Chat',
  studioMode: true,
  scenes: [{ name: 'Game', items: [] }, { name: 'Chat', items: [] }],
  inputs: [input('Mic', [], true), input('Game audio', ['Game']), input('Discord', ['Chat'])],
  streaming: false,
  recording: false,
  transition: null,
}

describe('the mixer', () => {
  it("maps the fader on OBS's curve, 0 dB at the top and −∞ at the bottom", () => {
    expect(posToDb(1000)).toBe(0)
    expect(posToDb(500)).toBe(-18.06)
    // Continuous below -60 dB, down to the silent value at the bottom.
    expect(posToDb(50)).toBe(-78.06)
    expect(posToDb(22)).toBe(-99.45)
    expect(posToDb(21)).toBe(-100)
    expect(dbToPos(0)).toBe(1000)
    expect(dbToPos(-60)).toBe(100)
    expect(dbToPos(6)).toBe(1000)
    expect(dbToPos(-100)).toBe(21)
    // Every step is a level that puts the thumb back where it was, so the arrow keys never stick.
    const positions = Array.from({ length: 980 }, (_, i) => 21 + i)
    expect(positions.map((p) => dbToPos(posToDb(p)))).toEqual(positions)
  })

  it('reads a typed level, kept within -100 to +26 dB', () => {
    expect(['+6', ' -12.34 dB', '−6', '－６', '40', '-200', '−∞', '-inf'].map(parseDb)).toEqual([6, -12.3, -6, -6, 26, -100, -100, -100])
    expect(['', 'loud', '∞', 'Infinity'].map(parseDb)).toEqual([undefined, undefined, undefined, undefined])
  })

  it('follows the live scene, the preview in studio mode, or a picked scene while it exists', () => {
    expect(mixScene(state, FOLLOW_LIVE)).toBe('Game')
    expect(mixScene(state, FOLLOW_PREVIEW)).toBe('Chat')
    expect(mixScene({ ...state, studioMode: false, preview: null }, FOLLOW_PREVIEW)).toBe('Game')
    expect(mixScene(state, 'Chat')).toBe('Chat')
    expect(mixScene(state, 'Removed')).toBe('Game')
  })

  it('lists global inputs in every scene, and each input once', () => {
    expect(mixSections(state, 'Game')).toEqual({ on: [state.inputs[0], state.inputs[1]], off: [state.inputs[2]] })
    expect(mixSections(state, 'Chat').on.map((i) => i.name)).toEqual(['Mic', 'Discord'])
    expect(mixSections(state, undefined).on.map((i) => i.name)).toEqual(['Mic'])
  })

  it('fills the meter from the fader floor to 0 dB, and not while muted', () => {
    expect(meterFill(-30, false)).toBe(50)
    expect(meterFill(-100, false)).toBe(0)
    expect(meterFill(3, false)).toBe(100)
    expect(meterFill(-6, true)).toBe(0)
    expect(meterFill(undefined, false)).toBe(0)
  })

  it('asks for the meters on an admin socket of its own while active, again after a reconnect, and lets it go when off', async () => {
    vi.useFakeTimers()
    class FakeSocket {
      static all: FakeSocket[] = []
      readonly OPEN = 1
      readyState = 1
      sent: string[] = []
      onopen?: () => void
      onmessage?: (e: { data: string }) => void
      onclose?: () => void
      constructor() {
        FakeSocket.all.push(this)
      }
      send(text: string) {
        this.sent.push(text)
      }
      close() {
        this.readyState = 3
        this.onclose?.()
      }
    }
    vi.stubGlobal('WebSocket', FakeSocket)
    const subscribe = JSON.stringify({ action: 'subscribe', topic: 'obs.meters' })
    const active = ref(false)
    const scope = effectScope()
    const meters = scope.run(() => useMeters(active))!
    expect(FakeSocket.all).toHaveLength(0)

    active.value = true
    await nextTick()
    const first = FakeSocket.all[0]!
    first.onopen?.()
    await flushPromises()
    expect(first.sent).toEqual(['token', subscribe])
    first.onmessage?.({ data: JSON.stringify({ type: 'obs.meters', seq: 0, payload: [{ name: 'Mic', peakDb: -12 }] }) })
    expect(meters.value.get('Mic')).toBe(-12)

    // Lost: empty until the reconnect, which asks again.
    first.close()
    await nextTick()
    expect(meters.value.size).toBe(0)
    await vi.advanceTimersByTimeAsync(2000)
    const second = FakeSocket.all[1]!
    second.onopen?.()
    await flushPromises()
    expect(second.sent).toEqual(['token', subscribe])

    // The window hidden: its socket closes, so the Host stops sending; shown again, a new one asks again.
    const hidden = vi.spyOn(document, 'hidden', 'get').mockReturnValue(true)
    document.dispatchEvent(new Event('visibilitychange'))
    await nextTick()
    expect(second.readyState).toBe(3)
    expect(meters.value.size).toBe(0)
    hidden.mockReturnValue(false)
    document.dispatchEvent(new Event('visibilitychange'))
    await nextTick()
    const third = FakeSocket.all[2]!
    third.onopen?.()
    await flushPromises()
    expect(third.sent).toEqual(['token', subscribe])
    hidden.mockRestore()

    // Off: its socket closes, so the Host stops sending, and the meters empty.
    active.value = false
    await nextTick()
    expect(third.readyState).toBe(3)
    expect(meters.value.size).toBe(0)
    scope.stop()
    vi.unstubAllGlobals()
    vi.useRealTimers()
  })
})
