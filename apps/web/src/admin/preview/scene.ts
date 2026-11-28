// Example data for the scene and avatar pages drawn ahead of their backend, as the prototype shows them. Each page
// imports this under a literal `if (import.meta.env.DEV)`, so a release build leaves it out.

/** 模式: what each mode switches, as the prototype's summary lines. */
export const modes = [
  {
    name: '唱歌',
    active: true,
    lines: ['場景「唱歌」· 顯示 6 個、隱藏 2 個來源', '麥克風 開 · 桌面音效 −12 dB · 背景音樂 停止', '暫停 Clip 播放', '聊天室發「開始唱歌囉！可以點歌了」'],
  },
  { name: '聊天', active: false, lines: ['場景「聊天」', '背景音樂「聊天時段」', '點歌獎勵暫停'] },
  { name: '休息', active: false, lines: ['場景「休息中」· 麥克風靜音', '顯示休息中卡片（倒數 10 分鐘）', '聊天室發「休息一下，馬上回來」'] },
]

/** 3D 形象: each app's connection line. */
export const avatarApps: Record<string, string> = {
  vtuberPlus: '已連線 · ws://127.0.0.1:3000',
  vseeface: 'VMC 送往 127.0.0.1:39539 · 無法確認是否收到',
}
/** 3D 形象: VTuber Plus interactions (name, action, item, count). */
export const avatarItems = [
  { name: '丟枕頭', action: 'VTP_Throw', item: '#10 枕頭', count: '10' },
  { name: '掉花瓣', action: 'VTP_Drop', item: '#3 花瓣', count: '—' },
  { name: '戴貓耳', action: 'VTP_Prop', item: '#1 貓耳', count: '—' },
]

/** 跳跳: the microphone, and the image sets (the first in use). */
export const mic = '麥克風（USB Audio）'
export const micSets = [
  { name: '平常', active: true },
  { name: '聖誕節', active: false },
]

/** 換裝: veadotube mini's outfits and the reward that picks one. */
export const outfits = ['制服', '睡衣', '泳裝', '貓咪裝']
export const outfitReward = '換衣服（500 點）'

/** 目標: a Twitch goal and the streamer's own. */
export const goals = [
  { name: '訂閱目標', now: 31, target: 50, shown: '31 / 50', note: 'Twitch 目標 · 達成時放煙火特效' },
  { name: '小奇點目標：換新麥克風', now: 2400, target: 10000, shown: '2.4K / 10K', note: '自己設定 · 本月' },
]
