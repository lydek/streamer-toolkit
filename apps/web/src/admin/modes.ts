// 模式: what a saved mode says it does, and what it names that is no longer there.
import limits from '../api/limits.json'
import type { Schemas } from './api'
import { formatList } from '../format'

export type Mode = Schemas['Mode']
export type ModeSource = Schemas['ModeSource']
export type Playlist = { id: string; name: string }

export const MAX_MODES = limits.modes.maxModes

/** OBS's volume as a mode keeps it: to 0.1 dB and within what can be set. */
export const modeDb = (volumeDb: number) => Math.min(limits.modes.volumeDbMax, Math.max(limits.modes.volumeDbMin, Math.round(volumeDb * 10) / 10))

/** A source's place in its scene: its group (`''` for none) and name. */
export const sourceKey = (group: string | null | undefined, name: string) => JSON.stringify([group ?? '', name])

/** Every source key a scene's items have, group children included. */
export const sceneSources = (items: Schemas['SceneItem'][]) =>
  new Set(items.flatMap((i) => [sourceKey(null, i.source), ...(i.children ?? []).map((c) => sourceKey(i.source, c.source))]))

export interface Missing {
  kind: 'scene' | 'source' | 'input' | 'playlist'
  name: string
}

/** `obs` is judged only while connected (it reports a scene), `playlists` once they were read. */
export function missingIn(mode: Mode, obs: Schemas['StreamingState'] | undefined, playlists: Playlist[] | undefined): Missing[] {
  const missing: Missing[] = []
  if (obs?.scene != null) {
    const scene = obs.scenes.find((s) => s.name === mode.scene)
    if (!scene) missing.push({ kind: 'scene', name: mode.scene })
    else {
      const there = sceneSources(scene.items)
      for (const s of mode.sources) if (!there.has(sourceKey(s.group, s.name))) missing.push({ kind: 'source', name: s.name })
    }
    for (const a of mode.audio) if (!obs.inputs.some((i) => i.name === a.input)) missing.push({ kind: 'input', name: a.input })
  }
  const music = mode.music
  if (playlists && music?.action === 'play' && !playlists.some((p) => p.id === music.playlist))
    missing.push({ kind: 'playlist', name: music.name })
  return missing
}

/**
 * A new mode that keeps the program as it is now: the scene on air, each of its sources shown or hidden (left alone
 * when same-named items differ), and OBS's audio devices and `mic`, muted or at their volume.
 */
export function capturedMode(obs: Schemas['StreamingState'], mic: string | null): Mode {
  const sources = new Map<string, { group: string | null; name: string; shown: boolean | null }>()
  const see = (group: string | null, item: Schemas['SceneItem']) => {
    const key = sourceKey(group, item.source)
    const seen = sources.get(key)
    if (!seen) sources.set(key, { group, name: item.source, shown: item.enabled })
    else if (seen.shown !== item.enabled) seen.shown = null
  }
  for (const item of obs.scenes.find((s) => s.name === obs.scene)?.items ?? []) {
    see(null, item)
    for (const child of item.children ?? []) see(item.source, child)
  }
  return {
    id: '',
    name: '',
    icon: 'microphone',
    scene: obs.scene ?? '',
    sources: [...sources.values()].flatMap((s) => (s.shown === null ? [] : [{ group: s.group, name: s.name, shown: s.shown }])),
    audio: obs.inputs
      .filter((i) => i.global || i.name === mic)
      .map((i) => ({ input: i.name, volume_db: i.muted ? null : modeDb(i.volumeDb ?? 0) })),
    music: null,
    break_card: null,
    chat: null,
    clips: null,
    rewards: null,
  }
}

type T = (key: string, named?: Record<string, unknown>) => string

/** The card's lines: the scene and its sources, then sound and music, then what else it does. */
export function summaryOf(mode: Mode, playlists: Playlist[] | undefined, t: T): string[] {
  const shown = mode.sources.filter((s) => s.shown).length
  const hidden = mode.sources.length - shown
  const counts = [shown && t('modes.line.show', { n: shown }), hidden && t('modes.line.hide', { n: hidden })].filter(Boolean)
  const scene = t('modes.line.scene', { scene: mode.scene })
  const lines = [counts.length ? `${scene} · ${t('modes.line.sources', { list: formatList(counts) })}` : scene]

  const sound = mode.audio.map((a) =>
    a.volume_db === null
      ? t('modes.line.mute', { input: a.input })
      : t('modes.line.volume', { input: a.input, db: String(a.volume_db).replace('-', '−') }),
  )
  const music = mode.music
  if (music?.action === 'stop') sound.push(t('modes.line.musicStop'))
  if (music?.action === 'play') {
    const name = playlists?.find((p) => p.id === music.playlist)?.name ?? music.name
    sound.push(t('modes.line.musicPlay', { name }))
  }
  if (sound.length) lines.push(sound.join(' · '))
  if (mode.clips) lines.push(t(`modes.line.clips.${mode.clips}`))
  if (mode.rewards) lines.push(t(`modes.line.rewards.${mode.rewards}`))
  const card = mode.break_card
  if (card?.action === 'show') lines.push(t('modes.line.cardShow', { n: card.minutes }))
  if (card?.action === 'hide') lines.push(t('modes.line.cardHide'))
  if (mode.chat) lines.push(t('modes.line.chat', { text: mode.chat }))
  return lines
}
