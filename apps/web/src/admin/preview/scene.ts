// Example data for the scene and avatar pages drawn ahead of their backend, as the prototype shows them. Each page
// imports this under a literal `if (import.meta.env.DEV)`, so a release build leaves it out.

/** 換裝: veadotube mini's outfits and the reward that picks one. */
export const outfits = ['制服', '睡衣', '泳裝', '貓咪裝']
export const outfitReward = '換衣服（500 點）'

/** 目標: a Twitch goal and the streamer's own. */
export const goals = [
  { name: '訂閱目標', now: 31, target: 50, shown: '31 / 50', note: 'Twitch 目標 · 達成時放煙火特效' },
  { name: '小奇點目標：換新麥克風', now: 2400, target: 10000, shown: '2.4K / 10K', note: '自己設定 · 本月' },
]
