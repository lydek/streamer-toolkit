/** A hint's words, 「Lemon」3 天前唱過 · 換一首吧; the song overlay and the rules page's preview both use it. */
export function hintText(t: (key: string, values: Record<string, unknown>) => string, hint: { title: string; days: number }) {
  return hint.days ? t('overlay.songs.hint', { title: hint.title, days: hint.days, n: hint.days }) : t('overlay.songs.hintToday', { title: hint.title })
}

/** Calendar days in this time zone from `sungAt` to `now`: 0 for today, 1 for yesterday even 20 minutes ago. */
export function daysAgo(sungAt: string, now = new Date()): number {
  const day = (d: Date) => Date.UTC(d.getFullYear(), d.getMonth(), d.getDate())
  const then = new Date(sungAt)
  return Number.isNaN(then.getTime()) ? 0 : Math.max(0, Math.round((day(now) - day(then)) / 86_400_000))
}
