// What home draws that no Host operation answers yet, as the single-file prototype had it. Moving a screen back into
// the app replaces each of these with real data; none of this goes along.
import type { components } from '../../../src/api/schema'

/** 下播後 while the faked stream is still live: the last stream's summary. */
export const DEMO_ENDED: components['schemas']['StreamSummary'] = {
  startedAt: new Date(2026, 10, 18, 19, 58).toISOString(),
  endedAt: new Date(2026, 10, 18, 22, 39).toISOString(),
  endedSinceLaunch: false,
  peakViewers: 58, follows: 3, subs: 5, bits: 1200, raids: 1, redemptions: 42, chatMessages: 1204, firstChats: 8, alerts: 6,
}
// The 準備中 card counts down to the start of the stream; the break card has its own time.
export const STANDBY_UNTIL = '20:00'
// The title of the last stream, which the one now set differs from.
export const LAST_TITLE = '【雜談】今天聊什麼'
export const SONGS_SUNG = 14
export const SONG_LIST = { songs: 128, ready: 5, queued: 5 }
export const NEW_VIEWERS_TODAY = 8
export const NEW_VIEWERS = [
  { name: '新朋友', first: true, at: '21:32' },
  { name: '橘子', first: false, at: '20:58' },
]
