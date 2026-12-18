// The old prototype's demo shortcuts. The contract has no hotkey operation yet, so they live here, in memory.
import { reactive, ref } from 'vue'
import { at, grow, word } from '../../many'

/** The demo's scenes, modes, sounds and counters, by target group. */
export const TARGETS = {
  scene: ['開場', '遊戲畫面', '遊戲畫面（小窗）', '聊天', '唱歌', '唱歌（無鏡頭）', '畫畫', '合作連線', '比賽畫面', '休息中', '技術問題', '結尾', '結尾名單', '測試用'],
  mode: ['唱歌', '聊天', '休息'],
  sound: ['歡呼', '拍手'],
  counter: ['抽獎次數', '被抓包'],
}

/** The target group and the module each action needs, as the old prototype's ACTIONS. */
export const ACTIONS = {
  scene: { module: 'scene', group: 'scene' },
  mode: { module: 'scene', group: 'mode' },
  bgmToggle: { module: 'bgm' },
  bgmNext: { module: 'bgm' },
  soundPlay: { module: 'sound', group: 'sound' },
  soundStop: { module: 'sound' },
  counterUp: { module: 'counter', group: 'counter' },
  counterDown: { module: 'counter', group: 'counter' },
  rewardsPause: { module: 'rewards' },
  rewardsResume: { module: 'rewards' },
} as const satisfies Record<string, { module: string; group?: keyof typeof TARGETS }>

export type Action = keyof typeof ACTIONS

export interface Hotkey {
  /** `unlock` is the fixed row of the always-on-top chat: it can be changed, never deleted. */
  action: Action | 'unlock'
  target?: string
  combo: string
  /** Another program holds the combination. */
  taken?: boolean
  /** The last press failed. */
  failed?: boolean
}

export const hotkeys = reactive<Hotkey[]>(grow<Hotkey>([
  { action: 'scene', target: '休息中', combo: 'Ctrl+Alt+1' },
  { action: 'bgmToggle', combo: 'Ctrl+Alt+P' },
  { action: 'bgmNext', combo: 'Ctrl+Alt+N', taken: true },
  { action: 'counterUp', target: '抽獎次數', combo: 'Ctrl+Alt+D' },
  { action: 'scene', target: '結尾', combo: 'Ctrl+Alt+9', failed: true },
  { action: 'soundPlay', target: '歡呼', combo: 'Ctrl+Alt+S' },
  { action: 'rewardsPause', combo: 'Ctrl+Alt+R' },
  { action: 'unlock', combo: 'Ctrl+Shift+L' },
], Infinity, (i) => ({ action: at(['scene', 'soundPlay', 'counterUp', 'counterDown'] as const, i), target: word(i), combo: `Ctrl+Alt+Shift+F${i}` })))

export const hotkeysOn = ref(true)

export const moduleOf = (key: Hotkey) => (key.action === 'unlock' ? undefined : ACTIONS[key.action].module)

export function hotkeyLabel(t: (key: string, named?: Record<string, string>) => string, key: Hotkey): string {
  if (key.action === 'counterUp' || key.action === 'counterDown') return t(`hotkeys.actions.${key.action}`, { target: key.target ?? '' })
  const action = t(`hotkeys.actions.${key.action}`)
  return key.target ? t('hotkeys.withTarget', { action, target: key.target }) : action
}
