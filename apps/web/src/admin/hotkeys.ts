// Global shortcuts (設定 › 快速鍵): what an action is called and which feature it belongs to.
import type { Schemas } from './api'

export type Hotkey = Schemas['HotkeyView']
export type HotkeyAction = Schemas['HotkeyAction']

/** The module whose switch turns each action off (crates/host/src/hotkeys.rs `module_of`). */
export const ACTION_MODULE: Record<HotkeyAction['kind'], string> = { scene: 'scene' }

export function hotkeyLabel(t: (key: string, named?: Record<string, string>) => string, action: HotkeyAction): string {
  return t('hotkeys.withTarget', { action: t(`hotkeys.actions.${action.kind}`), target: action.scene })
}
