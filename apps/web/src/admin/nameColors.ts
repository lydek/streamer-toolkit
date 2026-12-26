import { type Ref, ref, watch } from 'vue'
import type { ChatEvent } from '../overlay/chat/chat'
import { trimOldest } from './chatDisplay'
import { type Rgb, backgroundOf, nameColor } from './chatLog'
import { paintedTheme } from './theme'

// Well above the 1000 lines a paused panel holds; the oldest go first and are worked out again if they show up.
const COLOR_LIMIT = 2000

/**
 * Viewers' name colors, fitted to the surface behind the list `el`: read when the list appears and after every theme
 * switch, and each color worked out once.
 */
export function useNameColors(el: Ref<HTMLElement | undefined>) {
  // Theme surface.900 until the real background is read.
  const surface = ref<Rgb>([0x15, 0x17, 0x25])
  const colors = new Map<string, string>()
  watch(
    [el, paintedTheme],
    () => {
      if (!el.value) return
      colors.clear()
      surface.value = backgroundOf(el.value, surface.value)
    },
    { flush: 'post' },
  )
  return (m: ChatEvent) => {
    // Read on every call, so the list redraws when the surface changes even if every color was cached.
    const behind = surface.value
    const key = `${m.payload.color}|${m.payload.userId}`
    let c = colors.get(key)
    if (!c) {
      colors.set(key, (c = nameColor(m.payload.color, m.payload.userId, behind)))
      trimOldest(colors, COLOR_LIMIT)
    }
    return c
  }
}
