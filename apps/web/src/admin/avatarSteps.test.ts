import { describe, expect, it } from 'vitest'
import { type Step, blankStep, nMax, perSecondMax, runSeconds, toForm, toStep, withAct } from './avatarSteps'

describe('VTuber Plus interaction steps', () => {
  it('turn into the steps the Host takes and back', () => {
    const steps: Step[] = [
      { kind: 'throw', item: -1, amount: { mode: 'once', count: 3 }, damage: 5 },
      { kind: 'drop', item: 3, amount: { mode: 'once', count: 1 }, damage: 30 },
      { kind: 'food', item: 42, amount: { mode: 'for_seconds', seconds: 10, per_second: 1 }, damage: -1 },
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

  it('cap the items per second by the kind of action and by 300 in all', () => {
    const rain = (act: 'throw' | 'drop' | 'food', n: number, perSecond: number) => ({ ...blankStep(act), mode: 'for_seconds' as const, n, perSecond })
    expect(perSecondMax(rain('throw', 10, 1))).toBe(20)
    expect(perSecondMax(rain('drop', 10, 1))).toBe(5)
    expect(perSecondMax(rain('food', 10, 1))).toBe(5)
    // 20 a second leaves 15 seconds; 30 seconds leaves 10 a second, but a drop never goes past 5.
    expect(perSecondMax(rain('throw', 30, 1))).toBe(10)
    expect(perSecondMax(rain('drop', 30, 1))).toBe(5)
    expect(nMax(rain('throw', 10, 20))).toBe(15)
    expect(nMax(rain('drop', 10, 5))).toBe(30)
    // A cleared input does not break the other one's limit.
    expect(nMax(rain('throw', 10, null as unknown as number))).toBe(30)
  })

  it('read a rain with its rate and send the rate with it', () => {
    const rain: Step = { kind: 'drop', item: 3, amount: { mode: 'for_seconds', seconds: 4, per_second: 2 }, damage: 0 }
    expect(toForm(rain)).toMatchObject({ mode: 'for_seconds', n: 4, perSecond: 2 })
    expect(toStep({ ...toForm(rain), perSecond: 3 })).toMatchObject({ amount: { mode: 'for_seconds', seconds: 4, per_second: 3 } })
    expect(toStep(blankStep())).toMatchObject({ amount: { mode: 'once', count: 1 } })
  })

  it('open a random item with 0 in the number box, so choosing custom is not random again', () => {
    const random: Step = { kind: 'throw', item: -1, amount: { mode: 'once', count: 1 }, damage: 0 }
    expect(toForm(random)).toMatchObject({ what: 'random', idx: 0 })
    expect(toStep({ ...toForm(random), what: 'custom' })).toMatchObject({ item: 0 })
  })

  it('count the seconds an interaction keeps sending', () => {
    expect(runSeconds([{ kind: 'action', action: 'spin' }])).toBe(0)
    expect(
      runSeconds([
        { kind: 'food', item: -1, amount: { mode: 'for_seconds', seconds: 10, per_second: 2 }, damage: 1 },
        { kind: 'timed', effect: 'fire', seconds: 5 },
        { kind: 'throw', item: 0, amount: { mode: 'for_seconds', seconds: 3, per_second: 1 }, damage: 0 },
      ]),
    ).toBe(13)
  })
})
