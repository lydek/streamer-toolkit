// Example data for the viewer pages drawn ahead of their backend, as the prototype shows them. Each page imports this
// under a literal `if (import.meta.env.DEV)`, so a release build leaves it out.

/** 觀眾清單: the first page of viewers (roles as shown, the test account flagged). */
export const viewers = [
  { name: '小魚', login: 'fish_tw', roles: ['訂閱者', '繪師'], checkins: 47, guessed: 3, lastSeen: '今天' },
  { name: '阿凱', login: 'kai_0921', roles: ['管理員'], checkins: 30, guessed: 0, lastSeen: '今天' },
  { name: '莓莓', login: 'berry_b', roles: ['VIP', '老觀眾'], checkins: 13, guessed: 1, lastSeen: '11/16' },
  { name: 'test_bot_01', login: 'test_bot_01', roles: ['測試帳號'], checkins: 5, guessed: 0, lastSeen: '11/10' },
]
export const viewerPages = 16

/** 自訂身分組: name, colour, how many viewers, shown in chat. */
export const groups = [
  { name: '繪師', color: '#f472b6', count: 2, inChat: true },
  { name: '老觀眾', color: '#facc15', count: 18, inChat: true },
  { name: '剪輯師', color: '#60a5fa', count: 1, inChat: false },
]

/** 揪團: followed channels live now. */
export const liveChannels = [
  { login: 'pianocat', category: '唱歌', viewers: 32 },
  { login: 'nightowl_tw', category: '遊戲', viewers: 18 },
  { login: 'momo_0802', category: '雜談', viewers: 9 },
]
