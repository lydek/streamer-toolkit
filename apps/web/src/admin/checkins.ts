import type { TableSort } from './tableSort'
import type { Incoming } from '../overlay/chat/chat'

export const PAGE_SIZE = 50
/** The columns the list sorts by, each with the direction its first press gives. */
export const SORT_COLUMNS = [
  { value: 'viewer', first: 'asc' },
  { value: 'total', first: 'desc' },
  { value: 'available', first: 'desc' },
  { value: 'last', first: 'desc' },
] as const
export type CheckinSort = TableSort<(typeof SORT_COLUMNS)[number]['value']>
/** The Host's own order. */
export const DEFAULT_SORT: CheckinSort = { by: 'last', order: 'desc' }

/** Query of `GET /api/admin/checkin/viewers`. */
export const viewerQuery = (search: string, page = 0, pageSize = PAGE_SIZE) => ({
  search: search.trim() || undefined,
  offset: page * pageSize,
  limit: pageSize,
})

/** Whether a `/ws/overlay` message means check-ins may have changed; a snapshot counts (changes made while
 *  disconnected are not replayed). */
export const changesCheckins = (msg: Incoming) => msg.type === 'checkin.changed' || msg.type === 'snapshot'

/** A date as the Host writes it (`YYYY-MM-DD`), in local time; today's stands in until the check-in settings are read. */
export function localDate(d = new Date()) {
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
}

/** The business day (`YYYY-MM-DD`) at `at`, as the Host judges it (docs/modules/checkin.md): the date in `timeZone`,
 *  counted from `resetHour` instead of midnight. The Host still rejects a future day itself. */
export function businessDay(timeZone: string, resetHour: number, at = new Date()) {
  const parts = new Intl.DateTimeFormat('en-US', {
    timeZone,
    year: 'numeric',
    month: 'numeric',
    day: 'numeric',
    hour: 'numeric',
    hourCycle: 'h23',
  }).formatToParts(at)
  const part = (type: string) => Number(parts.find((p) => p.type === type)?.value)
  // Before the reset hour it is still the day before; Date.UTC rolls day 0 back into the previous month.
  const day = new Date(Date.UTC(part('year'), part('month') - 1, part('day') - (part('hour') < resetHour ? 1 : 0)))
  return day.toISOString().slice(0, 10)
}
