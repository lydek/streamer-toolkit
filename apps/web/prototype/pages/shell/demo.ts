// What home draws that no Host operation answers yet, as the single-file prototype had it. Moving a screen back into
// the app replaces each of these with real data; none of this goes along.
import type { components } from '../../../src/api/schema'

/** 下播後 while the faked stream is still live: the last stream's summary. */
export const DEMO_ENDED: components['schemas']['StreamSummary'] = {
  startedAt: new Date(2026, 10, 18, 19, 58).toISOString(),
  endedAt: new Date(2026, 10, 18, 22, 39).toISOString(),
  endedSinceLaunch: false,
  peakViewers: 58, follows: 3, subs: 5, bits: 1200, raids: 1, redemptions: 42, chatMessages: 1204, firstChats: 8, alerts: 6, songsSung: 14,
  // Still the title set now (stream-info/fake.ts): 開播前檢查 says so until 直播資訊 saves another.
  title: '【唱歌】週二點歌夜 🎤 !點歌 開放中',
}
