// Example data for the viewer pages drawn ahead of their backend, as the prototype shows them. Each page imports this
// under a literal `if (import.meta.env.DEV)`, so a release build leaves it out.

/** 揪團: followed channels live now. */
export const liveChannels = [
  { login: 'pianocat', category: '唱歌', viewers: 32 },
  { login: 'nightowl_tw', category: '遊戲', viewers: 18 },
  { login: 'momo_0802', category: '雜談', viewers: 9 },
]
/** 感謝名單: this stream, by kind (the page's own keys), with the names shown. */
export const credits: Record<string, { count: number; names: string }> = {
  raids: { count: 1, names: 'nightowl_tw（12 人）' },
  subs: { count: 5, names: '阿凱、莓莓、小雨、橘子、路人甲' },
  bits: { count: 2, names: '莓莓（100）、阿凱（1,100）' },
  follows: { count: 3, names: '新朋友、cat_lover、momo_0802' },
  redemptions: { count: 9, names: '小魚、橘子、阿凱⋯' },
  songs: { count: 6, names: '小魚、橘子、阿凱、莓莓⋯' },
  chatters: { count: 3, names: '小魚（212 則）、阿凱、莓莓' },
}
export const creditsTotal = 27
