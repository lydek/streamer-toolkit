// Global shortcuts (設定 › 快速鍵): what an action is called, which feature it belongs to, and reading and saving them.
import { useToast } from 'openvue/usetoast'
import { ref, watch } from 'vue'
import { errorMessage, i18n } from '../i18n'
import { soundLabel } from './combo'
import { ApiError, type Schemas, api, client } from './api'
import { profileWrite, useProfiles } from './profiles'
import { errorToast } from './toasts'

export type Hotkey = Schemas['HotkeyView']
export type HotkeyAction = Schemas['HotkeyAction']

/** The module whose switch turns each action off (crates/host/src/hotkeys.rs `module_of`). */
export const ACTION_MODULE: Record<HotkeyAction['kind'], string> = {
  scene: 'scene',
  mode: 'scene',
  bgmToggle: 'bgm',
  bgmNext: 'bgm',
  soundPlay: 'sound',
  soundStop: 'sound',
  counterUp: 'counter',
  counterDown: 'counter',
  rewardsPause: 'rewards',
  rewardsResume: 'rewards',
}

/** What an action picks. Each is also the name of the action's field that holds it. */
export type TargetGroup = 'scene' | 'mode' | 'sound' | 'counter'
export const TARGET_GROUP: Partial<Record<HotkeyAction['kind'], TargetGroup>> = {
  scene: 'scene',
  mode: 'mode',
  soundPlay: 'sound',
  counterUp: 'counter',
  counterDown: 'counter',
}
/** The saved modes, sounds and counters; a group not read yet is left out. */
export type Targets = Partial<Record<Exclude<TargetGroup, 'scene'>, { value: string; label: string }[]>>

/** The code of the error a press would get because the action's mode, sound or counter is deleted. */
const DELETED = { mode: 'modes.not_found', sound: 'sound.not_found', counter: 'counter.not_found' }

const targetOf = (action: HotkeyAction, group: TargetGroup) => (action as Partial<Record<TargetGroup, string>>)[group] ?? ''

export const newAction = (kind: HotkeyAction['kind'], target = ''): HotkeyAction => {
  const group = TARGET_GROUP[kind]
  return { kind, ...(group && { [group]: target }) } as HotkeyAction
}

export function missingTarget(action: HotkeyAction, targets: Targets): string | undefined {
  const group = TARGET_GROUP[action.kind]
  if (!group || group === 'scene') return
  const known = targets[group]
  return known && !known.some((k) => k.value === targetOf(action, group)) ? DELETED[group] : undefined
}

type T = (key: string, named?: Record<string, string>) => string

export function hotkeyLabel(t: T, action: HotkeyAction, targets: Targets = {}): string {
  const name = `hotkeys.actions.${action.kind}`
  const group = TARGET_GROUP[action.kind]
  if (!group) return t(name)
  const id = targetOf(action, group)
  // A scene is stored by name; the rest by ID, which means nothing to the broadcaster once it is gone.
  const target = group === 'scene' ? id : (targets[group]?.find((k) => k.value === id)?.label ?? t(`hotkeys.targets.${group}`))
  return group === 'counter' ? t(name, { target }) : t('hotkeys.withTarget', { action: t(name), target })
}

export function useHotkeyTargets() {
  const targets = ref<Targets>({})
  /** Each list on its own: one that cannot be read keeps what it had. */
  async function load() {
    const read = async (group: keyof Targets, list: Promise<{ value: string; label: string }[]>) => {
      const items = await list
      // Spread after the wait: the other lists arrive in between.
      targets.value = { ...targets.value, [group]: items }
    }
    await Promise.allSettled([
      read('mode', api(client.GET('/api/admin/modes')).then((l) => l.modes.map((m) => ({ value: m.id, label: m.name })))),
      read('sound', api(client.GET('/api/admin/sounds')).then((l) => l.sounds.map((s) => ({ value: s.id, label: soundLabel(s, i18n.global.t) })))),
      read('counter', api(client.GET('/api/admin/counters')).then((l) => l.map((c) => ({ value: c.id, label: c.name })))),
    ])
  }
  return { targets, load }
}

/** A row's keys as the dialog knows them; `unlock` is the pinned chat window's. */
export interface Keys {
  id: string
  combo: string
  name: string
}
export const UNLOCK = 'unlock'

export const unlockKeys = (t: T, view: Schemas['HotkeysView']): Keys => ({ id: UNLOCK, combo: view.unlock.combo, name: t('hotkeys.actions.unlock') })

/** Every combination in use. */
export const usedKeys = (t: T, view: Schemas['HotkeysView'], targets: Targets): Keys[] => [
  ...view.bindings.map((k) => ({ id: k.id, combo: k.combo, name: hotkeyLabel(t, k.action, targets) })),
  unlockKeys(t, view),
]

export const storedHotkey = (k: Hotkey) => ({ id: k.id, combo: k.combo, action: k.action })

export function useHotkeys() {
  const toast = useToast()
  const view = ref<Schemas['HotkeysView']>()
  const saving = ref(false)
  // A read that started before a save answers with the old list.
  let version = 0

  async function load() {
    const read = version
    const now = await api(client.GET('/api/admin/hotkeys'))
    if (read === version) view.value = now
  }

  const report = (e: unknown) => {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
  }

  // The list belongs to the profile: the one on screen must not be saved into the one switched to.
  const profiles = useProfiles()
  watch(
    () => profiles.switches,
    () => {
      version++
      view.value = undefined
      // Nothing else reads it again on the chat window's page: once more, then say why it stays empty.
      void load()
        .catch(load)
        .catch(report)
    },
  )

  /** Saves only what `change` names; `true` when the Host took it. */
  async function save(change: Partial<Schemas['HotkeysBody']>): Promise<boolean> {
    // Every control that saves is disabled meanwhile.
    if (saving.value) return false
    // A switch dropped the list and the new one is not read: still under way, or the reading failed.
    if (!view.value) {
      report(new ApiError(profiles.busy ? 'profiles.switching' : 'hotkeys.unreadable'))
      return false
    }
    saving.value = true
    version++
    try {
      view.value = await profileWrite(() => api(client.PUT('/api/admin/hotkeys', { body: change })))
      return true
    } catch (e) {
      report(e)
      return false
    } finally {
      version++
      saving.value = false
    }
  }

  return { view, saving, load, save }
}
