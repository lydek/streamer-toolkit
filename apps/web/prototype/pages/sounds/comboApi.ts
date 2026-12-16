// Prototype-only: the combo calls, by hand because the contract has no combo paths yet (the typed client rejects them).
import { ApiError } from '../../../src/admin/api'
import type { Combo, Step } from './combo'

export type ComboBody = { label: string; volume: number; steps: Step[] }

/** Creates the combo, or saves `id`; throws the Host's error code like `api()` does. */
export async function saveCombo(id: string | undefined, body: ComboBody): Promise<Combo> {
  const response = await fetch(id ? `/api/admin/sounds/combos/${encodeURIComponent(id)}` : '/api/admin/sounds/combos', {
    method: id ? 'PUT' : 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  })
  const data = await response.json().catch(() => ({}))
  if (!response.ok) throw new ApiError(typeof data.code === 'string' ? data.code : `http.${response.status}`)
  return data as Combo
}
