import { i18n } from '../i18n'

/** 上次唱 on the song list and when adding a song: whole days since, so 今天 is the last 24 hours, not the calendar day. */
export function lastSungText(at: string | null, now = Date.now()) {
  const { t } = i18n.global
  if (!at) return t('songList.never')
  const days = Math.floor((now - Date.parse(at)) / 86_400_000)
  return days <= 0 ? t('songList.today') : t('songList.daysAgo', { n: days })
}
