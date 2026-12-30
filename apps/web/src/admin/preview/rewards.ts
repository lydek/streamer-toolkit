// Example data for the reward drawer drawn ahead of its backend, as the prototype shows it. The page imports this under a
// literal `if (import.meta.env.DEV)`, so a release build leaves it out.
import type { Binding } from '../rewardBindings'

/** By reward ID (the prototype's), actions no page lists for it yet: a sound combo, a counter bound to a reward. */
export const bindings: Record<string, Binding[]> = {
  'r-cat': [{ id: 'r-cat:soundCombo', kind: 'soundCombo', enabled: true, value: 'combo-clap' }],
  'r-water': [{ id: 'r-water:counter', kind: 'counter', enabled: false, value: 'c1' }],
}
