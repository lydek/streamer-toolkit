// 設定檔 as the single-file prototype drew them. Shared by the top bar, home's 今天播 and 設定 › 設定檔.
import { reactive } from 'vue'
import { i18n } from '../../../src/i18n'
import { at as pick, grow, name } from '../../many'

const t = i18n.global.t

export interface Values {
  songs: boolean
  checkin: boolean
  counter: boolean
  tiles: number
  keys: number
  /** `null`: none picked. */
  music: string | null
}

/** A profile's name, its values, and each value as the comparison table words it. */
export interface Profile extends Readonly<Record<keyof Values, string>> {
  name: string
  values: Values
}

const onOff = (on: boolean) => t(on ? 'profiles.on' : 'profiles.off')
const profile = (name: string, values: Values): Profile => ({
  name,
  values,
  get songs() {
    return onOff(this.values.songs)
  },
  get checkin() {
    return onOff(this.values.checkin)
  },
  get counter() {
    return onOff(this.values.counter)
  },
  get tiles() {
    return t('profiles.tilesCount', { n: this.values.tiles })
  },
  get keys() {
    return t('profiles.keysCount', { n: this.values.keys })
  },
  get music() {
    return this.values.music ?? t('profiles.musicNone')
  },
})

/** What a profile holds, as the comparison table lists it. */
export const PROFILE_ROWS = [
  [t('modules.names.songs'), 'songs'],
  [t('modules.names.checkin'), 'checkin'],
  [t('modules.names.counter'), 'counter'],
  [t('profiles.tiles'), 'tiles'],
  [t('profiles.keys'), 'keys'],
  [t('profiles.music'), 'music'],
] as const

export const profiles = reactive({
  // `?many`: up to 30, to see the profile menu and table with a long list.
  list: grow<Profile>(
    [
      profile('預設', { songs: true, checkin: true, counter: false, tiles: 10, keys: 3, music: null }),
      profile('唱歌台', { songs: true, checkin: true, counter: false, tiles: 8, keys: 7, music: '聊天時段' }),
      profile('遊戲台', { songs: false, checkin: true, counter: true, tiles: 6, keys: 5, music: '遊戲 BGM' }),
    ],
    30,
    (i) => profile(name(i), { songs: pick([true, false], i), checkin: true, counter: pick([false, true], i), tiles: 6 + (i % 5), keys: i % 8, music: null }),
  ),
  active: '唱歌台',
  previous: '',
  /** What the last switch did, shown with 復原 until closed; `''`: nothing to show. */
  done: '',
})

/** Features by name, the rest only as what changed. */
function changes(from: Profile, to: Profile) {
  const differs = PROFILE_ROWS.filter(([, key]) => from.values[key] !== to.values[key])
  const features = differs.flatMap(([label, key]) => {
    const on = to.values[key]
    return typeof on === 'boolean' ? [t(on ? 'profiles.turnedOn' : 'profiles.turnedOff', { name: label })] : []
  })
  const rest = differs.filter(([, key]) => typeof to.values[key] !== 'boolean').map(([label]) => label)
  const changed = rest.length ? t(features.length ? 'profiles.alsoChanged' : 'profiles.changed', { what: rest.join('、') }) : ''
  return [features.join('、'), changed].filter(Boolean).join('；')
}

/** Switches and returns what to say; `''` when it already was the one in use. */
export function useProfile(name: string): string {
  const from = profiles.list.find((p) => p.name === profiles.active)
  const to = profiles.list.find((p) => p.name === name)
  if (!to || to === from) return ''
  profiles.previous = profiles.active
  profiles.active = name
  profiles.done = t('profiles.switched', { name, what: (from && changes(from, to)) || t('profiles.sameContent') })
  return profiles.done
}

export function undoProfile() {
  if (profiles.list.some((p) => p.name === profiles.previous)) profiles.active = profiles.previous
  profiles.done = ''
}
