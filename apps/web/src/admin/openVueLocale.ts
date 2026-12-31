import { i18n } from '../i18n'

/**
 * The OpenVue strings our components show or read aloud, merged into its English defaults. `{0}` is OpenVue's own
 * placeholder, so it is passed through as is.
 */
export function openVueLocale() {
  const t = i18n.global.t
  const n = ['{0}']
  return {
    aria: { close: t('app.close') },
    emptyMessage: t('app.picker.empty'),
    emptyFilterMessage: t('app.picker.noResults'),
    emptySearchMessage: t('app.picker.noResults'),
    searchMessage: t('app.picker.results', n),
    selectionMessage: t('app.picker.selected', n),
    emptySelectionMessage: t('app.picker.noneSelected'),
    // The calendar's month and day names, from the browser's own names for them: no strings of ours to keep.
    ...calendarNames(),
    showMonthAfterYear: i18n.global.locale.value !== ('en' as string),
    ...Object.fromEntries(CALENDAR_LABELS.map((key) => [key, t(`checkin.calendar.${key}`)])),
  }
}

/** Names the search box of a long list for a screen reader, which would only say "search box"; a placeholder names it better. */
const pcFilter = ({ props }: { props: { filterPlaceholder?: string } }) => ({
  root: { 'aria-label': props.filterPlaceholder || i18n.global.t('app.picker.search') },
})
export const filterNamePt = { select: { pcFilter }, multiselect: { pcFilter } }

const CALENDAR_LABELS = ['chooseDate', 'chooseMonth', 'chooseYear', 'prevMonth', 'nextMonth', 'prevYear', 'nextYear', 'prevDecade', 'nextDecade'] as const
function calendarNames() {
  const locale = i18n.global.locale.value
  const month = (form: 'long' | 'short') => Array.from({ length: 12 }, (_, m) => new Intl.DateTimeFormat(locale, { month: form }).format(new Date(2026, m, 1)))
  // 2026-11-01 is a Sunday, OpenVue's first day of the week.
  const day = (form: 'long' | 'short' | 'narrow') => Array.from({ length: 7 }, (_, d) => new Intl.DateTimeFormat(locale, { weekday: form }).format(new Date(2026, 10, 1 + d)))
  return { monthNames: month('long'), monthNamesShort: month('short'), dayNames: day('long'), dayNamesShort: day('short'), dayNamesMin: day('narrow'), firstDayOfWeek: 0 }
}
