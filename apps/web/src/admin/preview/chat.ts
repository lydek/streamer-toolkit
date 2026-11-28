// Example data for the chat pages drawn ahead of their backend, as the prototype shows them. Each page imports this
// under a literal `if (import.meta.env.DEV)`, so a release build leaves it out.

/** 聊天過濾: the first blocked terms, and how many more there are. */
export const terms = ['廣告字詞', '買粉', '*爆雷*']
export const moreTerms = 9

/** 聊天過濾: domains links may point to. */
export const allowedUrls = ['twitch.tv', 'clips.twitch.tv', 'youtube.com', 'youtu.be']

/** 聊天過濾: what the rules caught lately (rule and action as the page's own keys). */
export const recent = [
  { at: '21:35', viewer: 'spam_bot_9', message: '便宜買粉 加我…', rule: 'terms', action: 'ban', duration: 0, unit: 'm' },
  { at: '21:12', viewer: '小雨', message: '哈哈哈哈哈哈哈哈哈哈', rule: 'repeats', action: 'timeout', duration: 1, unit: 'm' },
]

/** 字幕: the microphone picked. */
export const mic = '麥克風（USB Audio）'
