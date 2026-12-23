// The folder journeys.mjs writes to: only what an earlier walk left there is ever removed.
import { existsSync, mkdirSync, readdirSync, rmSync } from 'node:fs'
import { resolve } from 'node:path'

const REPORT = 'journeys.json'

/** Stops before anything is built when the folder holds something else. */
export function checkOut(out) {
  if (existsSync(out) && readdirSync(out).length && !existsSync(resolve(out, REPORT))) throw new Error(`--out is not an earlier report, so nothing was written: ${out}`)
}

/** Makes `shots`, without the pictures an earlier walk took; any other file in it stays. */
export function clearShots(out, ids) {
  const ours = new RegExp(`^(case|${ids.join('|')})(-\\d+){1,2}\\.jpg$`)
  const shots = resolve(out, 'shots')
  mkdirSync(shots, { recursive: true })
  for (const file of readdirSync(shots)) if (ours.test(file)) rmSync(resolve(shots, file))
}
