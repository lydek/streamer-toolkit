// Numbers and times in the current locale. Shared by the admin window and the overlays (one i18n instance).
import { i18n } from './overlay/i18n'

type At = string | number | Date

const locale = () => i18n.global.locale.value
const HOUR_MINUTE = { hour: '2-digit', minute: '2-digit', hour12: false } as const

export const formatNumber = (n: number) => n.toLocaleString(locale())

/** `HH:mm` */
export const formatClock = (at: At) => new Date(at).toLocaleTimeString(locale(), HOUR_MINUTE)

/** `M/D HH:mm` */
export const formatDayClock = (at: At) => new Date(at).toLocaleString(locale(), { month: 'numeric', day: 'numeric', ...HOUR_MINUTE })
