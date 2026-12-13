// Global shortcuts (設定 › 快速鍵): what an action is called, which feature it belongs to, and reading and saving them.
import { useToast } from 'openvue/usetoast'
import { ref, watch } from 'vue'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import { profileWrite, useProfiles } from './profiles'
import { errorToast } from './toasts'

export type Hotkey = Schemas['HotkeyView']
export type HotkeyAction = Schemas['HotkeyAction']

/** The module whose switch turns each action off (crates/host/src/hotkeys.rs `module_of`). */
export const ACTION_MODULE: Record<HotkeyAction['kind'], string> = { scene: 'scene' }

type T = (key: string, named?: Record<string, string>) => string

export function hotkeyLabel(t: T, action: HotkeyAction): string {
  return t('hotkeys.withTarget', { action: t(`hotkeys.actions.${action.kind}`), target: action.scene })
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
export const usedKeys = (t: T, view: Schemas['HotkeysView']): Keys[] => [
  ...view.bindings.map((k) => ({ id: k.id, combo: k.combo, name: hotkeyLabel(t, k.action) })),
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
