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
  }
}
