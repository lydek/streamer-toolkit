import { expect, it } from 'vitest'
import { BUILT_IN, builtIn } from './rehearsal'

// The Host refuses a step whose `at` is not a whole number of milliseconds (crates/host/src/rehearsal.rs).
it('starts every built-in step on a whole millisecond', () => {
  for (const id of BUILT_IN) {
    for (const slots of [1, 5, 10, 20]) {
      for (const step of builtIn(id, slots).steps) expect(Number.isInteger(step.at), `${id} at ${step.at}`).toBe(true)
    }
  }
})
