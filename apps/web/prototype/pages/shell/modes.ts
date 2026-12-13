// 模式 as the single-file prototype drew them: the top bar's mode switcher and the pre-stream check until they read the app's modes.
import { reactive } from 'vue'

export type Audio = [state: 'keep' | 'mute' | 'on', db?: number]
export type Change = 'keep' | 'on' | 'off'

export interface Mode {
  name: string
  icon: string
  /** What the card says it does. */
  lines: string[]
  /** A saved source its scene no longer has. */
  missing?: string
  scene: string
  /** Sources it shows (`true`) or hides; the rest stay as they are. */
  sources: Record<string, boolean>
  mic: Audio
  desk: Audio
  music: string
  /** The break card: shown, taken down, or left alone. */
  rest: Change
  minutes: number
  chat: string
  clips: Change
  rewards: Change
}

const base = { sources: {}, mic: ['keep'], desk: ['keep'], music: 'keep', rest: 'keep', minutes: 10, chat: '', clips: 'keep', rewards: 'keep' } satisfies Partial<Mode>

export const modes = reactive({
  active: '唱歌',
  list: [
    {
      ...base,
      name: '唱歌',
      icon: 'pi pi-microphone',
      scene: '唱歌',
      lines: ['場景「唱歌」· 顯示 1 個、隱藏 1 個來源', '麥克風 開 · 桌面音訊 −12 dB · 背景音樂 停止', '暫停 Clip 播放', '聊天室發「開始唱歌囉！可以點歌了」'],
      sources: { '聊天室 Overlay': true, '警語 Overlay': false },
      mic: ['on', 0],
      desk: ['on', -12],
      music: 'stop',
      clips: 'off',
      chat: '開始唱歌囉！可以點歌了',
    },
    {
      ...base,
      name: '聊天',
      icon: 'pi pi-comments',
      scene: '聊天',
      lines: ['場景「聊天」· 顯示 1 個來源', '背景音樂「聊天時段」', '休息卡片 收起', '暫停點歌獎勵'],
      missing: '角色貼紙',
      sources: { 角色貼紙: true },
      music: '聊天時段',
      rest: 'off',
      rewards: 'off',
    },
    {
      ...base,
      name: '休息',
      icon: 'pi pi-moon',
      scene: '休息中',
      lines: ['場景「休息中」· 麥克風靜音', '顯示休息卡片（倒數 10 分鐘）', '聊天室發「休息一下，馬上回來」'],
      mic: ['mute'],
      rest: 'on',
      chat: '休息一下，馬上回來',
    },
  ] as Mode[],
})
