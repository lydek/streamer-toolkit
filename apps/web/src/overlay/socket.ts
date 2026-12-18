/** How long a closed connection to the Host waits before the next try; every page's WebSocket uses it. */
export const WS_RETRY_MS = 2000

export interface SocketHooks {
  /** Before every attempt, the first and each retry. */
  onConnect?: () => void
  onOpen?: () => void
  /** Whenever the connection ends, also after `stop()`. */
  onClose?: () => void
}

/**
 * The overlay's connection to the Host (`/ws/overlay?kind=…`): every message goes to `onMessage`, and a closed
 * connection is opened again after 2 s. Returns `stop()`, which closes it for good; plain TS so the pages without Vue
 * can use it too.
 */
export function connectOverlaySocket<T>(kind: string, onMessage: (msg: T) => void, hooks: SocketHooks = {}) {
  let ws: WebSocket | undefined
  let retry: ReturnType<typeof setTimeout> | undefined
  let stopped = false

  function connect() {
    hooks.onConnect?.()
    ws = new WebSocket(`ws://${location.host}/ws/overlay?kind=${kind}`)
    ws.onopen = () => hooks.onOpen?.()
    ws.onmessage = (e) => onMessage(JSON.parse(e.data) as T)
    ws.onclose = () => {
      hooks.onClose?.()
      if (!stopped) retry = setTimeout(connect, WS_RETRY_MS)
    }
  }

  connect()
  return () => {
    stopped = true
    clearTimeout(retry)
    ws?.close()
  }
}
