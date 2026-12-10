import { describe, expect, it } from 'vitest'
import { type Step, blankStep, nMax, runSeconds, toForm, toStep, withAct } from './avatarSteps'

describe('VTuber Plus interaction steps', () => {
  it('turn into the steps the Host takes and back', () => {
    const steps: Step[] = [
      { kind: 'throw', item: -1, amount: { mode: 'once', count: 3 }, damage: 5 },
      { kind: 'drop', item: 3, amount: { mode: 'once', count: 1 }, damage: 30 },
      { kind: 'food', item: 42, amount: { mode: 'for_seconds', seconds: 10 }, damage: -1 },
      { kind: 'timed', effect: 'big_head', seconds: 8 },
      { kind: 'expression', face: 'sorrow' },
      { kind: 'camera', camera: 4 },
      { kind: 'fx', fx: 'wave' },
      { kind: 'action', action: 'head_pat' },
    ]
    expect(steps.map((s) => toStep(toForm(s)))).toEqual(steps)
    expect(toForm(steps[0])).toMatchObject({ act: 'throw', what: 'random', n: 3 })
    expect(toForm(steps[1])).toMatchObject({ act: 'drop', what: 'anvil' })
    // An item number past the built-in list is a typed-in one.
    expect(toForm(steps[2])).toMatchObject({ what: 'custom', idx: 42, mode: 'for_seconds', n: 10 })
  })

  it('keep the values in range when the action or the amount changes', () => {
    const many = { ...blankStep(), n: 50 }
    expect(nMax(many)).toBe(50)
    // A timed effect counts seconds: at most 30.
    expect(withAct(many, 'fire')).toMatchObject({ act: 'fire', n: 30 })
    expect(withAct(many, 'expression')).toMatchObject({ what: 'joy' })
    expect(withAct({ ...many, what: 'banana' }, 'food')).toMatchObject({ what: 'banana' })
    expect(withAct({ ...many, what: 'banana' }, 'drop')).toMatchObject({ what: 'crate' })
    expect(nMax({ ...many, mode: 'for_seconds' })).toBe(30)
  })

  it('count the seconds an interaction keeps sending', () => {
    expect(runSeconds([{ kind: 'action', action: 'spin' }])).toBe(0)
    expect(
      runSeconds([
        { kind: 'food', item: -1, amount: { mode: 'for_seconds', seconds: 10 }, damage: 1 },
        { kind: 'timed', effect: 'fire', seconds: 5 },
        { kind: 'throw', item: 0, amount: { mode: 'for_seconds', seconds: 3 }, damage: 0 },
      ]),
    ).toBe(13)
  })
})
