// 設定檔 as the single-file prototype drew them. Shared by the top bar, home's 今天播 and 設定 › 設定檔.
import { reactive } from 'vue'
import { at as pick, grow, name } from '../../many'

export interface Profile {
  name: string
  songs: string
  checkin: string
  counter: string
  tiles: string
  keys: string
  music: string
}

/** What a profile holds, as the comparison table lists it. */
export const PROFILE_ROWS = [['點歌', 'songs'], ['打卡', 'checkin'], ['計數器', 'counter'], ['首頁磚', 'tiles'], ['快速鍵', 'keys'], ['背景音樂', 'music']] as const

export const profiles = reactive({
  // `?many`: up to 30, to see the profile menu and table with a long list.
  list: grow<Profile>(
    [
      { name: '預設', songs: '開', checkin: '開', counter: '關', tiles: '10 塊', keys: '3 個', music: '不指定' },
      { name: '唱歌台', songs: '開', checkin: '開', counter: '關', tiles: '8 塊', keys: '7 個', music: '聊天時段' },
      { name: '遊戲台', songs: '關', checkin: '開', counter: '開', tiles: '6 塊', keys: '5 個', music: '遊戲 BGM' },
    ],
    30,
    (i) => ({ name: name(i), songs: pick(['開', '關'], i), checkin: '開', counter: pick(['關', '開'], i), tiles: `${6 + (i % 5)} 塊`, keys: `${i % 8} 個`, music: '不指定' }),
  ),
  active: '唱歌台',
  previous: '',
  /** What the last switch did, shown with 復原 until closed; `''`: nothing to show. */
  done: '',
})

/** Features by name, the rest only as what changed. */
function changes(from: Profile, to: Profile) {
  const differs = PROFILE_ROWS.filter(([, key]) => from[key] !== to[key])
  const features = differs.filter(([, key]) => to[key] === '開' || to[key] === '關').map(([label, key]) => (to[key] === '開' ? '開啟' : '關閉') + label)
  const rest = differs.filter(([, key]) => to[key] !== '開' && to[key] !== '關').map(([label]) => label)
  return [features.join('、'), rest.length ? `${rest.join('、')}${features.length ? '也' : ''}換了` : ''].filter(Boolean).join('；')
}

/** Switches and returns what to say; `''` when it already was the one in use. */
export function useProfile(name: string): string {
  const from = profiles.list.find((p) => p.name === profiles.active)
  const to = profiles.list.find((p) => p.name === name)
  if (!to || to === from) return ''
  profiles.previous = profiles.active
  profiles.active = name
  profiles.done = `已切換到「${name}」：${(from && changes(from, to)) || '內容相同'}。`
  return profiles.done
}

export function undoProfile() {
  if (profiles.list.some((p) => p.name === profiles.previous)) profiles.active = profiles.previous
  profiles.done = ''
}
