import { invoke } from '@tauri-apps/api/core'

/**
 * A button that opens one of Windows' own file windows through the desktop app, by the name of its command. `canPick`: the
 * page runs in the app's window, not a browser or the E2E harness (Tauri's IPC is only there). `pick` gives the path, or
 * null when cancelled; the second press of a double click opens no second window.
 */
export function useFilePicker(command: string) {
  let open = false
  async function pick(): Promise<string | null> {
    if (open) return null
    open = true
    try {
      return await invoke<string | null>(command)
    } catch {
      return null
    } finally {
      open = false
    }
  }
  return { canPick: '__TAURI_INTERNALS__' in window, pick }
}
