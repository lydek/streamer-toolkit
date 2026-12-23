import { expect, it } from 'vitest'
import HOST from '../../../../crates/host/src/overlay.rs?raw'
import { OVERLAY_READS } from './overlayReads'

it('passes a preview what its overlay reads from the Host, but for reward videos', () => {
  const constant = (name: string) => HOST.match(new RegExp(`const ${name}: &str = "([^"]+)"`))?.[1]
  const reads = (kind: string) => {
    const list = HOST.match(new RegExp(`Self::${kind} => &\\[([^\\]]*)\\]`))![1]!
    return [...list.matchAll(/"([^"]+)"|([A-Z]+)/g)].map(([, name, shared]) => name ?? constant(shared!)).filter((name) => name !== 'screen.media')
  }
  expect({ chat: reads('Chat'), alerts: reads('Alerts'), checkin: reads('Checkin') }).toEqual(OVERLAY_READS)
})
