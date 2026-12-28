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

/**
 * `connectOverlaySocket`, except in `?preview`: the admin UI frames that in a sandbox="allow-scripts" iframe, whose
 * origin is `null` and cannot reach the Host's WebSocket, so the admin window posts the same messages instead
 * (docs/architecture.md §5). Only its own are taken: location.origin is still the page URL's origin, which is the
 * admin window's.
 */
export function connectOverlayFeed<T>(kind: string, onMessage: (msg: T) => void) {
  if (!new URLSearchParams(location.search).has('preview')) return connectOverlaySocket(kind, onMessage)
  const receive = (e: MessageEvent) => {
    if (e.source === window.parent && e.origin === location.origin) onMessage(e.data as T)
  }
  window.addEventListener('message', receive)
  return () => window.removeEventListener('message', receive)
}
