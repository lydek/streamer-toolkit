// Numbers, times and lists in the current locale. Shared by the admin window and the overlays (one i18n instance).
import { i18n } from './overlay/i18n'

type At = string | number | Date

const locale = () => i18n.global.locale.value
const HOUR_MINUTE = { hour: '2-digit', minute: '2-digit', hour12: false } as const

/** `a、b、c`: Intl.ListFormat has no style that only separates in zh-TW, so the separator is a message of the admin
 *  window (overlays list nothing). */
export const formatList = (items: readonly unknown[]) => items.join(i18n.global.t('app.listSeparator'))

export const formatNumber = (n: number) => n.toLocaleString(locale())

/** `HH:mm` */
export const formatClock = (at: At) => new Date(at).toLocaleTimeString(locale(), HOUR_MINUTE)

/** `M/D HH:mm` */
export const formatDayClock = (at: At) => new Date(at).toLocaleString(locale(), { month: 'numeric', day: 'numeric', ...HOUR_MINUTE })
