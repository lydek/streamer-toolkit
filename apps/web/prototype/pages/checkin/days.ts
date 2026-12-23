// The days each viewer checked in, for the back-fill calendar. No backend yet, so memory only: made up from the
// viewer's last check-in and total, then kept as days are registered (the fake adds them).
import { reactive } from 'vue'

const known = reactive(new Map<string, Set<string>>())

const iso = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
const back = (day: string, n: number) => {
  const d = new Date(`${day}T12:00:00`)
  d.setDate(d.getDate() - n)
  return iso(d)
}

/** The recorded days of a viewer (imported totals have none). */
export function daysOf(v: { id: string; total: number; last_check_in?: string | null }): Set<string> {
  let days = known.get(v.id)
  if (!days) {
    days = new Set()
    if (v.last_check_in) {
      days.add(v.last_check_in)
      // Every second or third day before the last one, up to the total, within about two months.
      const seed = [...v.id].reduce((n, c) => n + c.charCodeAt(0), 0)
      for (let i = 1, gap = 0; days.size < Math.min(v.total, 20) && gap < 60; i++) {
        gap += 2 + ((seed + i) % 2)
        days.add(back(v.last_check_in, gap))
      }
    }
    known.set(v.id, days)
  }
  // Through the map, so what a page shows follows the days added later.
  return known.get(v.id)!
}

export { iso }
