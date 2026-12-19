import { ERROR_LIMITS } from './errorLimits'
import { i18n, type Messages } from './overlay/i18n'

// One file per feature group, merged by top-level key; src/locales.test.ts rejects a key in two files.
const zhTW: Messages = Object.assign({}, ...Object.values(import.meta.glob<Messages>('./locales/zh-TW/*.json', { eager: true, import: 'default' })))
i18n.global.setLocaleMessage('zh-TW', zhTW)
export { i18n }

/**
 * Stable error codes from the Host and IPC commands map to `errors.<code>`; `params` from the error body fill it in,
 * over the input limits the message names (`ERROR_LIMITS`); a `module` param also gives that feature's name as `feature`.
 */
export function errorMessage(code: string, params: Record<string, unknown> = {}): string {
  const { t, te } = i18n.global
  const key = `errors.${code}`
  if (!te(key)) return t('errors.unknown', { code })
  const module = `modules.names.${params.module}`
  const filled = { ...ERROR_LIMITS[code], ...params }
  return t(key, typeof params.module === 'string' && te(module) ? { ...filled, feature: t(module) } : filled)
}
