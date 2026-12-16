import { describe, expect, it } from 'vitest'
import { type Step, expand, previewTimeline, problem, soundLabel } from './combo'

const sound = (sound_id: string, repeat = 1, gap_ms = 100, volume = 100): Step => ({ type: 'sound', sound_id, volume, repeat, gap_ms })
const wait = (ms: number): Step => ({ type: 'wait', ms })
const lengthOf = (id: string) => ({ a: 1000, b: 2000 })[id]

describe('expand', () => {
  it('starts a sound at the cursor without blocking, and a wait moves the cursor on', () => {
    const { points, durationMs } = expand([sound('a'), sound('b'), wait(500), sound('a')], lengthOf)
    expect(points.map((p) => [p.sound_id, p.atMs])).toEqual([['a', 0], ['b', 0], ['a', 500]])
    expect(durationMs).toBe(2000)
  })

  it('starts each repeat a gap after the previous start, so they overlap, and moves the cursor past the last', () => {
    const { points } = expand([sound('a', 5, 75), sound('b')], lengthOf)
    expect(points.filter((p) => p.sound_id === 'a').map((p) => p.atMs)).toEqual([0, 75, 150, 225, 300])
    expect(points.find((p) => p.sound_id === 'b')?.atMs).toBe(300)
  })

  it('counts a sound with no length yet as five seconds, and ignores a trailing wait', () => {
    expect(expand([sound('x'), wait(9000)], lengthOf).durationMs).toBe(5000)
  })
})

describe('a number field emptied while it is retyped', () => {
  // PrimeVue's InputNumber gives null for an empty field.
  const emptied = (patch: Partial<Record<'repeat' | 'gap_ms' | 'ms', null>>, step: Step) => ({ ...step, ...patch }) as unknown as Step

  it('never moves the cursor back, and keeps the combo from being saved or previewed as it is', () => {
    const steps = [emptied({ repeat: null }, sound('a', 3, 500)), sound('b', 1, 100)]
    const { points } = expand(steps, lengthOf)
    expect(points.map((p) => [p.sound_id, p.atMs])).toEqual([['b', 0]])
    expect(problem(steps, lengthOf)).toBe('badNumber')
    expect(problem([sound('a'), emptied({ gap_ms: null }, sound('b', 2, 100))], lengthOf)).toBe('badNumber')
    expect(problem([sound('a'), emptied({ ms: null }, wait(100))], lengthOf)).toBe('badNumber')
    expect(problem([sound('a', 21)], lengthOf)).toBe('badNumber')
  })
})

describe('problem', () => {
  it('names the first thing that keeps a combo from being saved', () => {
    expect(problem(Array.from({ length: 21 }, () => sound('a')), lengthOf)).toBe('tooManySteps')
    expect(problem([wait(100)], lengthOf)).toBe('noSound')
    expect(problem([sound('a', 20), sound('a', 20), sound('a', 20), sound('a', 20), sound('a', 20), sound('a', 1)], lengthOf)).toBe('tooManyPoints')
    expect(problem([sound('b', 20, 4000)], lengthOf)).toBe('tooLong')
    expect(problem([sound('a', 20, 100), wait(10_000)], lengthOf)).toBeUndefined()
  })
})

describe('previewTimeline', () => {
  it('plays each point’s file at the step’s volume times the combo’s', () => {
    expect(previewTimeline([sound('a', 2, 200, 50), wait(100), sound('b', 1, 100, 100)], 80)).toEqual([
      { url: '/sounds/a', atMs: 0, volume: 40 },
      { url: '/sounds/a', atMs: 200, volume: 40 },
      { url: '/sounds/b', atMs: 300, volume: 80 },
    ])
  })
})

describe('soundLabel', () => {
  it('marks a combo and leaves a file’s name alone', () => {
    const t = (key: string) => (key === 'sound.combo.tag' ? '組合' : key)
    const entry = { id: 's', label: 'Ding', volume: 100, duration_ms: 1, used_by: [], used_by_combos: [], steps: [] }
    expect(soundLabel({ ...entry, kind: 'file' }, t)).toBe('Ding')
    expect(soundLabel({ ...entry, kind: 'combo' }, t)).toBe('Ding（組合）')
  })
})
