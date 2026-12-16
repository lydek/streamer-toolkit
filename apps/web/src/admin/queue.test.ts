import { describe, expect, it } from 'vitest'
import { i18n } from '../i18n'
import { QUEUE_STAGES, subjectText, waitMs, withStage } from './queue'

const t = i18n.global.t

const start = Date.parse('2026-11-19T10:00:00.000Z')

describe('waitMs', () => {
  it('adds what is left of the one playing to every waiting item and its gap', () => {
    const status = {
      stage: 'alerts' as const,
      current: {
        stage: 'alerts' as const,
        subject: { kind: 'alert' as const, alert: 'follow', viewer: 'Fan' },
        showMs: 6000,
        startedAt: '2026-11-19T10:00:00.000Z',
        problem: null,
      },
      waiting: [
        { stage: 'checkin' as const, subject: { kind: 'card' as const, viewer: 'Fish', stamps: 7, slots: 10 }, showMs: 5000, onAir: true },
        { stage: 'sound' as const, subject: { kind: 'sound' as const, sound: 'Bell', viewer: 'Kai' }, showMs: 1500, onAir: true },
      ],
      gapMs: 1000,
    }
    // 2 s into the alert: 5 s of it and its gap left, then 6 s and 2.5 s.
    expect(waitMs(status, start + 2000)).toBe(5000 + 6000 + 2500)
    // A late status never counts the one playing below zero.
    expect(waitMs({ ...status, waiting: [] }, start + 60_000)).toBe(0)
  })

  it('is zero for an empty or unknown queue', () => {
    expect(waitMs(undefined, start)).toBe(0)
    expect(waitMs({ stage: 'alerts', current: null, waiting: [], gapMs: 1000 }, start)).toBe(0)
  })
})

describe('subjectText', () => {
  it('names a reward video with who redeemed it', () => {
    expect(subjectText({ kind: 'media', media: '貓咪跳舞', viewer: '橘子' })).toBe(t('queue.item.media', { media: '貓咪跳舞', viewer: '橘子' }))
  })
})

describe('withStage', () => {
  const idle = (stage: (typeof QUEUE_STAGES)[number]) => ({ stage, current: null, waiting: [], gapMs: 1000 })

  it('keeps the latest status of each stage, in the order the page lists them', () => {
    let queues = withStage(undefined, idle('sound'))
    queues = withStage(queues, idle('alerts'))
    queues = withStage(queues, { ...idle('sound'), gapMs: 500 })
    expect(queues.map((q) => [q.stage, q.gapMs])).toEqual([
      ['alerts', 1000],
      ['sound', 500],
    ])
  })
})
